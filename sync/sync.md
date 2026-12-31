# sync.md

Archivo de traspaso del proyecto. Mantener las reglas de [AGENTS.md](../AGENTS.md). Al terminar, reescribir este archivo con los resultados y los pasos pendientes.

## Mac · 31 de diciembre de 2026 · Migración a 64 bits, traspaso a Codex

Trabajar solo en la rama local `64bits`, creada desde `master` (`5398643`). Commits del día: `4d177b0`, `4491204`, `dd0f996` y el de este traspaso. Se pueden hacer los commits que hagan falta. Nunca hacer push: lo hace el usuario.

### Estado

- [PLAN-64bits.md](../PLAN-64bits.md) revisado contra el código: referencias corregidas, sección «Restricciones de plataforma verificadas» y subsección «Reglas de la reescritura» en la fase 1. [ROADMAP.md](../ROADMAP.md) tiene la línea 8 y [AGENTS.md](../AGENTS.md) una excepción a la regla de no compilar en macOS a partir de la tarea 1.1.
- Decisión del usuario: el C del programa se convierte con el reescritor de fuentes del plan. Se descartó compilarlo como módulo aparte de 32 bits. No volver a proponerlo salvo que el piloto de la fase 1 demuestre que la reescritura no es viable.
- Tareas 0.1 y 0.2 aplazadas por el usuario hasta una sesión en la Deck. Siguen 0.3 y 0.4, que se hacen en Python y no requieren compilar; el Mac tiene Python 3.9.6, así que el código debe funcionar con 3.9.
- No hay código nuevo todavía. Las 36 tareas siguen pendientes.

### Propuesta para 0.3 y 0.4

Es un punto de partida, no un diseño cerrado. Ajustarlo si el código lo pide y dejar la decisión en el plan.

- **Formato.** Un archivo JSON Lines por caso. La primera línea es `case`: versión del formato, nombre del caso, revisión, arquitectura, configuración, semilla y entradas. Le siguen `event` (`seq`, nombre y datos, en orden lógico) y `state` (`seq`, nombre y campos, con direcciones originales en texto `0x8xxxxxxx`). La última línea es `end`: estado `ok`, `fail` o `skipped` con motivo, y el número de registros. Las mediciones de tiempo van a un archivo aparte, `<caso>.timing.jsonl`, que el comparador no lee.
- **Datos excluidos.** Las claves que empiezan con `_` son informativas y no se comparan. Una cadena `0x` de más de 8 dígitos se rechaza como posible puntero del proceso. No se registran bytes de relleno ni horas absolutas.
- **Comparador** (`src/tools/compare_cases.py`). Revisión y arquitectura no se comparan. Configuración, semilla y entradas sí; si difieren, la comparación es inválida. Informa el primer punto de divergencia, con la línea y el `seq` de cada archivo, la ruta del campo y el motivo: valor distinto, dos registros intercambiados, registros de más o de menos, registro truncado (la última línea no es JSON válido) o final ausente. Un caso `skipped` queda pendiente, nunca coincide. El código de salida del proceso que generó el registro no cuenta. El comparador sale con 0 si coinciden, 1 si divergen, 2 si un registro está incompleto o es inválido, y 3 si queda pendiente.
- **Reproducciones.** `runtime/replay.rs` escribe en stderr `pe2: replay: out of step at update N: …` (posición u orientación distintas, líneas 369–393), `pe2: replay: update N came after X blanks, Y when recorded` (temporal: a la serie aparte) y `pe2: replay: done at update N`. Sin la línea `done`, la reproducción está incompleta aunque `PE2_REPLAY_EXIT` cierre con código 0 (líneas 297–318). Un adaptador puede convertir esas líneas de `game.log` al formato de arriba.
- **Pruebas de 0.4.** Con `unittest`, pocas y precisas: un caso repetido coincide; un campo alterado diverge en su `seq`; dos eventos intercambiados se informan como tales; un registro truncado y uno sin final dan 2, también si el proceso terminó con 0; un `skipped` da 3.
- Documentar el formato en un archivo nuevo de `src/docs/engine/` y actualizar `PLAN-64bits.md` y `ROADMAP.md` al cerrar cada tarea.

