# Reemplazo de modelos 3D en PE2DD

**Fecha:** 22 de diciembre de 2026.
**Estado:** análisis terminado; fases y avance en [ROADMAP.md](../../ROADMAP.md).

## Objetivo

Que un mod dibuje mallas de mayor detalle en lugar de los modelos del programa (personaje jugable, enemigos, NPC, armas), con texturas propias, sin cambiar la lógica. Colisiones, animación y cámara siguen siendo las originales: el mod solo cambia lo que se dibuja.

Las mallas las aporta el autor del mod. PE2DD aporta el enganche en el motor, el formato del mod, el dibujo en la GPU del host y una exportación de los modelos del disco del propio jugador a `dumps/`.

## Cómo se dibuja hoy un modelo

| Pieza | Hallazgo | Referencia |
|---|---|---|
| Modelo compartido | `TmdSource`: vértices y normales locales por parte, esqueleto inicial (`TmdBone`: matriz local y padre) y flujo de comandos con las primitivas (G3/G4/GT3/GT4, normales, UV, página y CLUT). | [tmd_types.h](../decomp/include/main/tmd_types.h) |
| Instancia | `TmdObject`: una por actor. Copia el esqueleto en `coords` (`GfxCoord`, una por parte), que la animación modifica cada frame. Tiene flags (semitransparente, culling invertido, fuera del pase activo), desplazamiento de página/CLUT, matrices de luz y color, y `shading` (mezcla de color o fundido vertical). | [tmd_types.h](../decomp/include/main/tmd_types.h), `tmdCreateModel` en [tmd.c](../decomp/src/main/tmd.c) |
| Dibujo | `_tmdDrawModel` prepara la mitad del búfer de primitivas, la OT y la luz en espacio de vista. `tmdDrawModelStream` carga en la GTE, por parte, la matriz de mundo a vista (`workm`) y la luz rotada, y llama a `Tmd_DispatchStream`, que proyecta y enlaza paquetes GT3/GT4 en la OT por profundidad. | [tmd.c](../decomp/src/main/tmd.c), [hasm.c](../decomp/src/main/pc/hasm.c) |
| Identidad de vértices | `tmdLoadVector` asigna a cada vértice una clave (parte ⊕ dirección) que la GTE por software guarda con la posición subpíxel en `pgxp.c`. `interp.rs` la usa para el frame intermedio a 60 fps. | [hasm.c](../decomp/src/main/pc/hasm.c), [pgxp.c](../port/src/pgxp.c), [interp.rs](../crates/pe2-host/src/runtime/gpu/interp.rs) |
| GPU del host | `pcrt_DrawOTag` recorre la OT y emula cada paquete; `hw.rs` acumula `Op::Draw` y dibuja con wgpu **sin Z-buffer**, en orden de OT (pintor). Los paquetes de longitud 0 se saltan. | [gpu/mod.rs](../crates/pe2-host/src/runtime/gpu/mod.rs), [hw.rs](../crates/pe2-host/src/runtime/gpu/hw.rs) |
| Oclusión con el fondo | Los oclusores de cada vista son sprites enlazados en la OT a su profundidad; lo que esté más cerca en la OT tapa al modelo. Las máscaras dinámicas sustituyen la imagen de esos sprites, no su orden. | [sprite_link.c](../decomp/src/gameplay/sprite_link.c), [dynamic_masks.rs](../crates/pe2-host/src/mods/dynamic_masks.rs) |

Consecuencias para el diseño:

- **Partes rígidas**: cada vértice pertenece a una parte y se mueve con su matriz; no hay pesos. Una malla nueva sigue la misma regla (fase 1) y luego puede repartir pesos entre partes vecinas (fase 4).
- **Punto de enganche**: el bucle de `tmdDrawModelStream`, justo antes de `Tmd_DispatchStream`. Ahí están el objeto, la parte, su matriz, la luz y la OT. Es código PC del fork (`main/pc/hasm.c`); no toca el build PSX.
- **Las mallas deben dibujarse en el host**: miles de triángulos como paquetes PSX no caben en los 2 MiB de RAM emulada ni en la VRAM de 1 MiB.
- **El orden con el fondo se conserva** si el dibujo de la malla ocupa el lugar del modelo en la OT.

## Diseño

### 1. Identidad del modelo

En `tmdCreateModel` (detrás de `PC_PORT`) se calcula una clave de 64 bits del `TmdSource`: `partCount`, el esqueleto (`partCount × 0x24` bytes) y los vértices (suma de `partVertexCounts` × 8 bytes). No se usa el flujo de comandos porque la resolución de manejadores lo reescribe en memoria. El host guarda `TmdObject* → clave` (y `TmdSource* → clave`) en una tabla lateral. La clave identifica el contenido, no el archivo, y es la misma en cualquier región.

