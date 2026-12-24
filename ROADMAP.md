# Roadmap de PE2DD

Actualizado el 23 de diciembre de 2026.

| Prioridad | Línea | Estado | Diseño |
|---|---|---|---|
| 1 | Reemplazo de modelos 3D | Fase 0 en curso | [MODELS.md](src/docs/MODELS.md) |
| 2 | Pantalla panorámica 16:9 | Investigación terminada, sin prototipo | [WIDESCREEN.md](src/docs/WIDESCREEN.md) |
| 3 | Robustez de configuración y cachés | Pendiente | Esta página |
| 4 | Trazabilidad y red de seguridad | Pendiente | Esta página |
| 5 | Pipeline de assets del mod pe2dd | Pendiente | Esta página |
| 6 | Deuda técnica y documentación | Continuo | Esta página |
| 7 | Distribución en Linux y Steam Deck | Pendiente | Esta página |

Las líneas 3 a 7 salen de una revisión estática del código del 22 de diciembre de 2026 (runtime, mods y host). La línea 3 son cambios cortos que evitan perder configuración o mostrar recursos viejos; conviene hacerla antes del prototipo panorámico.

Reglas para todas las líneas: cada paso es un cambio pequeño, medible y reversible, detrás de una opción que lo apaga; el comportamiento original es la referencia; compilación y checks se hacen en Windows (`i686-pc-windows-msvc`), y las pruebas visuales las hace el usuario ejecutando el programa.

## 1. Reemplazo de modelos 3D

Que un mod dibuje mallas de mayor detalle en lugar de los modelos originales, con texturas propias, sin cambiar colisiones, animación ni cámara. PE2DD aporta el enganche, el formato del mod, el dibujo en la GPU del host y la exportación de los modelos del disco del jugador a `dumps/`; las mallas las aporta el autor del mod.

### Fases

| Fase | Entrega | Cómo se prueba | Estado |
|---|---|---|---|
| 0. Inventario | Clave por modelo en `tmdCreateModel`; traza `PE2_TRACE=models`; después la exportación a `dumps/models/<clave>.glb`. | Recorrer una zona: el personaje jugable y cada enemigo tienen clave estable entre partidas y discos. Abrir los `.glb` en Blender. | Pasos 1 y 2 escritos; `cargo check` sin errores, sin probar |
| 1. Malla rígida | Marcador en la OT, `Op::Mesh`, pipeline con profundidad, carga de mallas, texturas propias, luz básica. | Un modelo de prueba (el original exportado con más subdivisión) en lugar del personaje jugable: misma posición, animación y oclusión. Comparar capturas con y sin mod. | Pendiente |
| 2. Paridad de efectos | Semitransparencia, culling invertido, mezcla de color, fundidos, destello de daño, habilidades especiales, sombras. | Escenas de cada efecto frente al original. | Pendiente |
| 3. 60 fps | `Op::Mesh` en el replay de `interp.rs`: interpolar las matrices por clave de parte. | Mismo recorrido con interpolación; sin saltos en cortes de cámara. | Pendiente |
| 4. Piel | Pesos entre partes vecinas. | Personaje jugable caminando y apuntando sin grietas en codos y rodillas. | Pendiente |
| 5. Herramientas | `--mod-check` de modelos, presupuestos de memoria, documentación en [MODDING.md](src/docs/engine/MODDING.md). | Checks automáticos y un mod de ejemplo con modelos propios. | Pendiente |

La opción general `PE2_MODELS=0` para apagar el reemplazo se agrega en la fase 1.

### Avance

**22 de diciembre de 2026**