### Notas para 0.1, cuando se retome en la Deck

- A es el `pe2.exe` instalado en la Deck. El `pe2.exe` local del Mac es del 21 de diciembre y no sirve como A.
- Para identificar A: SHA-256, tamaño, fecha y ruta del PDB que guarda el ejecutable (registro CodeView), que indica perfil y carpeta de compilación. Compararlo con `src/target/i686-pc-windows-msvc/{debug,release}/pe2.exe` y con los respaldos `pe2-*.exe.bak`. Registrar `HEAD` y `git status` del árbol de la Deck.
- Ajustes y mods: hashes de `data/pe2.toml`, `play.sh`, `play.cmd` y `PE2DD.desktop`, las variables que fijan y un manifiesto de `data/mods/` con ruta, tamaño y SHA-256. Si el manifiesto es grande, dejarlo fuera de Git y anotar su hash.
- B se compila en un worktree del commit base (`git merge-base 64bits master`), no en el árbol principal, para no tocar `src/target/` ni `pe2.exe`. El worktree no trae los binarios de `toolchain/`, que están ignorados, y `build.sh` los busca en su propia carpeta. Enlazar `bin`, `cargo`, `rustup`, `sysroot`, `windows-sdk`, `windows-cache` y `packages` de la toolchain principal dentro del `toolchain/` del worktree (quedan ignorados) y ejecutar allí `./build.sh --no-install`. Sin `src/decomp/build`, `gen_units.py` usa `snapshot/`: registrar qué fuente usó. `PE2_COMMIT` sale del git del worktree.
- Al terminar, comprobar que el hash de A no cambió y que `git status` del árbol principal sigue igual.

### Preferencias del usuario

- Español en respuestas y documentos; con el usuario, lenguaje llano y sin jerga.
- Código nuevo sin comentarios ni docstrings. Constantes e interfaces de un solo uso, escritas donde se usan.
- Pruebas pocas, acotadas y precisas; no probar textos ni registros.
- Commits en Conventional Commits, con tipo y ámbito en inglés y descripción en español. Sin créditos a IA ni `Co-Authored-By`, y sin mencionar otros proyectos.

### Respuesta

Reescribir esta sección con lo hecho, los comandos, los resultados, los fallos y los commits. Dejar las evidencias en `sync/20261231-64bits/`. El usuario volverá a pedir «lee sync.md».

## Deck · 29 de diciembre · Fase 6 simplificada

Instalada la variante con cielo animado y polvo ligero solamente. Respaldo `pe2-133ea4ab41e3.exe.bak`. En `sync/20261229-cielo-polvo/` constan las huellas y las 114 pruebas correctas, incluida Vulkan sin ventana. Queda pendiente comprobar en pantalla. El programa sigue cerrado.

## Deck · 29 de diciembre de 2026 · Fase 6

Instalado `133ea4ab41e3`, respaldo verificado `pe2-d264e07a1ed2.exe.bak`. Solo en `stage2/201/file2_1`, el presentador anima nubes, vegetación, polvo, reverberación térmica y sombras de nubes. Desactivación mediante `PE2_WEATHER=0`. Ver `src/docs/TRANSITIONS.md`. En `sync/20261229-escena-viva/` constan huellas, comprobaciones del fondo en Vulkan y resultado final de 114 pruebas en `verified.log`. No se abrió el programa. Pendiente revisar el movimiento en pantalla, contornos y rendimiento. Las capturas internas pueden omitir los efectos de presentación.

## Deck · 29 de diciembre de 2026 · Esquina y tono anterior

Instalado `d264e07a1ed2`, respaldo `pe2-706385b90beb.exe.bak`. Las dos capturas útiles de las 18:50 muestran las vistas 9 y 4 de la sala 201. No se visitó el porche en el registro de esta prueba. Se restauró la respuesta de piel de la versión 2.0 y se añadió rebote cálido y adaptación ambiental entre el patio y la esquina. Fondos y GLB intactos. 113 pruebas correctas en `sync/20261229-esquina/final.log`. Pendiente comprobar en movimiento la puerta, el patio y el porche. Programa cerrado.