Incertidumbres: si algún modelo se crea con `partVertexCounts == NULL` (fuente solo de flujo), la clave usa el esqueleto y el flujo antes de resolverlo; si hay modelos que transforman sus vértices (morphing), la clave se toma en la creación.

### 2. Marcador en la OT

En `tmdDrawModelStream`, si el host tiene malla para la clave:

1. Por parte, en vez de `Tmd_DispatchStream`, se calcula la profundidad (proyectando su centro con la matriz ya cargada en la GTE, con el mismo `otDepthShift` y `otOffset` de sus primitivas) y se enlaza en ese cajón de la OT un **paquete de longitud 0** escrito en la mitad del búfer de primitivas del objeto. Un marcador por modelo (el de la parte más cercana) o uno por parte; se empieza por uno por modelo y se mide.
2. Se registra en el host con `pc_model_draw(packet, key, …)`: dirección del paquete, clave, matrices de todas las partes (rotación 4.12 y traslación en espacio de vista), proyección de la GTE (`H`, `OFX`, `OFY`), luz (LLM, LCM, BK), flags y `shading`.
3. Se salta `Tmd_DispatchStream` para esas partes; los grupos sin parte se dibujan como siempre.

`pcrt_DrawOTag`, al encontrar un paquete de longitud 0 con registro, emite `Op::Mesh` en ese punto del orden. Sin mallas registradas el costo es una consulta a una tabla vacía.

### 3. Dibujo en el host

- Nuevo pipeline en `hw.rs` con depth attachment (`Depth32Float`) del tamaño de la capa. Cada `Op::Mesh` usa su propia franja de profundidad, más cercana que la del anterior: la malla se ocluye a sí misma y respeta el orden de pintor frente al resto. Los `Op::Draw` siguen sin profundidad.
- El shader de vértices reproduce la proyección de la GTE en coma flotante (`OF + H · (R·v + T).xy / z`), aplica el desplazamiento y el recorte del entorno de dibujo vigente y escribe en la misma capa que los polígonos, a la resolución interna.
- Iluminación: fórmula de la GTE (normal × LLM, límite a cero, × LCM + BK) por píxel o por vértice, modulada por la textura. Después se igualan mezcla de color, fundido, semitransparencia, culling invertido y efectos de habilidades especiales.
- Texturas de la malla: PNG del mod, en el atlas o en texturas propias del pipeline.

### 4. Formato del mod

```
mods/<mod>/models/<clave>.glb
```

- glTF 2.0 binario, un archivo por modelo. Los nodos `part_00`, `part_01`… corresponden a las partes del original, con la pose de reposo. En la fase 1 cada malla cuelga de un nodo de parte; en la fase 4 se admiten mallas con piel cuyos huesos son esos nodos.
- Unidades y ejes: los del programa (enteros de modelo), de modo que lo modelado sobre el original exportado encaja sin conversión.
- Texturas embebidas en el `.glb` o PNG al lado.
- Carga perezosa con presupuesto, como las texturas (`Library::scan`), y `--mod-check` que valide nombre, partes y límites.

Pendiente, antes de la fase 1: leer glTF con el crate `gltf` (dependencia nueva; el build es offline/locked) o convertir offline a un formato binario propio con una herramienta de `pe2.exe`.

### 5. Exportación de los originales

`PE2_MODEL_DUMP=1` (aún no existe): cada modelo nuevo que el programa dibuja se escribe una vez en `dumps/models/<clave>.glb` con partes, pose de reposo, UV y la textura tomada de la VRAM con su paleta. Captura en el dibujo (los manejadores ya decodifican el flujo) en vez de un decodificador aparte. Va a `dumps/`, fuera del árbol de código, como el resto de `--extract`.

## Fases y avance

En [ROADMAP.md](../../ROADMAP.md).

## Riesgos

- **Orden con el fondo**: un marcador por modelo ordena todo el modelo a una profundidad; si un oclusor queda entre dos partes, el original lo resolvía por triángulo. Si se nota, un marcador por parte.
- **Efectos que leen el framebuffer** (reflejos, negativo, transiciones): la malla debe estar en la capa VRAM antes de la copia, igual que los polígonos.
- **Memoria del proceso de 32 bits**: mallas y texturas compiten con las cachés de fondos y máscaras. Presupuesto propio y carga perezosa desde el principio.
- **Compilación**: solo en Windows (`i686-pc-windows-msvc`).