- Análisis del pipeline de modelos en C (`TmdSource`, `TmdObject`, `tmdCreateModel`, `_tmdDrawModel`, `tmdDrawModelStream`) y en Rust (recorrido de la OT, `hw.rs`, claves de vértice de `pgxp.c` e `interp.rs`, reemplazo de texturas). Conclusiones y diseño en [MODELS.md](src/docs/MODELS.md).
- Fase 0, paso 1, escrito y sin compilar:
  - [models.rs](src/crates/pe2-host/src/mods/models.rs) (nuevo, registrado en `mods/mod.rs`): calcula la clave FNV-1a de 64 bits de cada `TmdSource` (número de partes, esqueleto y vértices) y la guarda por objeto. Con `PE2_TRACE=models` escribe en `game.log` cada modelo creado (`[models] created …`, o `not identified` si no se pudo leer) y la primera vez que se dibuja cada clave (`[models] drawn …`).
  - [tmd.c](src/decomp/src/main/tmd.c): `tmdCreateModel` llama a `pc_model_created` detrás de `#ifdef PC_PORT`.
  - [hasm.c](src/decomp/src/main/pc/hasm.c): `tmdDrawModelStream` llama a `pc_model_drawn` al empezar.
  - No cambia lo que se dibuja.

**23 de diciembre de 2026**