## Deck · 29 de diciembre de 2026 · Porche y piel

Instalado `706385b90beb`, respaldo verificado `pe2-f696a24761d5.exe.bak`. Solo en la etapa diurna se ajustaron la respuesta al techo de la vista 7 de la sala 201, la temperatura, la piel, la adaptación y la oclusión. Sin cambios en los 351 fondos, la restauración de la calle ni el modelo 2.0. 112 pruebas correctas. En `sync/20261229-porche/porch.log` la componente solar sobre la baldosa pasa de 0,736 a 0,044 y en la arena sigue en 1,000. No se abrió el programa. Pendiente ver color de piel y transición al caminar bajo el techo.

## Deck · 29 de diciembre de 2026 · Calle y entrada

En la sesión de las 18:30 se perdió la luz por nuevas transferencias en las vistas 2 y 3 de la sala 201. Se sustituyó la lista de superposiciones por la vista vinculada, se instaló una restauración local para la vista 2 y se aclararon las sombras de la 9. Ver `src/docs/MODELS.md`. Ejecutable `f696a24761d5`, respaldo `pe2-fe696d5b8c51.exe.bak`. 110 pruebas correctas. Registro y huellas en `sync/20261229-calle/`. El PNG de `data/mods/pe2dd/restored/` queda local fuera de Git. No se abrió el programa. Verificar en la próxima sesión las sombras de la calle y patio, el borde del porche y la entrada.

## Deck · 29 de diciembre de 2026 · Modelo 2.0 y fase 5 instalados

Versión diurna activa con perfil de materiales por vértice y continuidad de iluminación para las superposiciones observadas en la sala 201. GLB instalado `b19dc1051d47`, original `2dc77c680652` en `sync/20261229-modelo-v2/original-v1/`. Ejecutable `fe696d5b8c51`, respaldo `pe2-ef863dc2963a.exe.bak`. Para revertir ambos, restaurar el GLB y el ejecutable juntos con el programa cerrado. Huellas completas, generador y registro en `sync/20261229-modelo-v2/`. Se verificaron los 351 fondos originales, el búfer previo del modelo y 108 pruebas sin fallos. No se abrió el programa. Pendiente comparar calle, teléfono y auto con capturas equivalentes y observar rendimiento. Detalle en `src/docs/MODELS.md`.

## Deck · 29 de diciembre de 2026 · Integración diurna instalada

Ejecutable `ef863dc2963a589a36b38a9b57d84313fe517d2f40a11ae170a45be877810bd8`, respaldo verificado `pe2-fcf865a71ddb.exe.bak`. Formato y Clippy sin advertencias, 107 pruebas correctas con Vulkan sin ventana. Registro y huellas en `sync/20261229-integracion/`. Se conservaron los 351 PNG de stage2 y el GLB. Solo en la etapa diurna se sincronizan muestras y exposición, se calcula el rebote del suelo, se refuerzan el volumen y el contacto y se ajusta el acabado. No se abrió el programa. Pendiente revisar en movimiento las botas, las piernas y el grano frente al teléfono. Ver `src/docs/MODELS.md`.

## Deck · 29 de diciembre de 2026 · Exteriores de día

Instalado `fcf865a71ddb5c0618462537f17b29d11583f52d204fe1b67d874964622e966f`, respaldo verificado `pe2-69bab88effae.exe.bak`. Formato, Clippy y 106 pruebas correctas en `sync/20261229-luz-dia/verified.log`. De 351 vistas de stage2, 76 exteriores reciben una curva por cámara en fondo y máscara. Referencia file2_1 de la zona 101 intacta (156). Medianas estimadas en file4_0 de 108 a 150 y file6_0 de 118 a 151. Sin cambios a modelos, sombras, interiores ni noche. Pendiente comprobar en pantalla el paso del auto a la calle y el teléfono, incluidos bordes de oclusión. No se inició la nueva versión.

## Deck · 29 de diciembre de 2026 · Luz por posición instalada

