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

- glTF 2.0 binario tal como sale de Blender, un archivo por modelo, sin conversión previa. Lo lee [model_mesh.rs](../crates/pe2-host/src/mods/model_mesh.rs) la primera vez que el programa crea un modelo con esa clave, en un hilo aparte; `game.log` registra `[models] loaded …` con un resumen o el motivo del rechazo. `PE2_MODELS=0` lo apaga y entonces se ve el original.
- Contenido: una sola malla con piel y una textura de color PNG embebida. Normales, metalicidad y rugosidad no se usan.
- Huesos: los nodos `part_NN` se asocian a la parte NN; con otros nombres, cada hueso se asocia a la parte cuya posición de reposo coincide. Los ejes y la escala se deducen de esa comparación con el esqueleto del `TmdSource` en memoria, así que sirve tanto lo modelado sobre el original exportado en unidades del programa como en metros con Y hacia arriba. Se rechaza el archivo si algún hueso queda a más de 2 unidades de su parte o está rotado respecto del reposo.
- Cada vértice se lleva a la pose de reposo, en unidades y ejes del programa, y conserva las 4 influencias de mayor peso, renormalizadas. Para cada parte se guarda la inversa de su reposo; al dibujar, la matriz de cada parte es `workm` × esa inversa, mezclada por los pesos del vértice.
- Carga con presupuesto de memoria y `--mod-check` de modelos: pendientes (fase 5).

### 4b. Dibujo (primera versión)

- `tmdDrawModelStream` pregunta a `pc_model_mesh` ([models.rs](../crates/pe2-host/src/mods/models.rs)) si hay malla para el objeto. Si la hay, no recorre el flujo original: enlaza en la OT un paquete de solo etiqueta (longitud 0) en el cajón de profundidad del modelo (promedio de las `z` de las partes, con `ZSF3` como `AVSZ3`) y vuelve. Si no, todo sigue igual.
- `pose` ([model_mesh.rs](../crates/pe2-host/src/mods/model_mesh.rs)) calcula en la CPU, con el `workm` de cada parte, la luz de la GTE (`viewLightRotation`, `LCM`, `BK`) y su proyección (`H`, `OFX`, `OFY`), la posición en pantalla, la profundidad y el color de cada vértice. Descarta caras traseras por las normales de vértice y lo que la GTE rechazaría (`2z ≤ H`, más de 1023×511), y ordena los triángulos de lejos a cerca. El resultado queda registrado por la dirección del paquete.
- `pcrt_DrawOTag`, al llegar a ese paquete, dibuja los triángulos con el entorno de dibujo vigente (offset y recorte), con la textura de la malla en el atlas de texturas (`TextureAtlasKey::Model`) y un tipo de vértice propio (`KIND_MESH`: muestreo bilineal, color × luz / 128, opaco).
- Se deja el original cuando el objeto es semitransparente o cuando el programa corre a 1× (sin atlas de texturas).
- Limitaciones: sin profundidad por píxel dentro de la malla (orden de pintor por triángulo), todo el modelo ordenado con el fondo a una sola profundidad, sin interpolación a 60 fps ni efectos.

### 4c. Grabar la animación para Blender

`PE2_MODEL_RECORD=<segundos>` graba, desde el primer dibujo de cada modelo con malla de reemplazo, la matriz local de cada parte (`GfxCoord.coord`) en cada dibujo, y al cumplir el tiempo escribe `dumps/models/<clave>-recorded.glb`: el `.glb` del mod con una animación `recorded` agregada sobre sus propios huesos, en sus ejes y unidades. La raíz queda relativa a la primera muestra. Graba cada objeto por separado, porque el programa puede volver a crear el modelo (por ejemplo al cambiar de sala), y guarda el primero que cumple el tiempo; `game.log` anota `[models] recording <clave> (object <dirección>)` cada vez que empieza uno. Código en [model_record.rs](../crates/pe2-host/src/mods/model_record.rs).

### 5. Exportación de los originales

`PE2_MODEL_DUMP=1` (`play.cmd` la fija si no viene definida; `pose` exporta la pose del momento en vez de la de reposo): la primera vez que se dibuja cada clave se escribe `dumps/models/<clave>.glb`. Código en [model_dump.rs](../crates/pe2-host/src/mods/model_dump.rs), llamado desde `pc_model_drawn`.

- **Decodificador en el host, no captura en los manejadores**: los manejadores descartan las caras que no miran a la cámara antes de escribir el paquete, así que capturar ahí daría mallas incompletas. Se recorre el flujo con el formato de elemento de cada opcode; UV, página y CLUT salen del propio elemento, con el desplazamiento de página y CLUT del objeto.
- **Pre-transformados**: los records de proyección (`0xC0`, `0xC4`, `0xC8`) dicen qué vértice, normal y parte va a cada hueco XY de la primera región; las primitivas pre-transformadas toman sus esquinas de esos huecos, así una cara puede unir vértices de partes distintas.
- **Contenido**: una sola malla en espacio de modelo con piel; cada esquina pesa 1 en su parte. Los huesos son los nodos `part_NN` con la matriz local de la pose y la jerarquía del esqueleto, bajo `psx_axes` (diag(1, −1, −1): el programa usa Y hacia abajo). Un material por página y CLUT, con su textura de 256×256 decodificada de la VRAM (color 0 transparente), o por color en las caras sin textura. Unidades del programa.
- **Cobertura**: todos los opcodes que resuelve `_tmdResolveSourceDrawHandlers`. De los records con capas (`0x4000`) se exporta la base con su textura; el reflejo o la capa desplazada, que se calcula al dibujar, no. Los pre-transformados con capas ocupan dos paquetes por elemento (capa y base) y sus records de proyección (`TmdLayerCornerRefs`) escriben el XY en los dos. Lo que no se reconoce se cuenta en la línea `[models] dumped …` de `game.log` como `skipped <opcode>xN`. Animaciones: solo una pose.
- **Variantes de paleta**: el mismo modelo con otro desplazamiento de página o CLUT (`TmdObject` +0x24) se exporta aparte como `<clave>-<desplazamiento>.glb`.
- La lectura de memoria y VRAM se hace en el hilo del programa; la codificación y la escritura (temporal y renombrado), en un hilo aparte.

## Fases y avance

En [ROADMAP.md](../../ROADMAP.md).

## Riesgos

- **Orden con el fondo**: un marcador por modelo ordena todo el modelo a una profundidad; si un oclusor queda entre dos partes, el original lo resolvía por triángulo. Si se nota, un marcador por parte.
- **Efectos que leen el framebuffer** (reflejos, negativo, transiciones): la malla debe estar en la capa VRAM antes de la copia, igual que los polígonos.
- **Memoria del proceso de 32 bits**: mallas y texturas compiten con las cachés de fondos y máscaras. Presupuesto propio y carga perezosa desde el principio.
- **Compilación**: solo en Windows (`i686-pc-windows-msvc`).