- Revisión del paso 1 sin compilador (desde macOS): offsets de `TmdObject` y `TmdSource` contra [tmd_types.h](src/decomp/include/main/tmd_types.h) correctos. `models.rs` valida que el objeto, la fuente, el esqueleto, la tabla de conteos y los vértices estén dentro de los 2 MiB de RAM antes de leerlos; si no, el modelo sale `not identified` en vez de tumbar el proceso.
- Fase 0, paso 2, escrito: [model_dump.rs](src/crates/pe2-host/src/mods/model_dump.rs) exporta cada modelo dibujado a `dumps/models/<clave>.glb` (y cada variante de paleta aparte) con malla, piel (una parte por hueso), texturas y materiales, para todos los tipos de cara que resuelve el programa; detalle en [MODELS.md](src/docs/MODELS.md). `PE2_MODEL_DUMP=1` (o `pose`), fijada en [play.cmd](play.cmd) si no viene definida. `read_vram` en [gpu/mod.rs](src/crates/pe2-host/src/runtime/gpu/mod.rs) lee la VRAM sin tocar el contador de generación.
- `cargo check --release -p pe2-host --tests` pasó desde macOS, antes de agregar las caras planas, las de color por esquina, las capas y las variantes de paleta, con `pe2game.lib` vacío y un compilador C ficticio para `openh264-sys2`. Faltan `cargo fmt`, `clippy`, los tests y la prueba en el programa.
- [MODELS.md](src/docs/MODELS.md) creado y agregado a la lista de documentos de [AGENTS.md](AGENTS.md).
- Lectura de las mallas decidida: `pe2.exe` lee el `.glb` exportado de Blender directamente desde `models/<clave>.glb` del mod ([model_mesh.rs](src/crates/pe2-host/src/mods/model_mesh.rs)), lo valida contra el esqueleto en memoria y lo deja en unidades del programa con piel de hasta 4 influencias por vértice. Agrega `serde_json` como dependencia directa (ya estaba en `Cargo.lock`). La malla de alta resolución del modelo 10200 cumple con la misma validación hecha antes con un script: 5.138 vértices, 7.961 triángulos, 19 huesos idénticos al esqueleto, 3,7 % de peso descartado como máximo. Escrito sin compilar; aún no se dibuja.
- Primer dump de la zona inicial (`data/dumps/models/`, 9 modelos): el modelo 10200 tiene la clave `9dfdb95656d65363` (variante de paleta `0006`), 19 partes, y su esqueleto en memoria coincide exactamente (traslaciones y padres) con el usado para la malla de alta resolución.
- Cargador probado en la Steam Deck: `[models] loaded 9dfdb95656d65363 …: 5138 vertices, 7961 triangles, 19 parts, joints by position, axes (-1,-1,1), scale 1000.000, bone error 0.000, dropped weight 3.7%, texture 2048x2048`. En pantalla se sigue viendo el original: falta el dibujo (fase 1 con piel).
- Dibujo de la malla escrito, sin compilar: marca en la OT desde `tmdDrawModelStream`, pose con piel, luz y proyección de la GTE en la CPU y dibujo con la textura de la malla desde el atlas; detalle en [MODELS.md](src/docs/MODELS.md). Primera prueba en la Steam Deck: seguía viéndose el original porque `pc_model_mesh` exigía el workspace de dibujo en la RAM principal y vive en el scratchpad; corregido, y con `PE2_TRACE=models` el log dice por qué no se dibuja una malla (`[models] mesh not drawn …`).
- **24 de diciembre de 2026**: el usuario aprobó en la Steam Deck el reemplazo del modelo 10200 por la malla de alta resolución en la zona inicial. Pendiente: efectos (semitransparencia y demás, hoy con el original), interpolación a 60 fps y oclusión por triángulo si hace falta.
- **24 de diciembre de 2026**: con una grabación de 30 s en la Steam Deck (`PE2_MODEL_RECORD=30`, 871 cuadros) se midió en Blender cuánto se estiran las aristas de la malla del modelo 10200 al caminar. La malla generada traía los brazos fusionados con la cintura (hasta 58 cm de estiramiento al levantar el brazo) y el cuello sin transición de pesos entre pecho y cabeza. Corregido en el `.blend` v03 de `sync/`: brazos separados del torso por debajo de la axila (1300 mm izquierda, 1340 mm derecha) según la forma de la malla, pesos suavizados en axilas y cuello. Estiramiento máximo de 58 a 9 cm; por cuadro, p90 de 37 a 8 cm. Al correr, las piernas se veían abiertas: la malla generada tenía las piernas separadas hacia afuera de los huesos (6 cm por lado en los tobillos, 3 cm en las rodillas), mientras que el esqueleto las junta hacia los pies. Se desplazaron hacia adentro siguiendo la línea de cada pierna, sin tocar la entrepierna (1087 vértices del GLB, hasta 6,6 cm); el centro de cada pierna queda a menos de 1 cm del hueso, como en el original. El GLB v03 pasa la validación del cargador y reemplaza al v01 en el mod; el usuario lo aprobó en la Steam Deck. Pendiente: quedan astillas finas en los costados de la chaqueta y el estiramiento propio de rodillas y caderas.
- **24 de diciembre de 2026**, GLB v04 (mismo `.blend` v03, con un respaldo oculto antes de cada paso): cara, mentón y pelo quedan con peso 1 de cabeza y la transición queda solo en el cuello (la grabación gira la cabeza hasta 77° respecto del pecho; antes el mentón se desviaba hasta 4 cm de la cabeza rígida, ahora 0). Las aberturas que dejó la separación de los brazos bajo cada axila se taparon con caras del color de la chaqueta: por ellas se veía el revés de la polera. Seis piezas sueltas de 2 a 4 vértices tomaron los pesos de la malla vecina (una punta de dedo seguía a la pelvis). Brazos y manos centrados en sus huesos: la malla iba 1 a 4 cm detrás del eje del brazo y las manos 2 cm hacia afuera, y al apuntar la muñeca gira hasta 100°. La costura dentada entre manga y espalda se alisó en las puntas. El GLB pasa la validación del cargador. Pendiente: aprobación en la Deck, dientes menores en esa costura con el brazo muy atrás y la postura (cuello corto bajo el cuello de la chaqueta, espalda alta abultada).
- **24 de diciembre de 2026**, GLB v05: las tapas planas de las axilas asomaban como aletas al balancear el brazo, porque a la manga le falta media pared interior (la malla generada usaba el costado del torso como cara interna del brazo). Se reemplazaron por un forro tubular dentro de cada manga, con los pesos del brazo, y un panel vertical dentro de cada costado del torso (`|x|` = 115 mm, z 1100–1340 mm), con los pesos del cuerpo, ambos con el punto más oscuro de la textura de la chaqueta. 4398 vértices, 8568 triángulos; pasa la validación del cargador. Pendiente: aprobación de los brazos en la Deck; después, la postura.
- **24 de diciembre de 2026**, GLB v06: forros y paneles reemplazados por paredes que siguen la superficie real. Para cada manga se lanzaron 24 rayos por anillo desde el eje del hueso (codo a 72 % del brazo, más un tramo del antebrazo) contra las caras del brazo; donde no hay pared (119 y 132 rayos) el radio se interpoló alrededor del anillo, y la pared queda 7 mm hacia adentro. En cada costado del torso, rayos horizontales en ±50° desde el eje vertical, z 1080–1365 mm. Pesos copiados de los vértices vecinos de brazo o cuerpo. 5345 vértices, 10352 triángulos; pasa la validación del cargador. Pendiente: aprobación en la Deck; queda un parche oscuro en el hombro con el brazo levantado.
- **24 de diciembre de 2026**, GLB v07: postura. Frente al original, la espalda alta sobresalía 3–4 cm y el cuello alto de la chaqueta (hasta 1460 mm) tapaba el cuello, así que la cabeza parecía hundida. Se subió 2 cm todo lo que sigue a la cabeza (en proporción a su peso), se bajó a la mitad el cuello oscuro de la chaqueta sobre 1400 mm y se aplanó la espalda entre 1120 y 1450 mm (hasta 15 %, solo vértices de torso). Desplazamiento máximo 3,1 cm; altura 1673 → 1693 mm. Estiramiento sin cambios (mediana 23 mm, máximo 88 mm). Pasa la validación del cargador. Pendiente: aprobación en la Deck.
- **24 de diciembre de 2026**, GLB v08: rodillas, hombros y tamaño. La rodilla pasaba de muslo a pierna en 2–4 cm y al doblarse quedaba en ángulo agudo; ahora la transición ocupa 12 cm (de 5 cm bajo la articulación a 7 cm sobre ella). Estiramiento: mediana 23 → 17 mm, máximo 88 → 65 mm, aristas sobre 40 mm 42 → 28, ninguna en rodillas. Al apuntar, el tramo alto de la pared oscura del costado (1240–1370 mm) asomaba como triángulos negros sobre el omóplato; se acercó al eje del torso hasta 30 %, sin huecos nuevos en reposo, carrera ni apuntado. Se exporta solo la textura de color (relieve y brillo no los usa el cargador): 10,7 → 4,8 MB. Pasa la validación del cargador. Pendiente: aprobación en la Deck.
- **24 de diciembre de 2026**, GLB v09: joroba. Perfil medido con rayos frente al original: la espalda quedaba 2–3,5 cm más atrás desde la cintura hasta la nuca, la nuca rellena (+3,5 cm) y el pecho 4–6 cm menos adelante. Se adelantó 2 cm el torso (espalda desde 1120 mm, frente desde 1220 mm, hasta 1520 mm, sin brazos), se entró 2,5 cm la nuca (1380–1540 mm) y se aplanó 1,5 cm el pelo de atrás. Espalda dentro de ±1 cm del original entre 1160 y 1480 mm; abdomen sin cambios. Estiramiento máximo 65 → 62 mm. Pasa la validación del cargador. Pendiente: aprobación en la Deck.
- **24 de diciembre de 2026**, GLB v10: curva del torso. Las siluetas de perfil seguían mostrando el torso en C: pecho 3–4 cm atrás, abdomen y borde de la chaqueta 2–3 cm adelante, zona lumbar sin arco (+1 a +2,7 cm) y cadera metida (−2 cm). Se aplicó un perfil de desplazamiento por altura, distinto para espalda y frente (máx. 3,6 cm, sin brazos): pecho adelante entre 1230 y 1430 mm, abdomen atrás entre 1090 y 1190 mm, lumbar adentro entre 1010 y 1270 mm y cadera afuera entre 930 y 1010 mm. Espalda dentro de ±0,7 cm y frente dentro de ±1,5 cm del original en reposo, salvo el borde de la chaqueta. Estiramiento sin cambios (máx. 62 mm). Pasa la validación del cargador. Pendiente: aprobación en la Deck.
- **24 de diciembre de 2026**, GLB v11: cara. Los desplazamientos de v09 y v10 se desvanecían entre 1400 y 1520 mm y alcanzaban mentón y mandíbula, que quedaron adelantados y alargados. Se descontaron en proporción al peso de la cabeza (332 vértices, máx. 13 mm); la cara vuelve a la de v08 y la espalda conserva la corrección. Pasa la validación del cargador. Pendiente: aprobación en la Deck.

