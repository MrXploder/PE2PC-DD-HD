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
- Contenido: una sola malla con piel y una textura de color PNG embebida. Opcional: un mapa de relieve PNG (`normalTexture`) con `TANGENT` en todas las primitivas, y un mapa de materiales PNG indicado en `extras.pe2MaterialMap.index` del material (índice de textura): rojo piel, verde pelo, azul y alfa sin uso. No se leen los valores de metalicidad y rugosidad del GLB.
- Huesos: los nodos `part_NN` se asocian a la parte NN; con otros nombres, cada hueso se asocia a la parte cuya posición de reposo coincide. Los ejes y la escala se deducen de esa comparación con el esqueleto del `TmdSource` en memoria, así que sirve tanto lo modelado sobre el original exportado en unidades del programa como en metros con Y hacia arriba. Se rechaza el archivo si algún hueso queda a más de 2 unidades de su parte o está rotado respecto del reposo.
- Cada vértice se lleva a la pose de reposo, en unidades y ejes del programa, y conserva las 4 influencias de mayor peso, renormalizadas. Para cada parte se guarda la inversa de su reposo; al dibujar, la matriz de cada parte es `workm` × esa inversa, mezclada por los pesos del vértice.
- Carga con presupuesto de memoria y `--mod-check` de modelos: pendientes (fase 5).

### 4b. Dibujo (primera versión)

- `tmdDrawModelStream` pregunta a `pc_model_mesh` ([models.rs](../crates/pe2-host/src/mods/models.rs)) si hay malla para el objeto. Si la hay, no recorre el flujo original: enlaza en la OT un paquete de solo etiqueta (longitud 0) en el cajón de profundidad del modelo (promedio de las `z` de las partes, con `ZSF3` como `AVSZ3`) y vuelve. Si no, todo sigue igual.
- `pose` ([model_mesh.rs](../crates/pe2-host/src/mods/model_mesh.rs)) calcula en la CPU, con el `workm` de cada parte, la luz de la GTE (`viewLightRotation`, `LCM`, `BK`) y su proyección (`H`, `OFX`, `OFY`), la posición en pantalla, la profundidad y el color de cada vértice. Descarta caras traseras por las normales de vértice y lo que la GTE rechazaría (`2z ≤ H`, más de 1023×511), y ordena los triángulos de lejos a cerca. El resultado queda registrado por la dirección del paquete.
- `pcrt_DrawOTag`, al llegar a ese paquete, dibuja los triángulos con el entorno de dibujo vigente (offset y recorte), con la textura de la malla en el atlas de texturas (`TextureAtlasKey::Model`) y un tipo de vértice propio (`KIND_MESH`: muestreo bilineal, color × luz / 128, opaco).
- Se deja el original cuando el objeto es semitransparente o cuando el programa corre a 1× (sin atlas de texturas).
- Limitaciones: sin profundidad por píxel dentro de la malla (orden de pintor por triángulo), todo el modelo ordenado con el fondo a una sola profundidad, sin interpolación a 60 fps ni efectos.
- `PE2_MODEL_DEPTH=1` (sin compilar): cada malla va en un pase propio con un búfer de profundidad del tamaño de la capa, limpio en cada malla. Resuelve la oclusión dentro de la malla y deja igual el orden con el resto de la OT.
- `PE2_MODEL_LIGHT=pixel` (sin compilar): la luz de la GTE se calcula por píxel con la normal de vista interpolada y, si hay mapa de relieve, torcida por él (convención de glTF). Normal y tangente van empaquetadas a 10 bits en `window` y `limits` del vértice, y los parámetros de luz (LLM de vista, LCM, BK y la escala del relieve) en `uploads`, indicados por `clut`. El índice del mapa en el atlas va en los 16 bits altos de `repl`; el del mapa de materiales, como parámetro 22 de `uploads` (0 si no hay). Donde el mapa marca piel, la luz que roza el borde entre luz y sombra suma un tono cálido (más rojo que verde y azul) y aparece un brillo leve; donde marca pelo, un brillo más concentrado. Sin mapa, la luz es la de siempre.
- Bordes suaves: con `PE2_MODEL_DEPTH=1`, cada malla se dibuja una segunda vez con `fs_edge`, que mezcla los texeles de alfa entre 0,004 y 0,5 con opacidad `2a`, con prueba de profundidad y sin escribirla. `PE2_MODEL_EDGES=hard` lo apaga.
- `play.cmd`, y con él `play.sh`, fija `PE2_MODEL_DEPTH=1`, `PE2_MODEL_LIGHT=pixel` y `PE2_TRACE=models` si no vienen definidas. Con `PE2_TRACE=models`, `game.log` anota `[models] <clave>: lights on screen <hash del fondo>, LLM …, LCM …, BK …` cada vez que un modelo se dibuja con una combinación nueva de fondo y luces, hasta 64 por modelo.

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

