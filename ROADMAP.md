# Roadmap de PE2DD

Actualizado el 31 de diciembre de 2026.

| Prioridad | Línea | Estado | Diseño |
|---|---|---|---|
| 1 | Reemplazo de modelos 3D | Reemplazo GLB de Aya operativo · [Plan HD](#aya-hd) | [MODELS.md](src/docs/MODELS.md) |
| 2 | Pantalla panorámica 16:9 | Investigación terminada, sin prototipo | [WIDESCREEN.md](src/docs/WIDESCREEN.md) |
| 3 | Robustez de configuración y cachés | Pendiente | Esta página |
| 4 | Trazabilidad y red de seguridad | Pendiente | Esta página |
| 5 | Pipeline de assets del mod pe2dd | Pendiente | Esta página |
| 6 | Deuda técnica y documentación | Continuo | Esta página |
| 7 | Distribución en Linux y Steam Deck | Pendiente | Esta página |
| 8 | Migración a 64 bits | Fase 0 completa sin discos. [1.8 completa](src/docs/engine/ABI.md) en ARM64 e i686. 1.9 en curso en Mac, 528 de 617 pares compilados | [PLAN-64bits.md](PLAN-64bits.md) |

Las líneas 3 a 7 salen de una revisión estática del código del 22 de diciembre de 2026 (runtime, mods y host). La línea 3 son cambios cortos que evitan perder configuración o mostrar recursos viejos; conviene hacerla antes del prototipo panorámico.

Reglas para todas las líneas: cada paso es un cambio pequeño, medible y reversible, detrás de una opción que lo apaga; el comportamiento original es la referencia; compilación y checks según [AGENTS.md](AGENTS.md) en Steam Deck (destino `i686-pc-windows-msvc`), y las pruebas visuales las hace el usuario ejecutando el programa.

## 1. Reemplazo de modelos 3D

29 de diciembre · Fases 2 y 3 instaladas y activas por defecto. Luz según la posición de las suelas, proyección direccional, contacto reducido, cintura de fase 1, filtro de manos adjuntas y posprocesado SDR. Pasaron 105 pruebas, incluida la de Vulkan sin ventana. Pendientes comprobación visual en movimiento y medición de rendimiento. Detalles en [MODELS.md](src/docs/MODELS.md).

Que un mod dibuje mallas de mayor detalle en lugar de los modelos originales, con texturas propias, sin cambiar colisiones, animación ni cámara. PE2DD aporta el enganche, el formato del mod, el dibujo en la GPU del host y la exportación de los modelos del disco del jugador a `dumps/`; las mallas las aporta el autor del mod.

### Fases

| Fase | Entrega | Cómo se prueba | Estado |
|---|---|---|---|
| 0. Inventario | Clave por modelo en `tmdCreateModel`; traza `PE2_TRACE=models`; después la exportación a `dumps/models/<clave>.glb`. | Recorrer una zona: el personaje jugable y cada enemigo tienen clave estable entre partidas y discos. Abrir los `.glb` en Blender. | Identificación y exportación verificadas para Aya. Falta cobertura entre discos |
| 1. Dibujo de malla | Marcador en la OT, `Op::Mesh`, pipeline con profundidad, carga de mallas, texturas propias, luz básica. | Un modelo de prueba (el original exportado con más subdivisión) en lugar del personaje jugable: misma posición, animación y oclusión. Comparar capturas con y sin mod. | Dibujo probado en Deck. Profundidad interna escrita, sin compilar (`PE2_MODEL_DEPTH=1`) |
| 2. Paridad de efectos | Semitransparencia, culling invertido, mezcla de color, fundidos, destello de daño, habilidades especiales, sombras. | Escenas de cada efecto frente al original. | Pendiente |
| 3. 60 fps | `Op::Mesh` en el replay de `interp.rs`: interpolar las matrices por clave de parte. | Mismo recorrido con interpolación; sin saltos en cortes de cámara. | Pendiente |
| 4. Piel | Pesos entre partes vecinas. | Personaje jugable caminando y apuntando sin grietas en codos y rodillas. | Pesos implementados en CPU. Validar cada nueva malla |
| 5. Herramientas | `--mod-check` de modelos, presupuestos de memoria, documentación en [MODDING.md](src/docs/engine/MODDING.md). | Checks automáticos y un mod de ejemplo con modelos propios. | Pendiente |

La opción general `PE2_MODELS=0` para apagar el reemplazo ya está implementada.

### Avance

29 de diciembre · [Fase 6](src/docs/TRANSITIONS.md#ambiente-de-la-calle-diurna--29-de-diciembre). Solo cielo con nubes en movimiento y partículas ligeras de polvo en una cámara. Pendiente verificar en pantalla.

29 de diciembre · [Porche y piel](src/docs/MODELS.md#porche-y-respuesta-de-la-piel--29-de-diciembre). Límite solar bajo el porche, tono de piel de la versión 2.0 y adaptación entre el patio y la puerta. Pendiente de revisión en movimiento.

29 de diciembre · [Modelo 2.0 y fase 5](src/docs/MODELS.md#modelo-20-y-fase-5--29-de-diciembre) con perfil de material diurno, filtro por distancia y continuidad de luz en la calle. Falta evaluación visual.

29 de diciembre · Integración diurna con rebote del suelo, volumen, contacto de las suelas y acabado del material. Pendiente de revisión visual. Ver [detalle técnico](src/docs/MODELS.md#integración-del-modelo-en-la-etapa-diurna).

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

<a id="aya-hd"></a>

### Aya HD · punto de relevo del 28 de diciembre de 2026

**Alcance exclusivo** — Aya jugable. Conservar cámaras, fondos, HUD, colisiones, lógica, animaciones originales y armas externas. Buscar facciones legibles bajo el flequillo, mechones definidos, manos y botas con volumen, pliegues y costuras de la chaqueta violeta, falda oscura, insignia y cinturón, piel sin altas luces quemadas y contacto convincente de los pies con el suelo.

| [Captura del juego · 28 de diciembre de 2026](src/docs/aya-hd/aya-juego.png) | [Objetivo visual para Aya HD](src/docs/aya-hd/aya-objetivo.png) |
|---|---|
| ![Aya en el juego frente a la tienda](src/docs/aya-hd/aya-juego.png) | ![Referencia de Aya con el detalle deseado en rostro, cabello, ropa y botas](src/docs/aya-hd/aya-objetivo.png) |

La imagen de la derecha es una referencia artística. Comparar únicamente a Aya y su sombra de contacto.

**Primera tarea para quien retome el trabajo** — Registrar una comparación reproducible en la tienda con los GLB instalados. Después prototipar un pase WGPU opcional para Aya con profundidad interna, conservando inicialmente la pose CPU y el atlas actuales. Así se puede evaluar la mejora sin cambiar simultáneamente la geometría, los pesos ni la iluminación. Mantener disponible el dibujo HD actual para comparar. Para instalar otro GLB compatible ya basta preparar el recurso y usar su clave.

#### Evidencia y archivos instalados

Revisión de código local, binarios GLB y registros existentes, sin nueva ejecución gráfica el 28. La aprobación del 24 corresponde a una versión anterior del modelo 10200. Las notas v03–v11 anteriores describen iteraciones históricas. No asumir que los GLB actuales son la v11.

| Archivo en `data/mods/pe2dd/models/` | Vértices | Triángulos | Última carga observada en `game.log` |
|---|---:|---:|---|
| [9dfdb95656d65363.glb](data/mods/pe2dd/models/9dfdb95656d65363.glb) · 10200, zona inicial | 5.667 | 6.656 | 11:50:49 |
| [bb455a4fa4b6bf73.glb](data/mods/pe2dd/models/bb455a4fa4b6bf73.glb) · candidata para la tienda | 9.156 | 13.320 | 11:51:46 |

Ambos se llaman internamente `Aya White Elder`, con una malla, un material, PNG 2048 × 1024 y 19 articulaciones. El registro indica asociación por posición, ejes (-1,-1,1), escala 1000, error de huesos 0,000 y pérdida de pesos 0,0 %. Son resultados de estos archivos. La cercanía horaria a la captura de las 11:52:26 sugiere la segunda clave. Confirmar con `mesh drawn` y la cámara activa. `loaded` solo confirma la carga.

#### Recorrido del código

- [models.rs](src/crates/pe2-host/src/mods/models.rs) identifica el TMD y solicita el GLB por clave. [model_dump.rs](src/crates/pe2-host/src/mods/model_dump.rs) exporta originales a `data/dumps/models/`. [model_record.rs](src/crates/pe2-host/src/mods/model_record.rs) graba poses para analizar deformaciones en Blender.
- [hasm.c](src/decomp/src/main/pc/hasm.c) llama a `pc_model_mesh` en `tmdDrawModelStream`. Se usa un marcador en la tabla de ordenamiento (OT). Si falla la sustitución, se conserva el original. Revisar los motivos de omisión, especialmente semitransparencia, partes incompatibles y falta de atlas. [wants_textures](src/crates/pe2-host/src/mods/mod.rs) depende de la escala y los recursos activos. Probar un mod que solo contenga modelos.
- [model_mesh.rs](src/crates/pe2-host/src/mods/model_mesh.rs) implementa `request`, `parse`, `associate` y `pose`. La CPU deforma posiciones y normales, calcula la luz GTE por vértice, proyecta, descarta caras y ordena triángulos por profundidad media. La OT recibe una profundidad global del personaje. [hw.rs](src/crates/pe2-host/src/runtime/gpu/hw.rs) dibuja con WGPU y atlas sin prueba de profundidad interna. Diferenciar los cruces entre superficies de Aya de la oclusión frente al escenario y el arma.

#### Contrato actual para Blender

1. Partir del esqueleto de la variante correspondiente. GLB 2.0 con un único nodo de malla ligado a una piel, primitivas triangulares, `POSITION`, `NORMAL`, `TEXCOORD_0`, `JOINTS_0` y `WEIGHTS_0`. Conservar pose de reposo y matrices inversas compatibles. Los movimientos proceden del juego.
2. Los archivos actuales usan `root`, `pelvis`, `waist`, `chest`, `head` y, para cada prefijo `right_` y `left_`, `shoulder`, `upper_arm`, `forearm`, `hand`, `thigh`, `shin`, `foot`. El cargador admite nombres `part_XX` o asociación por posición. Conservar hasta cuatro influencias por vértice. El motor selecciona las cuatro mayores y renormaliza.
3. Cada primitiva necesita material con textura de color base. Todas deben compartir el mismo índice de textura PNG incrustada. Unificar las UV en un atlas. Hoy se rechazan múltiples nodos de malla, texturas de color distintas y JPEG. Opcional: un `normalTexture` común a todas las primitivas, con `TANGENT` exportado (en Blender, *Tangents* en la exportación glTF), que solo se usa con `PE2_MODEL_LIGHT=pixel`. Evitar esqueletos arbitrarios y materiales que dependan de PBR.
4. Guardar como `models/<clave de 16 dígitos hexadecimales>.glb` en el mod activo, sin sufijo de paleta. Preservar los archivos instalados antes de probar sustitutos. Reiniciar el juego entre pruebas.

#### Plan técnico propuesto, pendiente de implementación

| Orden | Trabajo | Criterio de aceptación |
|---|---|---|
| 1 | Medir el estado inicial y añadir un pase WGPU opcional con Z-buffer local de Aya, respetando el marcador OT. | Comparar los dos GLB. Revisar flequillo, falda, brazos, arma y oclusiones al girar. Mantener intacto el resto de la escena. |
| 2 | Admitir varios nodos de malla con esqueleto compartido, primitivas y texturas por material. | Cargar cuerpo, pelo y ropa separados. Probar también los GLB actuales y errores de recursos incompatibles. |
| 3 | Mantener geometría e índices en GPU. Enviar matrices por fotograma y migrar deformación, normales y proyección al vertex shader. | Comparar poses grabadas con la CPU, incluyendo articulaciones extremas, y medir tiempo de CPU y GPU. |
| 4 | Iluminar por píxel conservando dirección y ambiente GTE. Ajustar exposición y respuesta de piel, pelo, tejido, cuero y metal. | Comparar rostro en sombra, piernas y pelo al sol en varias cámaras sin perder detalle ni alterar el fondo. |
| 5 | Ampliar glTF con `baseColorTexture`, `normalTexture`, `TANGENT`, `metallicRoughnessTexture`, `occlusionTexture`, `emissiveTexture`, `alphaMode` y `doubleSided`. | Validar normales y brillo por material, recorte del cabello y compatibilidad con atlas único. |
| 6 | Probar sombra de contacto y después proyección adaptada al suelo por cámara. | Pies apoyados sin sombra duplicada ni proyección sobre paredes o elementos en primer plano. |
| 7 | Completar efectos y repetición interpolada de mallas en `interp.rs`. | Probar daño, fundidos, semitransparencia, habilidades y cortes a 60 fps sin saltos ni cambios visibles al modelo original. |
| 8 | Perfilar en Deck, documentar límites y ampliar `--mod-check`. | Registrar tiempos de cuadro, memoria y fallos por variante, comparar con la referencia y documentar cómo desactivar el cambio. |

**Paso 1, 28 de diciembre de 2026: compilado en la Deck (`bc8a07d`) y ejecutado con y sin la opción.** Solo cambia [hw.rs](src/crates/pe2-host/src/runtime/gpu/hw.rs). Con `PE2_MODEL_DEPTH=1`, cada malla de reemplazo se dibuja en un pase propio (`Op::Mesh`) con un búfer de profundidad `Depth32Float` del tamaño de la capa, que se limpia antes de cada malla. Así la malla se tapa a sí misma por píxel y conserva su lugar en la OT frente al escenario y al arma. El shader usa la profundidad de vista de cada vértice (`z_ndc = 1/z`, comparación `GreaterEqual`). Los texeles transparentes no escriben profundidad. La pose en CPU, el atlas, la luz y el orden de triángulos no cambian. Sin la variable se dibuja como antes y no se crean ni el pipeline ni la textura. A 8× la textura de profundidad ocupa 128 MiB de memoria de video; a 4×, 32 MiB. La línea `[models] … on screen` de `PE2_TRACE=models` termina en `depth buffer true` o `false`.

Para probarlo en la Deck: `./build.sh --check`, `./build.sh --test` y compilar. Después repetir el mismo recorrido de la tienda con `PE2_TRACE=models,cpu ./play.sh` y con `PE2_MODEL_DEPTH=1 PE2_TRACE=models,cpu ./play.sh`. `cpu` deja cada 10 s pasadas, dibujos e imágenes por segundo en `game.log`. Revisar flequillo, falda, brazos y manos frente al torso, el arma y las oclusiones al girar.

Medido en `game.log` (Vulkan, RADV, 8×, interpolación a 60 fps): el programa arranca en los dos modos sin errores de wgpu. Con la opción, `9dfdb95656d65363` y `bb455a4fa4b6bf73` salen con `depth buffer true`; sin ella, `bb455a4fa4b6bf73` sale con `false`. En la tienda, con `bb455a4fa4b6bf73` (6.886 de 13.320 triángulos dibujados), tres muestras de 10 s por modo:

| Modo | Pasadas/s | Imágenes/s | CPU (un núcleo) |
|---|---:|---:|---:|
| Sin opción | 56–58 | 55,2–57,3 | 52,2–55,3 % |
| `PE2_MODEL_DEPTH=1` | 164–179 | 56,4–59,8 | 53,6–58,9 % |

Las pasadas se triplican porque cada malla, también en los cuadros interpolados, abre la suya; las imágenes por segundo no bajan. Los recorridos no fueron idénticos (el segundo pasó por la demo) y no hay medición de tiempo de GPU. Revisión visual del usuario: sin diferencia visible con y sin la opción. El orden por triángulo ya resolvía bien estas mallas, así que el pase no mejora la imagen por sí solo; sirve de base para mallas en varias piezas y para una iluminación propia (pasos 2, 4 y 5). Los GLB instalados solo traen textura de color: los mapas de relieve y brillo del modelo generado se descartaron al exportar la v08.

**Pasos 4 y 5, primera parte, 28 de diciembre de 2026: escrito desde macOS, sin compilar ni probar.** Con `PE2_MODEL_LIGHT=pixel`, la luz de la GTE de las mallas de reemplazo se calcula por píxel con la misma fórmula que en la CPU: `clamp(128 · (BK + LCM · max(0, LLM · n)))`, con la normal y la tangente de vista interpoladas. Si el GLB trae `normalTexture` y `TANGENT` en todas sus primitivas, el mapa de relieve tuerce la normal antes de esa fórmula, con la convención de glTF (`b = cross(n, t) · w`) y su `scale`. Sin brillo especular: los mapas de metal y rugosidad todavía no se usan. Normal y tangente viajan empaquetadas a 10 bits por componente en campos de `GpuVertex` que la malla no usaba; los 22 valores de luz de cada malla van en el búfer `uploads` de la tanda, así que la repetición a 60 fps los conserva. El mapa ocupa una entrada propia del atlas (`TextureAtlasKey::ModelNormal`). Sin la variable, la malla se dibuja como antes. La línea `[models] loaded` dice `normal map WxH`, `no normal map` o por qué se ignoró, y `on screen` agrega `light pixel|vertex, normal map true|false`. Archivos: [model_mesh.rs](src/crates/pe2-host/src/mods/model_mesh.rs), [hw.rs](src/crates/pe2-host/src/runtime/gpu/hw.rs), [atlas.rs](src/crates/pe2-host/src/runtime/gpu/atlas.rs) y [gpu/mod.rs](src/crates/pe2-host/src/runtime/gpu/mod.rs). Pendiente: compilar; probar `pixel` con los GLB actuales, que no traen relieve y deberían verse casi iguales; y conseguir un GLB con mapa de relieve sobre las UV actuales. Los mapas originales (color, relieve y metal-rugosidad, 2048×2048) están en `sync/20261228-mapas-originales/`. Sus UV no coinciden con las de los dos GLB instalados (otra línea de modelo, color 2048×1024), pero sí con la v07, que los trae incrustados y sin `TANGENT`. Por eso, si un GLB trae `normalTexture` sin `TANGENT`, el cargador calcula las tangentes desde las UV (por triángulo, ortogonalizadas contra la normal y con el signo de la convención glTF), y la nota de `loaded` lo indica con `tangents generated`. El relieve original es suave: el mapa promedia (127, 127, 253). La prueba en la Deck usa la v07 en lugar de `9dfdb95656d65363` durante la demo (`sync/20261228-luz-por-pixel/`). Si el relieve se ve iluminado al revés en vertical, revisar el signo de la bitangente frente a la orientación de la matriz de vista.

**Paso 4, escena de comparación en Blender, 28 de diciembre de 2026.** [escena.py](sync/20261228-escena/escena.py) arma desde cero, con Blender 5.3.1 sin ventana, una escena fija para `bb455a4fa4b6bf73.glb`. Usa la pose de reposo, seis cámaras 4:3 a 2560 × 1920 con el campo de visión de H 230 (frente, tres cuartos y perfil, en primer plano y cuerpo entero), tres luces direccionales sin sombra y gestión de color Standard. Un grupo de nodos repite `mesh_light` de `812f3ed` sobre los valores de textura sin convertir, como el atlas `Rgba8Unorm`. Toma las luces de la escena como `LLM` y `LCM`; con `Parche` suma `rostro.patch`. Los renders van a `data/escena/renders/`, fuera de Git, y las comparaciones a `sync/20261228-escena/comparaciones/`. Hallazgos: la franja bajo la mandíbula ya viene pintada en la textura y cae en caras que miran hacia abajo. La zona de cuello del parche (columnas 1022–1164) cubre las piernas y la cadena, y deja fuera el cuello, cuya isla está en 888–997 × 917–1020. La franja negra del hombro es el canto de la solapa, de espaldas a las tres luces y con `BK` 0; no son normales invertidas. Diferencias con el programa: las tangentes de Blender, el antialias de Eevee en lugar de FXAA, una cámara en perspectiva centrada y luces inventadas, porque el registro no anota `LLM` ni `LCM`. Pendiente: aprobación visual del usuario.

**Paso 4, correcciones del modelo morado, 28 de diciembre de 2026: GLB instalado; cambios del programa en un parche sin compilar.** [modelo.py](sync/20261228-mejoras/modelo.py) rehace `bb455a4fa4b6bf73.glb` desde la versión anterior (SHA-256 `2fbac8f9…61aa`) y da siempre `a00473de…d6e5`. En la textura retoca 14.013 texeles: la cara inferior del mentón, que tenía dos parches de otro color, se rellena con el tono del borde frontal, y el frente del cuello sube hacia el tono medio del escote. El alfa no cambia y fuera de esas zonas no cambia ningún texel. Además alisa las normales de la cara y de la parte alta del cuello en 398 vértices, con 8 pasadas que solo promedian vecinos a menos de 70°. Posiciones, UV, pesos, esqueleto y mapa de relieve quedan idénticos. [programa.patch](sync/20261228-mejoras/programa.patch) reúne `rostro.patch` con dos arreglos. El primero corrige las zonas: el cuello pasa a su isla (888–997 × 917–1020) y la cara llega hasta el mentón sin tomar la mano. El segundo suaviza los bordes: con `PE2_MODEL_DEPTH=1`, cada malla se dibuja otra vez con `fs_edge`, que mezcla los texeles de alfa entre 0,004 y 0,5 con opacidad `2a`, con prueba de profundidad y sin escribirla. Así las puntas del pelo dejan de verse dentadas. `PE2_MODEL_EDGES=hard` lo desactiva, y la línea `on screen` agrega `soft edges true|false`. El WGSL se validó con wgpu en Metal: compila y crea los tres pipelines. Falta compilar el Rust, pasar `--check` y `--test`, y la aprobación visual en la Deck.

**Paso 4, color, piernas y piel, 29 de diciembre de 2026: modelo instalado y código escrito desde macOS, sin compilar ni probar.** Se sigue con la malla actual; el modelo nuevo queda fuera. [colores.py](sync/20261229-colores/colores.py) rehace `bb455a4fa4b6bf73.glb` desde `a00473de…d6e5` sin tocar posiciones, UV, normales, pesos, esqueleto ni alfa:

- **Sin opciones.** Ajusta el color de chaqueta, polera, cinturón, falda y botas con ganancias medidas contra la piel en la [imagen objetivo](src/docs/aya-hd/aya-objetivo.png).
- **`--relieve 0.35`.** Baja la inclinación del mapa de relieve de la chaqueta, que la hacía ver inflada.
- **`--piernas 1`.** Rehace el relieve de las piernas desde las articulaciones (rótula, huecos laterales, muslo y canilla) y agrega variación de tono. También corrige la costura de la tira de UV que comparten las dos piernas.
- **`--materiales`.** Agrega un mapa de materiales de 1024 × 512 (R piel, G pelo), enlazado desde `materials[0].extras.pe2MaterialMap.index`.

Con las tres opciones da `2dc77c68…f9d7` (4.817.648 bytes), ya instalado en `data/mods/pe2dd/models/`. Los cambios del programa en [hw.rs](src/crates/pe2-host/src/runtime/gpu/hw.rs), [atlas.rs](src/crates/pe2-host/src/runtime/gpu/atlas.rs) y [model_mesh.rs](src/crates/pe2-host/src/mods/model_mesh.rs) reemplazan al parche del 28:

- Conserva los bordes suaves y quita las zonas por coordenadas de UV.
- Lee el mapa de materiales como entrada de atlas (parámetro 22 de `uploads`).
- En la piel suma una dispersión cálida solo en la franja de paso entre luz y sombra (0,12, 0,035, 0,01 por canal, antes de `LCM`) y un brillo débil. El pelo recibe un brillo más marcado. Sin mapa, la luz queda igual que en `HEAD`.

El WGSL se validó con wgpu en Metal. Falta compilar el Rust, pasar `--check` y `--test`, y la aprobación visual en la Deck. El violeta y el café de la imagen objetivo vienen sobre todo de la luz cálida del lugar, no de la textura: quedan para las luces del entorno y la sombra en el suelo. Después siguen los brillos de cuero y tela y una herramienta de vista previa.

**Paso 4, medición de las luces de cada lugar, 29 de diciembre de 2026: escrito desde macOS, sin compilar.** Con `PE2_TRACE=models`, [models.rs](src/crates/pe2-host/src/mods/models.rs) anota en `game.log` `[models] <clave>: lights on screen <hash del fondo>, LLM …, LCM …, BK …` cada vez que un modelo se dibuja con una combinación nueva de fondo y luces, hasta 64 por modelo. `play.cmd`, y con él `play.sh`, fija `PE2_TRACE=models` si no viene definida, además de `PE2_MODEL_DEPTH=1` y `PE2_MODEL_LIGHT=pixel`, así que todo se prueba con `./play.sh` sin opciones. Con esos datos, la escena de Blender podrá usar las luces reales y se podrá diseñar la luz de cada lugar.

**Trabajo artístico paralelo.** Probar 35.000–50.000 triángulos, 6–10 piezas y 4–6 conjuntos de texturas de hasta 2K cuando exista soporte. Son objetivos sin medir. Mantener los 19 huesos y cuatro influencias inicialmente. Revisar axilas, cuello, hombros, rodillas, caderas, separación de piernas, agarre y alineación con el arma. Dejar para más adelante huesos auxiliares de rostro, dedos, cabello o falda.

#### Validación y continuidad

- Revisar `git status` y [AGENTS.md](AGENTS.md) antes de editar. El árbol contenía cambios locales durante la revisión. En Steam Deck usar `./build.sh --check` y `./build.sh --test` para cambios de código. Seguir las instrucciones del proyecto para instalar la compilación de prueba.
- Comparar `PE2_TRACE=models PE2_MODELS=0 ./play.sh` con `PE2_TRACE=models PE2_MODELS=1 ./play.sh` desde la misma partida, cámara y escala. Guardar cada registro por separado. Buscar `loaded`, `mesh drawn`, `mesh not drawn` y marcadores descartados. Verificar la clave en ambas zonas, partidas y discos. Registrar variantes adicionales de Aya.
- Repetir quieta, caminando, corriendo, girando, apuntando, disparando y recibiendo daño. Usar `PE2_MODEL_RECORD=30` para comparar deformaciones sobre las mismas poses. Medir tiempos de cuadro medianos y p95, uso de memoria y coste por malla. Comparar original, HD actual y nuevo pase.
- Decidir si hacen falta marcadores por parte solo si persisten errores de oclusión externa. Anotar en este apartado la versión probada, clave, cámara, resultados, incidencias y siguiente paso. Mantener separados los resultados medidos y las propuestas.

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

El 29 de diciembre se ajustaron los tonos medios de 76 exteriores de día al cargar fondos y máscaras. Falta validar las transiciones en pantalla. Véase [exposición de exteriores](src/docs/MODELS.md#exposición-de-exteriores-diurnos).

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

La fase 2 de la línea 8 ejecuta el programa en SteamOS sin Proton; al cerrarla dejan de aplicar los puntos de esta línea que dependen de Proton y el límite de memoria de 32 bits de la línea 6.

## 8. Migración a 64 bits

El 31 de diciembre se definió el [formato de casos](src/docs/engine/CASES.md) y se verificó el comparador con siete pruebas sintéticas en Python 3.9.6. En la Deck se aislaron [A y B](SYNC.md) y pasaron 114 pruebas del programa, 4 del importador y 7 del comparador. El diagnóstico de C pasó de 187/604 a 604/604 en una comprobación con las opciones de compilación. El diagnóstico corregido aprobó las 604 unidades y detectó una entrada inválida. En 0.5 pasaron 120 pruebas y coincidieron las dos ejecuciones de los doce casos sintéticos. Se corrigió la entrega de interrupciones durante la pausa. En 0.6 coincidieron los [16 casos externos de A y B](sync/20261231-64bits/externas.json). La copia instrumentada pasó 120 pruebas. En 0.7 se preparó la grabación y reproducción de tramos breves con perfiles aislados. En 0.8 se automatizaron las pruebas rápidas y ampliadas. Coincidieron los 12 casos repetidos y los 16 externos. Las sesiones reales se incorporarán cuando funcione la versión de 64 bits.

En la Deck se verificó i686 tras 1.5. Pasaron 604 unidades de C, 120 pruebas del programa y 4 del importador. Los doce casos sintéticos coincidieron con la referencia de 0.8.

En 1.5 el reescritor de direcciones generó y compiló para ARM64 la unidad de modelos 3D con la misma disposición de datos que i686. En el piloto, el código convertido creó un modelo desde su descripción y Rust leyó las mismas palabras. En todo el programa se generan 156 de 617 pares de unidad e imagen; las detenciones se concentran en unas pocas macros.

En 1.6 se verificaron las llamadas por imagen y firma. En 1.7 se comprobó la entrega cooperativa en el piloto ARM64, incluido el reinicio con audio detenido y con desvanecimiento de 34 refrescos. En 1.8 coincidieron los 71 estados de la lectura integrada en debug y release ARM64 y en release i686. El siguiente paso es generalizar el enlace en Mac.

Pruebas de referencia en la Deck, luego macOS ARM64, Linux x86-64 y Windows x64, con paridad completa en cada destino. Diseño, restricciones de plataforma, reglas de la reescritura de direcciones y avance en [PLAN-64bits.md](PLAN-64bits.md).

## Fuera del roadmap

- **Tirones en cambios de cámara y escenas mixtas**: resuelto. Lo que se ensayó y qué evitar queda en [TRANSITIONS.md](src/docs/TRANSITIONS.md). Se retoma solo si el usuario lo reabre.
- **Funciones PSX no emuladas que el juego probablemente no usa**: CD-DA (`CdlPlay`), MDEC monocromo, ruido, modulación y barridos de la SPU, dithering. Se retoman solo si aparece un fallo concreto.