### Siguiente paso

1. En Windows: compilar (`gen_units.py`, `build_game.py`, `cargo build --release`) y pasar `cargo fmt --all` (revisar el diff), `cargo clippy --release -p pe2-host --tests`, `cargo test --release -p pe2-host mods::model_dump` y, si el decomp está preparado con el disco, `decomp/tools/build-and-verify.sh` para confirmar que el build PSX no cambia.
2. Jugar un tramo con `PE2_TRACE=models` y revisar en `game.log` que el personaje jugable y cada enemigo tengan siempre la misma clave, entre partidas y entre los dos discos. Anotar los modelos que salgan `not identified`.
3. Con `play.cmd`, recorrer la primera zona y abrir en Blender los `.glb` de `data/dumps/models/` (*File → Import → glTF 2.0*): malla completa, texturas en su lugar, huesos que mueven cada parte. Anotar los `skipped` del log y los modelos que fallen.

### Decisiones pendientes

- **Marcadores en la OT**: uno por modelo (punto de partida) o uno por parte si la oclusión con el fondo lo pide.

## 2. Pantalla panorámica 16:9

Campo de visión 16:9 real, con 4:3 como predeterminado. Hallazgos, arquitectura y puntos de integración en [WIDESCREEN.md](src/docs/WIDESCREEN.md).