## Sombreado por material · 29 de diciembre de 2026

Con luz por píxel y mapa de materiales, el parámetro 23 activa por defecto el sombreado por material. `PE2_MODEL_SHADING=legacy` recupera el sombreado anterior. Sin mapa se conserva la ruta previa.

El término difuso aproxima el rebote a partir de las luces activas. La piel reduce la dominante cálida en la transición y comprime las altas luces. El reflejo Blinn usa rugosidad 0,58 para piel, 0,43 para pelo y 0,88 para el resto. No distingue cuero de metal. No hay luces adicionales durante un fundido a negro.

## Fases 2 y 3 · 29 de diciembre de 2026

Con el lanzador normal quedan activas ambas fases. Para aislar la fase 2, usar `PE2_POSTFX=0 ./play.sh`. Para comparar con la fase 1, usar `PE2_MODEL_SHADING=phase1 PE2_POSTFX=0 ./play.sh`.

- `model_surface.rs` identifica la revisión exacta del GLB por FNV-1a. Con profundidad y luz por píxel calcula oclusión en reposo a partir de los triángulos cercanos (90 mm) y pesos de muslos y canillas. Mantiene la geometría de fase 1. El canal azul del color de vértice protege manos y cintura del nuevo ambiente y la oclusión. Si cambia el GLB se omite esta preparación hasta revisar la correspondencia.
- `model_mesh.rs` usa el descarte de fase 1 y proyecta las suelas. `hw.rs` dibuja dos elipses suaves antes de la malla, con atenuación al levantar el pie y sin modificar la máscara de VRAM. Son una aproximación sin plano de suelo ni información de escalones. El color interpolado del vértice transporta oclusión y peso de pierna en la ruta de fase 2.
- El parámetro 23 distingue anterior, fase 1 y fase 2. Los parámetros 24 a 26 son el tinte de rebote del suelo. Para la cámara 71d86d769965986a se estimó a ambos lados de las botas (RGB medio aproximado 129, 106, 82). Se intensificó el rebote a (1,42, 0,97, 0,56) para la comparación. Las demás cámaras usan un tono cálido más leve. La recuperación del contraste se pondera por la máscara de piel y los pesos de las piernas.
- `present.rs` aplica FXAA adaptativo si está habilitado, brillo local por encima de la transición de luminancia 0,76 a 1 y ajuste de exposición y saturación en SDR. Opera sobre la imagen compuesta, incluida la interfaz. Se excluyen la presentación por CPU, el modo CRT, los múltiplos enteros seleccionados y las películas identificadas por el motor. Las capturas internas se toman antes de este paso. Comparar la fase 3 con capturas del escritorio.
- Las pruebas locales adicionales usan `PE2_TEST_VULKAN=1` y `PE2_TEST_SURFACE_GLB` con la ruta del GLB en formato de Proton. Se ejecutan en el prefijo de pruebas, sin ventana.

### Ajuste de Dryfield