El registro anterior de las 15:33:22 confirmó `hand drawn by replacement` para las dos manos. Se conservan filtro, cintura y GLB. Se redujo la opacidad central de contacto de 0,75 a 0,62 y se añadió luz por posición y proyección de la silueta en ground.rs y hw.rs. Ver src/docs/MODELS.md.

Se ejecutaron ./build.sh --check --test, formato, Clippy y la suite ampliada con PE2_TEST_SURFACE_GLB, PE2_TEST_VULKAN=1 y PE2_TEST_FLOOR apuntando a stage2_101_file2_1.png. Mismas versiones de herramientas. 105 pruebas correctas. Brillo 55,4 y 160,3 en las dos posiciones conocidas. Proyección ausente bajo el automóvil y activa al sol. Pruebas de pose a dos distancias. Resultados en sync/20261229-piel/deck/luz-posicional/ (final.log, clippy-final.log, pruebas-final.log, instalacion.log y hashes.txt). Respaldo verificado, instalación atómica con install() y comparación binaria posterior.

No se abrió el programa. Pendiente comprobar en movimiento la transición junto al automóvil, el apoyo bajo las botas, las sombras sobre escalones y el rendimiento. Revisar `ground light` en game.log. Sin push.

```
69bab88effae53a8814a68867fb8d551cc1a4c130df8f931b698c529308fa797  pe2.exe
24b10af0f3b89df1863ea03955d3a2eba2c52d6a32ea5c9066c523d83b0fcd1e  pe2-24b10af0f3b8.exe.bak
69bab88effae53a8814a68867fb8d551cc1a4c130df8f931b698c529308fa797  src/target/i686-pc-windows-msvc/release/pe2.exe
2dc77c680652489be5f6aedfeac8a7545ed3cf30b5a55fdfc0aa2ce92dd0f9d7  data/mods/pe2dd/models/bb455a4fa4b6bf73.glb
```

## Historial · Ajuste de Dryfield

En la toma de las 15:24:57 aparecieron una franja negra de cintura y manos anaranjadas. El registro identifica dos objetos de 23 vértices independientes del cuerpo HD y el arma. El GLB ya contiene manos. Se eliminó el forro de cintura y el descarte especial. Manos y cintura conservan el sombreado de fase 1. Se añadió el filtro condicional de piezas adjuntas descrito en src/docs/MODELS.md. El GLB se conserva sin cambios.

Iluminación intensa por defecto y sombras de mayor alcance. Comparar `./play.sh` con `PE2_AMBIENT=0.5 ./play.sh` en la misma cámara. Confirmar en el registro las dos líneas `hand drawn by replacement`, el agarre visible y el apoyo de las botas. Si aparece `original hand retained`, revisar el orden de los marcadores y el padre. Sin validación visual. El programa no se abrió tras estos cambios.

En sync/20261229-piel/deck/ajuste-dryfield/ están modelos-antes.log, medir.py, mediciones.txt, final.log, instalacion.log y hashes.txt. Mismas herramientas. ./build.sh --check --test con GLB y Vulkan sin ventana, 102 pruebas correctas. Instalación atómica mediante install() de src/tools/build.py y comparación binaria. Sin push.

```
24b10af0f3b89df1863ea03955d3a2eba2c52d6a32ea5c9066c523d83b0fcd1e  pe2.exe
8b0d83f26f1c7c13a8faeef610215459a30833a4d0de212d254db19b7daa8ab6  pe2-8b0d83f26f1c.exe.bak
24b10af0f3b89df1863ea03955d3a2eba2c52d6a32ea5c9066c523d83b0fcd1e  src/target/i686-pc-windows-msvc/release/pe2.exe
2dc77c680652489be5f6aedfeac8a7545ed3cf30b5a55fdfc0aa2ce92dd0f9d7  data/mods/pe2dd/models/bb455a4fa4b6bf73.glb
```

## Historial · Primera prueba de fases 2 y 3

Por petición del usuario, ambas activas con `./play.sh`. Programa cerrado durante la implementación. Sin push. El GLB permanece intacto. Ver src/docs/MODELS.md para los mecanismos, limitaciones y opciones de comparación.