### Hallazgos de la revisión del runtime (22 de diciembre de 2026)

- **A favor**: la GTE no recorta a 320 px (SX satura en ±1024, [gte.c](src/port/src/gte.c)), la GPU solo descarta primitivas de más de 1023×511 ([hw.rs](src/crates/pe2-host/src/runtime/gpu/hw.rs)) y [hasm.c](src/decomp/src/main/pc/hasm.c) solo descarta por NCLIP: los vértices de los márgenes ya llegan al renderer. `Op`/`Chunk` graban el fotograma completo, el mismo mecanismo con el que `draw_between` lo repite.
- **Bloqueos**:
  - Un único `target` del tamaño de la VRAM escalada, un único uniform `size` en el vertex shader, y `scissor()`/`full()` contra ese ancho.
  - `copy` y `ToScratch` suponen las mismas coordenadas en target y scratch.
  - `Op::Picture` copia el fondo en (x, y), sin margen negativo.
  - `latch_on_card` recorta a `target.size()`.
  - `viewport` de [present.rs](src/crates/pe2-host/src/present.rs) fija 4:3, también en escalado entero.
  - `between` y `before` miden lo mismo que el target.
- **Memoria**: a 8× las cuatro capas (target, scratch, between, before) suman unos 512 MiB; la superficie ancha y sus capas de interpolación van encima.
- **Prototipo mínimo para el paso 1**: volver a ejecutar los `Op::Draw` del búfer activo sobre un target ancho con uniform, bind group y scissor propios, desplazado unos 53 px por lado a 1×; `viewport` con aspecto configurable. Copias de VRAM y efectos siguen en 4:3 en esa primera iteración.
- **Preparación**: antes del prototipo, sacar el WGSL de `hw.rs` a archivos `.wgsl` y el latch/front de [gpu/mod.rs](src/crates/pe2-host/src/runtime/gpu/mod.rs) a un módulo propio. La línea 1 (`Op::Mesh`) toca los mismos archivos.