- `PE2_AMBIENT` controla el parámetro 27. El valor por defecto es 1. Usar 0.5 para el punto medio y 0 para quitar la contribución ambiental y la oclusión sin modificar las sombras. El entorno usa dos hemisferios en coordenadas de cámara. El superior enfría los bordes y el inferior aporta rebote cálido.
- Las elipses de contacto tienen radios multiplicados por 1,85 y 2,10 respecto de la prueba anterior y opacidad central máxima de 0,62.
- Las piezas 928c7b014bc71885 y ada7b0f4c1d64c89 se omiten solo si son de una parte, no tienen reemplazo propio y el padre de su coordenada pertenece al cuerpo HD pendiente en la tabla de marcadores. La devolución -2 de pc_model_mesh omite ese flujo sin emitir paquete. La clave b719772e2db0fbd4 queda fuera del filtro. El registro indica `hand drawn by replacement` u `original hand retained` al cambiar el estado. El registro `drawn key` precede a la decisión.

### Luz por posición y proyección de la silueta

Con `./play.sh`, `ground.rs` mide el brillo alrededor de las suelas en el fondo limpio que ya está en memoria. La lectura no inicia cargas ni cambia el orden de reemplazo de los fondos. Se promedian las dos zonas y se interpola entre sombra fría y sol cálido. La exposición afecta al conjunto sin cambiar el filtro de manos ni la geometría. Los parámetros 28 a 30 contienen los multiplicadores RGB.

La vista del automóvil asocia d8e00db5afac7cfc a c72c84df128bc960. Hay perfiles para el automóvil, la calle y el teléfono. En las demás vistas se estima la dirección con la primera luz y se modera el efecto. Sin fondo disponible se conserva la exposición anterior y el contacto. El brillo es una aproximación que puede confundir un cambio de pavimento con sombra.

La unión de triángulos visibles forma una máscara de 64 × 96 en cada pose iluminada. Se proyecta desde las suelas sobre un plano en pantalla, con penumbra creciente. No se conoce el relieve del escenario. La proyección se atenúa a la sombra y se omite si no hay apoyo válido. El registro de modelos anota `ground light`, `sun`, `gain` y `cast` al cambiar de cámara o intervalo de luz. `PE2_GROUND_LIGHT=0 ./play.sh` desactiva la nueva exposición y la proyección, manteniendo el contacto reducido.

### Exposición de exteriores diurnos

En `runtime/gpu/daylight.rs`, la lista de cámaras limita la corrección a 76 vistas exteriores de `stage2`. La referencia `stage2/101/file2_1` queda intacta. Cada incremento representa niveles de 8 bits en tonos medios. La curva conserva los valores de 0 a 12 y el blanco puro. Al cargar la textura se aplica la misma tabla RGB al fondo identificado de forma unívoca y a sus máscaras de cámara. El alfa, los PNG, las cachés en disco y las muestras de suelo que iluminan el modelo se conservan.

Para contrastar tomas se muestreó un píxel de cada ocho por eje en los fondos de 2560 × 1920. Se midió la mediana de 0,213 R + 0,715 G + 0,072 B en píxeles cálidos de la zona inferior (fila de muestra > 130, luminancia > 65, R/G entre 1,085 y 1,38 y G/B entre 1,1 y 1,57). Se reutilizaron las mismas coordenadas para medir la corrección. Este indicador incluye otras superficies cálidas y solo sirve como guía para comparar planos.

### Integración del modelo en la etapa diurna

La etapa `stage2/` se identifica por la cámara única de cada fondo. La superposición del auto conserva su alias al fondo base. No se activa el acabado adicional sin una muestra válida de suelo, material de escena y luz por posición.

* `ground.rs` toma el color bajo cada apoyo, aplica a cada muestra la misma curva de exposición que se usa al cargar el fondo y calcula luminancia y color medio. La calle y el teléfono usan umbrales adaptados a la exposición visible. El rebote se limita al intervalo 0,74–1,26 por canal y pierde saturación en la oscuridad.
* `hw.rs` distingue el acabado diurno con el valor 3 del parámetro 23. Las normales, la oclusión precalculada y los pesos de las piernas modulan el volumen. La máscara de protección sigue excluyendo manos y cintura del acabado local. El grano se fija a las coordenadas de textura, con amplitud de ±1,8 %. La saturación se reduce un 8,5 % a intensidad completa.
* Cada bota recibe una segunda sombra estrecha que se desvanece con el cuadrado del apoyo. La silueta proyectada permanece igual.