- Fase 2. Oclusión en reposo, forro interior de cintura, sombras de contacto por suela, tinte del suelo para el primer teléfono de Dryfield y contraste localizado en las piernas. Se usó la captura de fase 1 de las 14:57:32. La comparación numérica de 5120 muestras de luz difusa pasa de P05/P95 0,540/1,429 a 0,450/1,523 para piel con peso de pierna completo.
- Fase 3. FXAA adaptativo, brillo selectivo y corrección de tonos. En Vulkan sin ventana se midieron negro, borde, blanco y gris de un patrón antes [0,0,255,128] y después [0,12,255,129]. El resultado de pantalla incluye la interfaz. Las capturas internas omiten este último paso.
- Verificación en sync/20261229-piel/deck/ con las versiones de fase 1. En fase2/ están modelo.log, contraste.py y contraste.txt. En fase3/ están pruebas.log, final.log, instalacion.log y hashes.txt. Se ejecutó ./build.sh --check --test con pruebas del GLB y Vulkan activadas, 100 correctas. Se corrigieron las advertencias de Clippy. Respaldo comprobado antes de instalar con install() de src/tools/build.py y comparación binaria posterior.
- Pendiente revisar en pantalla los apoyos en movimiento, cintura al girar, legibilidad de texto, contraste y rendimiento. La sombra no conoce la geometría del fondo. No abrir sin petición del usuario.

```
8b0d83f26f1c7c13a8faeef610215459a30833a4d0de212d254db19b7daa8ab6  pe2.exe
498995c45f3c78cbc36daafff9de1fa1034d5615f18f65d1e33b90e65be5402d  pe2-498995c45f3c.exe.bak
8b0d83f26f1c7c13a8faeef610215459a30833a4d0de212d254db19b7daa8ab6  src/target/i686-pc-windows-msvc/release/pe2.exe
2dc77c680652489be5f6aedfeac8a7545ed3cf30b5a55fdfc0aa2ce92dd0f9d7  data/mods/pe2dd/models/bb455a4fa4b6bf73.glb
```

## Historial · Fase 1

Se modificó hw.rs para suavizar la luz difusa, controlar la saturación de la piel y separar la rugosidad de piel, pelo y resto. Malla y texturas intactas. Comparar ./play.sh con PE2_MODEL_SHADING=legacy ./play.sh cuando se autorice. Revisar manos, cara, pelo, contraste y rendimiento. Las capturas de abajo corresponden al ejecutable previo.

./build.sh --check --test pasó (95 pruebas, incluida validación WGSL). Persiste la advertencia anterior de Clippy. Instalación atómica mediante install() de src/tools/build.py, respaldo y comparación byte a byte. En sync/20261229-piel/deck/fase1/ quedaron verificacion.log, hashes.txt, medir.py y medicion.txt. Simulación de ganancia difusa, sin renderizar, con cinco configuraciones y 5120 muestras. P05 de 0,252 a 0,540 y P95 de 2,012 a 1,429.

```
498995c45f3c78cbc36daafff9de1fa1034d5615f18f65d1e33b90e65be5402d  pe2.exe
f94c3dd2f39ea28d196858edaabb95c3a05ba9aba9f29ab42a1db45f00bbea7c  pe2-f94c3dd2f39e.exe.bak
2dc77c680652489be5f6aedfeac8a7545ed3cf30b5a55fdfc0aa2ce92dd0f9d7  data/mods/pe2dd/models/bb455a4fa4b6bf73.glb
```

## Compilación previa y prueba en Dryfield

Revisión local fff4c4e. El usuario confirmó que ya había hecho pull. El intento adicional de git pull --ff-only falló por autenticación SSH. Sin push.

- `./build.sh --check` pasó. Formato correcto. Clippy avisó de type_complexity en models.rs:20 (LIGHTS).
- `./build.sh --test` pasó las 95 pruebas.
- Respaldo comprobado con cmp antes de instalar. `./build.sh` instaló el ejecutable de forma atómica. Coincide byte a byte con release.
- GLB verificado con mapa de materiales en imagen 2 de 1024 × 512. Lanzador configurado. Carga confirmada en pantalla con profundidad, bordes suaves, luz por píxel y ambos mapas activos.