### Plan

1. Modo experimental y superficie auxiliar GPU con márgenes limpios; verificar la alineación central con los fondos y máscaras actuales. Presentar 4:3 en escenas sin cobertura lateral si hace falta por jugabilidad. Un modo de diagnóstico puede mostrar los márgenes vacíos.
2. Comprobar que los polígonos que cruzan los límites originales continúan en los márgenes. Instrumentar primero los descartes y modificar solo las comparaciones relevantes; conservar colisiones, velocidad y proyección GTE.
3. Comparar capturas de la zona central en 4:3 y 16:9 a escala equivalente: personaje jugable, enemigos, armas, retículas, oclusores, cambios de cámara y efectos a distintas profundidades, incluyendo el intercambio de los dos búferes.
4. Adaptar el HUD y las superficies de pantalla completa: subtítulos, inventario, mapa, radar, video, menús y cinemáticas. Revisar escenas que reutilizan capturas del framebuffer (reflejos, transiciones).
5. Integrar con la interpolación y medir tiempos de render, consumo de GPU y estabilidad a 8×. Mantener los límites de caché y las optimizaciones de video existentes.
6. Compilar y probar según [BUILDING.md](src/docs/engine/BUILDING.md) y [AGENTS.md](AGENTS.md). Comparar comportamiento y rendimiento con el modo original, incluyendo memcard, orden de profundidad y escenas animadas.
7. Incorporar fondos y máscaras panorámicas cuando existan y ejecutar las verificaciones de recursos.

### Estado

Funciones e interfaces localizadas por revisión estática. Faltan prototipo ejecutable, mediciones de rendimiento y revisión de escenas concretas. No se ha modificado el motor.

## 3. Robustez de configuración y cachés

Problemas que pierden configuración, muestran recursos viejos sin avisar o llenan el disco. Cambios de pocos días.

| Paso | Entrega | Cómo se prueba | Estado |
|---|---|---|---|
| 1. pe2.toml | Si pe2.toml no parsea, el launcher avisa y no escribe el ejemplo encima (`Launcher::new` y `save` en [launcher.rs](src/crates/pe2-host/src/launcher.rs)). El menú de pausa no reescribe valores que no están entre sus opciones (`save` en [settings.rs](src/crates/pe2-host/src/settings.rs): hoy `exp_multiplier = 50` se guarda como 10). Escritura atómica (temporal y renombrado) en los dos. | pe2.toml con un error de sintaxis: el launcher avisa y el archivo queda intacto. Con `exp_multiplier = 50`, abrir y cerrar Opciones: sigue en 50. | Pendiente |
| 2. Caché RGBA | `rgba_cache::load` descarta el `.rgba` si el PNG es más nuevo o cambió de tamaño ([rgba_cache.rs](src/crates/pe2-host/src/mods/rgba_cache.rs)). | Retocar un fondo sin reconstruir la caché: se ve el nuevo. | Pendiente |
| 3. Caché de máscaras | Versión del generador en la firma de [mask_cache.rs](src/crates/pe2-host/src/mods/mask_cache.rs) y línea en `game.log` cuando la firma no coincide y se descarta. | Cambiar la versión: la caché se descarta con aviso en el log. | Pendiente |
| 4. Trazas | [camera_trace.rs](src/crates/pe2-host/src/camera_trace.rs) detrás de una opción (hoy se activa con `PE2_HOME`, que `play.cmd` siempre fija) y rotación de `camaras-8x.log` y `game.log`. | Sin la opción no se crea `camaras-8x.log`. | Pendiente |
| 5. Películas | `reverse-pairs.tsv` se lee una vez, no en cada `start()` con el lock del estado tomado (`is_paired_backdrop` en [movies.rs](src/crates/pe2-host/src/mods/movies.rs)). | Mismos pares en el log; sin lecturas de disco por película. | Pendiente |
| 6. Habilidades modernas | Clave `[video] modern_pe` en pe2.toml, activa por defecto; `PE2_MODERN_PE` sigue teniendo prioridad sobre el archivo ([gpu/mod.rs](src/crates/pe2-host/src/runtime/gpu/mod.rs), [config.rs](src/crates/pe2-host/src/config.rs), [pe2.example.toml](src/pe2.example.toml), [BUILDING.md](src/docs/engine/BUILDING.md)). | Con `modern_pe = false` las habilidades se ven como en la consola; sin la clave, con los efectos modernos. | Escrito, sin compilar. Agregar `modern_pe` a `data/pe2.toml` solo después de instalar el nuevo `pe2.exe`: el actual rechaza claves desconocidas y volvería a los valores por defecto |