Validar en movimiento el contacto al levantar cada pie, el grano a distancia, la transición entre sol y sombra y el contraste de las piernas en la vista del teléfono. Comparar también una cámara nocturna de control.

### Modelo 2.0 y fase 5 · 29 de diciembre

El GLB instalado mantiene los datos binarios originales al comienzo de su búfer. El atributo adicional `_DAY_SURFACE` contiene dos valores por vértice, rugosidad y atenuación local. El generador reproducible `sync/20261229-modelo-v2/version.py` usa los pesos del esqueleto y la altura en reposo. Requiere la copia exacta en `original-v1/` y rechaza sobrescribir una variante desconocida. Al cambiar el generador hay que revisar la huella aceptada en `model_surface.rs`. El cargador sigue admitiendo la versión anterior.

El perfil se comprime en dos grupos de cuatro bits en el byte superior del color del vértice. Se interpola después de desempaquetarlo. El modo 4 exige una cámara diurna identificada, suelo disponible y perfil de material. Las otras etapas conservan el sombreado previo. La máscara de manos y cintura limita el tratamiento local. Los cambios ambientales globales siguen afectando al conjunto.

El sombreado estima la luz de la parte alta con tres muestras del fondo corregido y la del suelo mediante los apoyos. Añade volumen, brillo según rugosidad, detalle de tejido, dispersión aproximada en piel y mezcla atmosférica según tamaño proyectado. El filtro de cinco muestras suaviza textura y recortes alfa según distancia. No sustituye el antialiasing geométrico. La sombra diurna aumenta su opacidad hasta un máximo de 0,54.

La primera lista de cinco superposiciones falló al variar los identificadores entre sesiones. Para la sala 201 de la etapa 2, la vista vinculada a la tabla de dibujo proporciona el fondo de iluminación cuando la última transferencia carece de cámara identificable. Las vistas ambiguas, otra sala o etapa descartan esa asociación. Se mantiene independiente la selección de texturas.

El fondo restaurado local vive en `data/mods/pe2dd/restored/stage2_201_file2_1.png`. Se verifica su tamaño de 2560 × 1920 al cargarlo. Si falta se usa el original. Se generan las máscaras de esa toma desde el fondo cargado para evitar recortes de la versión previa. La entrada de `stage2/201/file9_0` usa una curva que eleva 40 niveles en 72 y conserva las altas luces desde 240. Revisar en pantalla bordes del porche, contacto de las botas y transición a la puerta.

### Porche y respuesta de la piel · 29 de diciembre

El cambio se aplica al modelo iluminado con cámara identificada de la etapa diurna. La cámara `stage2/201/file7_1` usa una curva en coordenadas 320 × 240 que aproxima el borde del techo. Se evalúa por apoyo, con una transición de 12 unidades. Bajo techo queda hasta un 6 % de la componente solar calculada y se desvanece la silueta proyectada. El contacto de las suelas se conserva. La estimación depende del encuadre de ese fondo.

Tras la prueba de las 18:50 se retiraron la desaturación de la piel y la reducción de rojo. Se recuperaron los coeficientes de color y volumen de piel de la versión 2.0. Se conserva el límite de sol bajo el techo y la oclusión adicional en la ropa. La entrada de la sala 201, vista 9, recibe luz ambiente cálida en sombra sin incrementar el sol ni su proyección. La exposición y el rebote se adaptan con una constante de 300 ms entre las vistas 4 y 9, también durante el cambio de una a otra. La componente solar mantiene 85 ms al oscurecer y 155 ms al aclarar. Se reinicia en los demás cambios de vista, al perder la muestra diurna o tras una pausa de 350 ms.

La prueba `porch_rejects_bright_tiles` con `PE2_TEST_PORCH` compara el apoyo (197,192) sobre baldosas con (120,172) en la arena. En pantalla falta comprobar la transición al caminar, color de las piernas y detalle en zonas oscuras.