Resultados en `sync/20261229-piel/deck/` (check.log, test.log, build.log, antes.txt, versiones.txt y hashes.txt).

```
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c0c 2026-11-05)
clang version 22.1.8
Python 3.14.6
f94c3dd2f39ea28d196858edaabb95c3a05ba9aba9f29ab42a1db45f00bbea7c  pe2.exe
4ff123684f30aecb919555700f9f57a7e817ad32472b8293702040840ab59a32  pe2-4ff123684f30.exe.bak
f94c3dd2f39ea28d196858edaabb95c3a05ba9aba9f29ab42a1db45f00bbea7c  src/target/i686-pc-windows-msvc/release/pe2.exe
2dc77c680652489be5f6aedfeac8a7545ed3cf30b5a55fdfc0aa2ce92dd0f9d7  data/mods/pe2dd/models/bb455a4fa4b6bf73.glb
```

Se conserva la malla con variante C y piel. El recorrido y los controles corresponden al usuario.

### Qué cambió

1. **Modelo.** Sale de `a00473de…` con `sync/20261229-colores/colores.py --relieve 0.35 --piernas 1 --materiales`, así que trae también el mentón, el cuello y las normales de la cara del 28.
   - **Color de la ropa.** Ganancias por prenda medidas contra la piel en la imagen objetivo. La piel no cambia; en las botas solo cambia el café.
   - **Chaqueta.** La inclinación del mapa de relieve baja a 0,35, porque con 1 se veía inflada.
   - **Piernas.** Relieve rehecho desde las articulaciones (rótula, huecos de la rodilla, muslo y canilla), con variación de tono. Corrige también la costura de la tira de UV que comparten las dos piernas.
   - **Mapa de materiales.** PNG de 1024 × 512 (imagen 2), con R = piel y G = pelo, enlazado desde `materials[0].extras.pe2MaterialMap.index` = 2.
   - **Lo que no cambia.** Posiciones, UV, normales, pesos, esqueleto, nodos, samplers, accesores y el alfa de la textura de color.
   - El ejecutable aprobado ignora la imagen 2 y los `extras`.
2. **Piel y pelo** (`hw.rs`, `atlas.rs`, `model_mesh.rs`, `src/docs/MODELS.md`). Es lo que antes estaba en `sync/20261229-piel/programa.patch`, ya aplicado.
   - **Bordes suaves del 28.** `fs_edge` y `PE2_MODEL_EDGES=hard` para apagarlos.
   - **Fuera lo provisional.** Se quitan las zonas por coordenadas y el bit de retrato de `rostro.patch`.
   - **Mapa de materiales.** `model_mesh.rs` lo lee y `hw.rs` lo sube al atlas con la clave `ModelMaterial`; su entrada va como parámetro 22 de `uploads`.
   - **Piel.** En la franja de paso entre luz y sombra se suma un tono cálido (0,12, 0,035, 0,01 por canal, antes de `LCM`) y un brillo débil. El pelo lleva un brillo más marcado.
   - **Sin mapa,** la luz es idéntica a la de antes.
3. **Luces de cada lugar** (`models.rs`). Con `PE2_TRACE=models`, `game.log` anota `[models] <clave>: lights on screen <hash del fondo>, LLM …, LCM …, BK …`. Se escribe cada vez que un modelo se dibuja con una combinación nueva de fondo y luces, hasta 64 por modelo; después anota `lights change too often, no longer logged`. Reemplaza al pendiente de anotar `LLM` y `LCM` en `mesh drawn`.
4. **Lanzador.** `play.cmd`, al que llama `play.sh`, fija `PE2_TRACE=models` si no viene definida. Ya fijaba `PE2_MODEL_DEPTH=1`, `PE2_MODEL_LIGHT=pixel` y `PE2_MODEL_DUMP=1`, así que con `./play.sh` queda todo activo.