## 4. Trazabilidad y red de seguridad

| Paso | Entrega | Cómo se prueba | Estado |
|---|---|---|---|
| 1. Versión embebida | `version.txt` con hash y fecha que alimenta `PE2_COMMIT` (hoy vale "unknown" sin `.git`, `build.rs`) y versión propia en lugar de 0.9.3, visible en `game.log` y el launcher. | La primera línea de `game.log` identifica el build. | Pendiente |
| 2. Instalación del exe | Script que guarda el exe de referencia con su SHA-256, lo reemplaza de forma atómica y permite volver atrás. | Instalar y revertir: los hashes coinciden. | `python tools/build.py --install` guarda `pe2-<sha256>.exe.bak` y reemplaza de forma atómica; volver atrás es copiar ese respaldo. Sin probar |
| 3. Errores visibles | Aviso en pantalla cuando falla abrir un disco, el boot o la lectura de pe2.toml (hoy solo van a `game.log`), con acceso al log. | Lanzar con un CHD inexistente: aparece el aviso. | Pendiente |
| 4. Tests acotados | Ida y vuelta y rechazo de archivos corruptos en `mask_cache` y `rgba_cache`; guardado de settings que conserve valores fuera del menú; `stream::allocate`; `interp::ways_back`; parseo de `reverse-pairs.tsv` y del índice `hash-frames` de películas. | `cargo test --release -p pe2-host`. | Pendiente |
| 5. Build reproducible | `cargo fmt` en `camera_trace.rs` y `main.rs` (hoy fallaría `--check`), `rust-toolchain.toml` y versión de LLVM fijada en [BUILDING.md](src/docs/engine/BUILDING.md). | `cargo fmt --all --check` y `cargo clippy --release -p pe2-host --tests` sin avisos. | Pendiente |

## 5. Pipeline de assets del mod pe2dd

Hoy el mod tiene 1760 fondos (7,5 GB), 752 texturas por cámara (563 MB), 194 texturas globales y 46 películas.

| Paso | Entrega | Cómo se prueba | Estado |
|---|---|---|---|
| 1. Validación | `--mod-check` exige a los fondos un múltiplo entero de 320×240, como el generador de máscaras; hoy solo pide 4:3 y un 1440×1080 pasa sin generar máscaras ni avisar ([kit.rs](src/crates/pe2-host/src/mods/kit.rs)). | Un fondo de prueba de 1440×1080 sale como error. | Pendiente |
| 2. Cachés incrementales | `--build-mask-rgba-cache` no aborta si la carpeta existe y rehace solo lo que cambió; `--build-rgba-cache` detecta PNG cambiados. | Cambiar un PNG y reconstruir: solo se rehace ese. | Pendiente |
| 3. Cobertura | Catálogo de lugares de fondo sacado del disco del jugador (`background-places.tsv` solo registra lo que el mod pide, así que no mide cobertura) e informe por etapa: cobertura, resolución 4×/8× y texturas por cámara. | El informe muestra stage5 (mayormente a 4×) y stage2 (39 texturas por cámara frente a 113–275 en las demás). | Pendiente |
| 4. Poda | Correr `--dynamic-masks-audit` y decidir si sobran PNG de `textures-by-camera` que las máscaras generadas tapan siempre. | TSV de la auditoría guardado y lista de PNG nunca usadas. | Pendiente |
| 5. Orquestación | Un comando que encadene check, cachés y auditoría, con resumen. | Un lote nuevo se valida con un solo comando. | Pendiente |
| 6. Fondos panorámicos | Herramienta para ampliar los fondos por los lados y generar sus máscaras; la necesita el paso 7 de la línea 2. | Una cámara ampliada se ve alineada en 16:9. | Pendiente |

## 6. Deuda técnica y documentación

Se hace cuando otra línea toca el archivo, no como trabajo aparte.

- **Una sola definición de opciones**: hoy hay cuatro (`config.rs`, `DEFS` de `settings.rs`, `Settings` de `launcher.rs`, `recomplauncher.json`) y ya divergen: sin la clave `scale`, el runtime usa 1× y el menú de pausa muestra 4×. `[cheats]` y `combat_menu_speed` solo se cambian desde el menú de pausa.
- **Archivos grandes**: `hw.rs` (WGSL, seguimiento de áreas, reemplazos, imágenes, replay), `gpu/mod.rs` (GP0, libgpu, película de fondo, latch), `launcher.rs`, los modos de herramienta de `main.rs`, `movies.rs` y `mods/mod.rs`.
- **Duplicación**: el LRU de `Library::trim` y el de `dynamic_masks`; dos formatos binarios de caché con la misma validación; tres lecturas del framebuffer casi iguales.
- **Carga de recursos**: pool acotado en lugar de un hilo por archivo en `Library::get`; reintento de cargas fallidas, que hoy no se reintentan en la sesión; medir los presupuestos de memoria, que suman unos 1,28 GiB nominales en un proceso de 32 bits.
- **Locks y panics**: un panic con un lock tomado envenena el Mutex y hace caer cada acceso posterior (27 `lock().unwrap()` en `movies.rs`); un panic dentro de un `extern "C"` aborta el proceso.
- **Errores que se tragan**: un sector de CD que falla se entrega a ceros (`cdrom.rs`); `read_down` devuelve `None` sin aviso (`hw.rs`).
- **Rendimiento**, solo si una medición lo pide: lecturas del framebuffer síncronas con buffer nuevo cada vez, un `Vec` por triángulo, un submit por `run`, `draw_between` que redibuja el fotograma completo.
- **Documentación**: formato del mod pe2dd en [MODDING.md](src/docs/engine/MODDING.md) (`textures-by-camera`, máscaras dinámicas, cachés RGBA, `reverse-pairs.tsv`, `camaras-8x.log`); los modos `--*-check`, `--build-*-cache` y `--camera-pieces-from-backgrounds` en `USAGE` de `main.rs`.

## 7. Distribución en Linux y Steam Deck

- `play.sh` busca Proton en todas las bibliotecas de Steam (`libraryfolders.vdf`), no solo en la principal; en una Steam Deck con Proton en la tarjeta SD hoy no lo encontraría.
- `PE2_HOME` definido una sola vez y un solo proceso escribiendo `game.log`; hoy lo hacen `play.sh` y `play.cmd`.
- Perfil Steam Deck con escala 3–4× usando el `deck_mode` existente; `PE2DD.desktop` sin "8×" fijo en el nombre.

## Fuera del roadmap

- **Tirones en cambios de cámara y escenas mixtas**: resuelto. Lo que se ensayó y qué evitar queda en [TRANSITIONS.md](src/docs/TRANSITIONS.md). Se retoma solo si el usuario lo reabre.
- **Funciones PSX no emuladas que el juego probablemente no usa**: CD-DA (`CdlPlay`), MDEC monocromo, ruido, modulación y barridos de la SPU, dithering. Se retoman solo si aparece un fallo concreto.