### Prueba en la Deck · exterior de Dryfield, primer teléfono

Tres PNG en deck/ a las 14:42:16, 20 y 25. En la primera toma se ve piel a través del lateral de la falda y dos cortes oscuros en el hombro. En las frontales hay huecos en la cintura y la mano del arma se ve anaranjada con sombras muy oscuras. Rodillas con relieve suave. Falta sombra de contacto. Revisar geometría y sombreado por separado. Pendiente aprobación del usuario.

Registros en deck/ (models.log, cierre-winevulkan.log, bloqueo-disco2.log). Primera sesión terminó con aserción de winevulkan. En la segunda el usuario pulsó F10 y se registró el cambio a disco 2 antes del bloqueo a 0 fps. Cierre solicitado, sin reinicio. Causa del bloqueo sin confirmar.

### Referencia para próximas pruebas

El usuario abre el programa con `./play.sh`, sin nada más. Pedirle una toma de frente y otra de tres cuartos en la tienda. Además, que recorra algunos lugares con luz distinta (interior, exterior y algún lugar oscuro), para medir las luces. En `game.log` debe aparecer:

- `[models] loaded bb455a4fa4b6bf73 …` con `material map 1024x512` al final del resumen;
- `texture … in atlas entry …, normal map entry …, material map entry N`, con N distinto de 0;
- `on screen …, depth buffer true, soft edges true, light pixel, normal map true, material map true`;
- una línea `lights on screen …` por lugar recorrido.

Lo esperado en pantalla:
- ropa con los colores nuevos y chaqueta menos inflada;
- piernas con relieve;
- sombras de la piel tibias en lugar de grises (interior de la rodilla y mejilla bajo el pelo);
- pelo con un brillo suave y puntas sin dientes.

Comparar con `sync/20261229-piel/comparaciones/` y `sync/20261229-colores/comparaciones/`.

**Si algo falla o el usuario lo rechaza:**
- Ejecutable: copiar `pe2-4ff123684f30.exe.bak` a un temporal junto a `pe2.exe` y renombrarlo sobre `pe2.exe`. Comprobar `4ff12368…`.
- Modelo: `git show a16e986:data/mods/pe2dd/models/bb455a4fa4b6bf73.glb` a un temporal y reemplazar igual. Hacerlo solo si el usuario lo pide.
- Para comparar sin una mejora, sin compilar de nuevo: `PE2_MODEL_EDGES=hard ./play.sh` (bordes duros) o `PE2_MODEL_LIGHT=vertex ./play.sh` (luz por vértice, sin piel).

Dejar en `sync/20261229-piel/deck/`:
- capturas;
- extracto de `game.log` con las líneas `[models]`, incluidas todas las `lights on screen`;
- salida de check, test y compilación;
- hashes.

### Archivos

| Archivo | Contenido |
|---|---|
| `sync/20261229-colores/colores.py` | Rehace el modelo. `blender -b --factory-startup --python sync/20261229-colores/colores.py -- <origen.glb> <destino.glb> [--relieve F] [--piernas F] [--materiales]`. Desde `a00473de…` con las tres opciones da `2dc77c68…` byte a byte (Blender 5.3.1) |
| `sync/20261229-colores/medir.py` | Mide el color de cada prenda en la imagen objetivo y en un render (necesita Pillow) |
| `sync/20261229-colores/comparaciones/` | `frente.png` (hoy, A, B, B con luz cálida simulada y objetivo), `lados.png` y `piernas.png` (B contra C) |
| `sync/20261229-piel/comparaciones/` | `piernas.png` y `cara.png`, sin y con piel |
| `sync/20261228-escena/escena.py` | Escena de comparación. Modos `motor_C` (piel) y `zonas_C` (zonas del mapa en rojo y verde) |

### Pendiente

- Con las líneas `lights on screen`, cargar las luces reales en la escena de Blender y diseñar la luz de cada lugar (parte 2 del plan). Después, la sombra en el suelo.
- La propuesta de captura y visor (`PE2_MODEL_CAPTURE`, `--mesh-replay`) sigue sin escribir.
