El objetivo es migrar todo el repositorio a 64 bits nativos, conservando los datos de 32 bits y la paridad funcional. La primera versión funcional será la de macOS en Apple Silicon. El trabajo empieza con las pruebas de referencia en la Steam Deck.

| Fase | Equipo y destino | Qué demuestra el cierre |
| - | - | - |
| 0 · Pruebas | Deck · dos versiones de Windows i686 bajo Proton | El comparador descubre fallos conocidos y hay referencias reproducibles antes de migrar. |
| 1 · macOS | Mac M2 · `aarch64-apple-darwin` | Programa y utilidades ARM64 sin Rosetta, con paridad completa y rendimiento medido. |
| 2 · Linux | Steam Deck · `x86_64-unknown-linux-gnu` | El programa y las utilidades funcionan directamente en SteamOS, sin Proton. |
| 3 · Windows | Compilación en la Deck · `x86_64-pc-windows-msvc` | El ejecutable x64 supera las pruebas nativas en Windows. Falta disponer de ese equipo. |

**Punto de reanudación.** Plan aprobado y guardado el 31 de diciembre de 2026. El mismo día se revisaron sus referencias contra `e7f825d67` y se añadieron las restricciones de plataforma y las reglas de la reescritura. Se completaron 0.1 a 0.8 en la Deck sin discos. 1.1 completa. Herramientas verificadas en el M2 y compilación i686 verificada en la Deck. 1.2 completa con el piloto nativo en ambos perfiles. [1.3 completa](src/docs/engine/ABI.md). 1.4 verificada en el piloto ARM64. [1.5 completa](src/docs/engine/ABI.md) en el Mac del trabajo (M5) y verificada en i686 en la Deck. [1.6 completa](src/docs/engine/ABI.md) en el piloto ARM64. [1.7 completa](src/docs/engine/ABI.md) en el piloto ARM64. [1.8 completa](src/docs/engine/ABI.md) en ARM64 e i686. 1.9 en curso en Mac. Compilan los 617 pares, las tablas por imagen se validan y publican, y las funciones y datos del port tienen direcciones reservadas en 64 bits. Quedan 20 tareas. [Referencias y resultados de la Deck](SYNC.md).

## Decisiones de arquitectura

- **Memoria.** C y Rust se ejecutarán en 64 bits. Los campos de dirección originales ocuparán cuatro bytes en memoria y en los archivos. Los punteros nativos, tamaños del proceso y recursos del sistema permanecerán fuera de esas estructuras.

- **Adaptación híbrida.** Generar durante la compilación las conversiones de C que se puedan verificar. Resolver los casos ambiguos bajo `#ifdef PC_PORT`, conservar el destino PSX y evitar cambios manuales en archivos generados. La conversión la hace un reescritor de fuentes con una regla única, descrito en «Reglas de la reescritura» (fase 1). Se descartó, el 31 de diciembre de 2026, compilar el C como módulo aparte de 32 bits; se reconsidera solo si el piloto de la fase 1 demuestra que la reescritura no es viable.

- **Funciones.** Compartir una tabla de funciones nativas. La imagen activa y la dirección original determinan el destino de cada llamada indirecta. Mantener la ejecución ordinaria nativa y el intérprete para diagnóstico.

- **Interrupciones.** Una cola cooperativa entregará los eventos en puntos seguros del hilo del programa. Conservar el orden, las secciones críticas, la pausa y los tiempos observables.

- **Doble referencia.** Conservar la versión instalada y una compilación limpia del código de partida para Windows de 32 bits. El comportamiento original orienta la resolución de discrepancias. Documentar aparte las mejoras opcionales de la versión actual.

## Restricciones de plataforma verificadas

- **Los primeros 4 GiB no existen en macOS ARM64.** Los ejecutables llevan un `__PAGEZERO` de 4 GiB (`otool -l /bin/ls`) y el núcleo lo exige en arm64; comprobarlo en 1.2. La RAM no puede estar en `0x80000000` y la memoria original vive en una ventana `base + dirección`. Linux y Windows x64 sí permitirían mapearla en su sitio, pero usan el mismo contrato para que el código sea uno solo y los truncamientos aparezcan en todos los destinos.

- **Ventana alineada.** Reservar 4 GiB alineados a 4 GiB y mapear la misma RAM en los desplazamientos de KUSEG, KSEG0 y KSEG1 (`memfd` en Linux, `mach_vm_remap` o `shm_open` en macOS, `MapViewOfFile3` en Windows). Los 32 bits bajos de una dirección nativa de la ventana son la dirección original. Los accesos bajo 64 KiB caen en el espejo sin manejador de fallos, así que `lowmem.rs` deja de hacer falta, y la diferencia entre la dirección original 0 y el puntero nativo nulo queda explícita.

- **Páginas de 16 KiB.** Apple Silicon usa páginas de 16 KiB (`hw.pagesize`). El scratchpad de 1 KiB ocupa una página entera. Revisar los supuestos de páginas de 4 KiB y de la granularidad de 64 KiB de Windows.

- **Sin escritura de código.** macOS no admite memoria escribible y ejecutable sin `MAP_JIT`. La tabla de funciones elimina los `jmp` escritos en RAM (`src/port/src/boot.c`, líneas 34–46), los bloques ejecutables de `boot.c` (líneas 212 y 291) y la vista ejecutable de la RAM (`src/port/src/memory.c`, líneas 17–21). La RAM queda de lectura y escritura y sin bytes de thunk, de modo que el hash de cada imagen ya no necesita enmascararlos.

- **Direcciones del host que el programa guarda.** `pc_cap_translate` devuelve una copia en el heap de Rust que se guarda en el global `gCapFile` (`src/decomp/src/gameplay/captions.c`, línea 1355, y `src/decomp/src/shared/room/cap_captions_resource.inc.c`, línea 41), y la reubicación del archivo escribe direcciones del host dentro de él (`mods/translate.rs`, líneas 577–600). `pc_text_translate`, `pc_text_for_face` y `pc_options_*` devuelven punteros de Rust que el C usa en variables locales (`textdraw.c`, línea 744, y `main/pc/menu.c`, línea 238). Todo lo que el programa pueda guardar en su memoria debe estar dentro de la ventana: un asignador de Rust en la ventana y, allí también, las pilas del hilo del programa y del manejador de interrupciones. Inventariar cada `extern "C"` que recibe o devuelve punteros.

- **SSE en x86-64.** `-mno-sse -mno-mmx` evita movimientos alineados sobre globales que solo tienen la alineación de la PSX (`src/tools/build_game.py`, líneas 72–75). En x86-64 SSE2 forma parte del ABI y el C usa `float` en unas 146 líneas fuera de `main/pc`. Declarar los globales reubicados con su alineación PSX o desactivar la vectorización, y probarlo con un global desalineado. ARM64 admite accesos desalineados en memoria normal.

- **Avisos silenciados.** `build_game.py` compila el programa con `-w` y rebaja a aviso `int-conversion`, `implicit-function-declaration`, `incompatible-function-pointer-types` e `implicit-int` (líneas 76–86), inocuos en cdecl i686. En 64 bits truncan punteros, por ejemplo en un retorno implícito `int`, o rompen el ABI: en Apple ARM64 los argumentos variádicos van en la pila.

- **Aritmética distinta entre arquitecturas.** En i686 con `-mno-sse` los `float` se calculan con x87. ARM64 fusiona multiplicación y suma por defecto: fijar `-ffp-contract=off`, exigir estado lógico idéntico y comparar el dibujo con tolerancia. La división entera por cero detiene el proceso en x86 y devuelve 0 en ARM64: localizarla con `-fsanitize=integer-divide-by-zero`.

- **Tabla de ordenación.** `setaddr`, `getaddr`, `addPrim` y `nextPrim` empaquetan 24 bits de dirección con `(u_long)` y `| 0x80000000` (`src/port/include/psyq/libgpu.h`, líneas 23–31, y `src/decomp/include/psyq/libgpu.h`, líneas 237–251). Deben producir y consumir direcciones originales.

- **Ancho de `long`.** `s32` y `u32` son `int` (`src/decomp/include/decomp/types.h`, líneas 15–22), pero los encabezados Psy-Q usan `long` y `u_long` como enteros de 32 bits (`src/port/include/psyq/sys/types.h`, línea 10, y `limits.h`, línea 1), en unas 1.500 líneas de encabezados. En macOS y Linux, que son LP64, pasarían a 8 bytes. Windows x64 es LLP64 y los conserva en 4.

- **Dependencias de Rust.** `windows-sys` está en `[dependencies]` de `pe2-host` sin condición de destino (`Cargo.toml`, línea 35) y diez archivos lo usan sin `cfg`: `launcher.rs`, `logfile.rs`, `main.rs`, `video.rs`, `xinput.rs` y, en `runtime/`, `irq.rs`, `lowmem.rs`, `profile.rs`, `replay.rs` y `watch.rs`. `iced-x86` solo sirve a `lowmem.rs`; `openh264` compila C para el destino. `call_psx` convierte una dirección en función con `transmute` (`runtime/mod.rs`, líneas 29–37). A favor: las `pcrt_*` de Rust ya reciben direcciones como `u32` (`runtime/stubs.rs`), no hay ensamblador en línea, `setjmp` ni hilos de libapi, y el único ensamblador nativo es `src/port/src/dispatch.s`.

# Criterios de aceptación comunes

La paridad comprende el programa completo, el lanzador, el importador, las herramientas de mods y diagnóstico, los scripts de compilación y las pruebas. Cada plataforma debe superar las mismas comprobaciones funcionales. El arranque, el menú y los recorridos cortos son hitos intermedios.

- **Recorrido completo.** Poder comenzar y terminar una partida, cambiar de zona y de disco, ver las secuencias y mantener la estabilidad durante sesiones prolongadas.

- **Partidas.** Cargar partidas existentes, guardar el progreso y recuperarlo después de cerrar y volver a abrir el programa. Usar copias para las comprobaciones.

- **Interfaz y controles.** Conservar el lanzador, los menús, la configuración persistente, el teclado, el mando y las opciones disponibles en la versión de referencia.

- **Imagen y sonido.** Mantener la reproducción de vídeo y audio, los filtros, la interpolación, la iluminación y las demás mejoras actuales, con sus opciones de activación y desactivación.

- **Mods.** Verificar los modelos HD y sus animaciones, los fondos, las máscaras, las texturas, las películas y los demás reemplazos admitidos. Comprobar también el comportamiento con los mods desactivados.

- **Rendimiento en M2 y Steam Deck.** Alcanzar 60 FPS estables a escala interna 8× (2560 × 1920) con todas las mejoras HD activas. Conservar los tramos intencionales de 30 FPS. Reducir la escala o desactivar efectos sirve solo para diagnosticar.

## Límites y protección de la instalación

Trabajar en salidas por destino, con `PE2_HOME`, `PE2_MEMCARD1` y directorios temporales propios de cada prueba. Verificar adónde apuntan las rutas efectivas de escritura antes de ejecutar una prueba. No tocar los modelos instalados, los originales de partidas ni `pe2.exe`. Las comprobaciones del agente y las pruebas sintéticas se harán sin leer ni copiar `disk/`. El usuario ejecutará los recorridos con sus recursos locales y realizará la aprobación visual.

Versionar código, scripts, manifiestos y casos sintéticos. Excluir SDK, paquetes, binarios, cachés, grabaciones, capturas, partidas, datos extraídos e informes que los contengan. La revisión inspeccionada es `e7f825d67`. Los nuevos destinos de 64 bits todavía requieren adaptación.

# Fase 0 · Pruebas automatizadas y comparación entre versiones

**Objetivo.** Construir una infraestructura de pruebas antes de cambiar la arquitectura. La comparación inicial se hace entre dos referencias de 32 bits. La comparación ARM64 empieza cuando exista el piloto de la fase 1.

## Orden de trabajo en la Deck

- **0.1 · Completada · Aislar las referencias.** Registrar versión, SHA-256, perfil, ajustes y mods del ejecutable instalado A. Compilar B con `./build.sh --no-install` y registrar también revisión, cambios locales y herramientas. Comprobar que A conserva su hash. El comando sin opciones instala por defecto.

- **0.2 · Completada · Medir el estado inicial.** Con el entorno de la Deck y el ejecutor de pruebas activos, correr `./build.sh --check` y `./build.sh --test`. Este último solo cubre `pe2-host`. Como el entorno de `build.sh` termina con el script, cargar `toolchain/env.sh` desde la raíz, incluir `src/tools` en `PATH` y definir `CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUNNER=pe2-test-proton` si no hay ejecutor personalizado. Desde `src/`, añadir `cargo test --release -p pe2-lang-import` y `python3 tools/probe_units.py`. Conservar por separado fallos previos, advertencias y casos sin ejecutar.

**Medición del 31 de diciembre.** A intacto (`66489786eb7f`), B aislado (`cd7c1c00aec7`, base `5732c23`). Formato y Clippy correctos. Pasaron 114 pruebas del programa y 4 del importador. El diagnóstico original solo aprobó 187 de 604 unidades pese a devolver 0. Con los includes y la opción de secciones del compilador aprobó las 604. En 0.5 se corrigió la herramienta y se conservó la medición inicial.

- **0.3 · Completada · Definir un resultado comparable.** Registrar por caso la revisión, arquitectura, configuración, semilla, entradas, eventos, estados y resultado final. Usar direcciones originales, valores de campos y orden lógico. Excluir punteros del proceso, bytes de relleno y marcas de tiempo absolutas. Guardar las mediciones temporales en una serie aparte.

- **0.4 · Completada · Probar el comparador.** Repetir un caso idéntico y exigir coincidencia. Alterar a propósito un campo en una actualización conocida, cambiar el orden de dos eventos, truncar un registro y omitir el final. Exigir el primer punto de divergencia y el motivo, incluso si el proceso devuelve cero.

El [formato y los comandos](src/docs/engine/CASES.md) incluyen la revisión directa de una reproducción. Siete pruebas sintéticas pasaron en Python 3.9.6 y 3.14.6.

- **0.5 · Completada en la Deck · Ampliar pruebas de código.** Con el formato de 0.3, preparar los casos sintéticos de abajo. Añadir pruebas de límites, conversiones, cancelación y formatos de archivo junto al código que ejercitan. Verificar que una entrada inválida deja intactos los resultados válidos y produce un diagnóstico. Conectar al build `src/port/tests/gte_test.c`, en la biblioteca de pruebas.

**Resultado de 0.5.** Pasaron 120 pruebas bajo Proton y seis casos de cola y audio en Linux i686. Coincidieron los doce [registros sintéticos](src/docs/engine/CASES.md) en dos ejecuciones. Se corrigió una entrega durante la pausa. KUSEG usó la vista canónica al no estar disponible el espejo físico. Repetir la comprobación directa cuando sea posible y reutilizar las entradas en el piloto de 64 bits.

- **0.6 · Completada sin discos · Comparar A y B.** Ejecutar en ambas las pruebas externas que admitan. Las pruebas internas nuevas corresponden a B instrumentada por separado. Nunca atribuirlas a A. Si divergen, repetir con las mismas entradas y acordar el resultado esperado antes de aprobar el caso. Conservar ambas salidas sin regenerar automáticamente la referencia.

**Resultado de 0.6.** Coincidieron los [16 casos externos](sync/20261231-64bits/externas.json) y los 11 archivos de salida. La copia instrumentada pasó las 120 pruebas sin avisos de índices o desplazamientos. Se verificaron ambos avisos con un control separado. La validación de cámara, máscaras y sesiones con datos reales sigue pendiente.

- **0.7 · Completada · Preparar recorridos breves.** [Grabar y reproducir](src/docs/engine/CASES.md) controles con perfiles aislados, una copia de la tarjeta inicial y comprobación de inicio, final, temporización y diferencias de posición. Se verificó el flujo con entradas sintéticas. La primera sesión real queda pendiente para cuando haya una versión funcional de 64 bits.

- **0.8 · Completada · Automatizar y documentar.** En la Deck, [validación rápida y ampliada](src/docs/engine/CASES.md) con `./build.sh --quick` y `./build.sh --extended`. Los dos modos rechazan la instalación y detallan las omisiones de recursos.

**Resultado de 0.8.** Pasaron las 604 unidades de C, 12 pruebas de Python y 4 del importador. En las dos pasadas ampliadas con Vulkan y los cinco recursos locales pasaron 120 pruebas del programa por pasada. Coincidieron los doce casos internos repetidos y los 16 externos de A y B. La fase 0 queda cerrada con el alcance sin discos acordado.

## Pruebas rápidas sin discos

En la fase 0, comprobar que C y Rust interpretan igual los datos sintéticos. Cubrir los 2 MiB de RAM y sus espejos, el área temporal de 1 KiB, los límites y los accesos fuera de rango. Distinguir una dirección baja original que accede a la RAM de un puntero opcional nulo. `runtime/lowmem.rs` (líneas 1–51) resuelve hoy accesos a los primeros 64 KiB mediante excepciones de Windows e instrucciones x86. En 64 bits, probar la resolución explícita de esas direcciones y repetir los casos con memoria del proceso por encima de 4 GiB para detectar truncamientos.

- **Lectura de un modelo.** `TmdSource` mide 36 bytes y contiene cinco punteros de cuatro bytes (`src/decomp/include/main/tmd_types.h`, líneas 48–59). Rust lee la dirección de los vértices en el desplazamiento `0x14` y la del esqueleto en `0x1C` (`src/crates/pe2-host/src/mods/models.rs`, líneas 35–42). Comprobar que C y Rust leen los mismos valores aunque la memoria del proceso esté en otra dirección.

- **Cambio de módulo.** Cargar dos módulos sintéticos que usen la misma dirección para funciones con resultados distintos. Comprobar carga, descarga, sustitución, recarga y una carga incompleta. Detectar cualquier llamada al destino anterior tras invalidarlo y cualquier uso inesperado del intérprete.

- **Funciones guardadas en datos.** Reproducir la cola de `src/decomp/src/main/cdstream.c` (líneas 530–542, 1345–1349 y 1380–1414) con entradas sintéticas de 20 bytes. Verificar las tres firmas de `pollFn`, `doneFn` y `cancelFn`, el orden de llamadas, el resultado del sondeo, la cancelación y los campos opcionales nulos.

- **Reinicio con audio activo.** Simular el estado inactivo, una cancelación inmediata y otra que precise varios intervalos de refresco. Inyectar eventos de VBlank y fin de lectura en un orden conocido. Comprobar que el audio llega a `CD_AUDIO_STOP_STEP_DONE` antes de `ResetCallback`. Si se suprime un evento imprescindible, el banco de pruebas debe detectar la falta de avance e indicar el último evento, sin forzar la salida del bucle en el programa.

- **Orden y exclusión de interrupciones.** Probar eventos con igual vencimiento, secciones críticas, pausa y reanudación, sondeos repetidos y un módulo completado durante una lectura. Verificar el orden de entrega, que cada evento se atiende una sola vez, la conservación de los registros GTE y que ningún manejador se ejecuta durante una sección protegida. Medir el retraso de entrega por separado del resultado lógico.

- **Archivos y partidas.** Crear una tarjeta sintética, guardar, cerrar, volver a abrir y comparar los datos. Comprobar con archivos temporales que una entrada truncada se rechaza sin dañar una partida válida.

- **Casos generados.** Ejecutar en la referencia de 32 bits y en el Mac las mismas entradas con una semilla fija. Variar valores extremos y secuencias de carga y descarga. Convertir cada fallo reproducible en una prueba de regresión y reutilizar los casos en Linux y Windows x86-64.

## Comparación automática y límites

**Sesiones.** Con la primera versión funcional de 64 bits, el usuario podrá grabar tramos breves desde copias de partidas y repetirlos en las dos versiones. Priorizar arranque, carga, movimiento, cámaras, pausa, reinicio, guardado, lectura y cambio de disco. Añadir una prueba de regresión por cada fallo reproducible. Comparar por separado la lógica, la presentación a 8× y el audio, con y sin mods y con el mismo perfil de energía cuando se use la Deck. Para localizar una discrepancia, añadir a la compilación instrumentada el módulo activo, los cambios de disco y el estado necesario.

**Pruebas internas.** Reutilizar `PE2_SELFTEST` y `PE2_LIBTEST` en sesiones locales que dispongan de los datos necesarios. `main.rs` (líneas 862–896) ejecuta ambos después de cargar el programa. Para funciones compatibles, contrastar el resultado nativo con MIPS mediante `PE2_SHADOW` en una compilación independiente con `--route-calls`. Esta comparación excluye la GPU y los búferes externos y modifica la entrega de interrupciones.

**Comprobaciones independientes.** Ejecutar `--pe-effects-check` y `--screen-effects-check` en el entorno gráfico que corresponda. Conservar las pruebas de C con `python3 tools/build_game.py --sanitize` en una salida aislada y revisar los avisos `[ubsan]` de desplazamientos e índices aunque el proceso continúe. Esa opción solo activa `shift-exponent,array-bounds` (`build_game.py`, línea 90) y no detecta fallos de memoria. En 64 bits, añadir AddressSanitizer en macOS y Linux y validar que detecta un fallo sintético de memoria antes de confiar en el diagnóstico.

## Evidencia de cobertura

El código contiene 120 declaraciones `#[test]` en `pe2-host` y 4 en `pe2-lang-import`. El informe histórico de 112 pruebas del programa principal no incluye `only_restored_street_has_weather` ni `entry_fill_preserves_shadow_and_original_sun`. Además, `scene_on_vulkan` retorna sin comprobar nada si falta `PE2_TEST_VULKAN` (`present_test.rs`, líneas 4–8), y `local_surface_pose` hace lo mismo si falta `PE2_TEST_SURFACE_GLB`, pero termina en pánico si la variable apunta a un archivo inexistente (`mods/model_surface.rs`, líneas 137–140).

Distinguir pruebas aprobadas, fallidas y no ejecutadas, con su motivo. Registrar qué módulos, funciones y escenarios se ejercitaron. Un caso obligatorio omitido o una reproducción incompleta deja la validación pendiente.

**Bloqueos y retrasos.** `camera_trace.rs` (líneas 73–93) registra el estado de las interrupciones y marca una pausa de presentación a partir de 1,5 s, salvo antes del primer fotograma o en pausa. Para pruebas sin ventana o de arranque, se propone un supervisor externo que compruebe el avance de cada caso y conserve el último evento emitido, el último que se atendió y el punto de espera. En pruebas con reloj simulado, exigir el orden y el estado esperados. En tiempo real, informar por separado de retrasos recuperados, pausas voluntarias y pruebas que superaron el plazo sin completarse. El límite de presentación actual no basta para diagnosticar un bloqueo.

**Cierre de la fase 0.** El inicio de 1.1 requiere referencias y pruebas automáticas repetibles sin discos. Los recorridos reales se incorporan durante la fase 1. El recorrido completo se conserva para la aceptación de 1.17. Cada requisito tiene una prueba repetible o una revisión manual identificada. Los casos deterministas coinciden al repetirlos, las diferencias provocadas se detectan y no quedan discrepancias lógicas sin explicar en los casos exigidos. La falta de un recurso se registra como pendiente y nunca como éxito.

**Evidencia previa.** El último arranque del registro local corresponde a `fff4c4e53` y las fuentes inspeccionadas a `e7f825d67`. La comparación real empieza comprobando los hashes en la Deck. Esos identificadores por sí solos no establecen qué versión está instalada allí ni si cambió su comportamiento.

# Fase 1 · Ejecución nativa en macOS ARM64

**Entrada.** Cerrar la fase 0. Compilar en el Mac y comparar cada nuevo componente con los resultados de la Deck. En el Mac inspeccionado hay Xcode, SDK, Apple Clang y Python 3.12. El `python3` predeterminado es 3.9.6 y el proyecto requiere al menos 3.10. Rust y Cargo no aparecen en el `PATH` de la sesión. El Mac del trabajo, revisado el mismo día, es un Apple M5 con SDK 26.5 y Apple Clang 21.0.0. Desde 1.5 tiene `toolchain/mac` y Python 3.12.16 instalado para el usuario con `uv`, y repite los resultados del piloto de 1.4. Registrar de qué equipo sale cada dato; el M2 sigue siendo la referencia de rendimiento.

## Reglas de la reescritura

**Herramienta.** Un reescritor en C++ sobre LibTooling de Clang (`src/tools/addr32/`, fuentes versionadas y binario en `build/`), compilado con el LLVM 22.1.8 de `toolchain/` en la Deck y en el Mac. Necesita el árbol semántico completo, con las conversiones implícitas, los tipos después de expandir macros y la ubicación de cada macro, que la interfaz de Python de libclang no expone. `build_game.py` lo ejecuta por unidad y por imagen y escribe las fuentes y encabezados convertidos en `build/addr32/<destino>/`. No toca `src/decomp/` y el destino PSX no cambia. Dos ejecuciones sobre las mismas entradas producen la misma salida.

**Regla única.** Toda dirección guardada en la memoria del programa ocupa 4 bytes; en registros es nativa. Con esa regla, las uniones, los `memcpy` de structs y las conversiones entre `T**` y `u32*` son coherentes sin casos especiales, y las structs conservan su disposición PSX.

**Conversiones automáticas.**

1. **Tipos.** Los campos, globales, elementos de arreglos, variables locales cuya dirección se toma y destinos de punteros, en cada nivel, pasan a `uint32_t`.
2. **Lecturas y escrituras.** Leer uno de esos valores como puntero pasa por `pc_ptr`; guardarlo pasa por `pc_addr`, que en la compilación de diagnóstico rechaza con archivo y línea una dirección fuera de la ventana.
3. **Pruebas de nulo.** `!p`, `p == NULL` e `if (p)` comparan los 32 bits bajos. Con la ventana alineada a 4 GiB, el 0 original y el nulo nativo dan el mismo resultado, y leer la dirección 0 lee el espejo de RAM, como en la consola.
4. **Conversiones con enteros.** De puntero a entero dan la dirección original; de entero a puntero la reciben.
5. **Tamaños.** `sizeof` de un tipo o expresión puntero da 4. En LP64, `long` y `unsigned long` pasan a enteros de 32 bits y se quitan los sufijos `L` y `UL`, que harían en 64 bits cálculos que en la consola desbordan en 32.
6. **Funciones.** Un puntero a función guardado es su dirección PSX. `&f` da la dirección de `f` en la imagen que se compila, tomada de `src/snapshot/symbols/`. Cada llamada indirecta pasa por `pc_call_<firma>`, que resuelve la tabla compartida.
7. **Globales y estáticos.** Los definidos en C se acceden por su dirección PSX en esa imagen. Los símbolos absolutos `psx_<ADDR>` no sirven con una base variable ni en Mach-O, que exige ejecutables reubicables. En 64 bits, `pclink.py` deja de reescribir objetos y conserva los nombres por imagen, las tablas y las huellas, sin depender del formato de objeto. La referencia i686 sigue con el `pclink.py` COFF actual.
8. **Literales.** Las cadenas literales y las constantes del port que el programa usa como direcciones quedan hoy en el ejecutable (`pclink.py`, línea 374, omite los símbolos `??_C`). Se copian al arrancar a una zona de la ventana, para que el programa pueda guardar su dirección.

**Casos que detienen la generación.** El reescritor se detiene con archivo y línea, y el caso se resuelve a mano bajo `PC_PORT`, cuando encuentra:

- una macro cuyas expansiones piden conversiones distintas;
- llamadas por punteros a función sin prototipo o de firma incompatible, y funciones variádicas llamadas así;
- declaraciones implícitas de función, cuyo retorno `int` truncaría un puntero;
- una dirección nativa conocida, como el resultado de una función de Rust o una dirección de pila fuera de la ventana, guardada en la memoria del programa.

**Fuera del reescritor.** `src/port/`, unas 5.000 líneas propias, se adapta a mano con `pc_ptr` y `pc_addr`. Las funciones de Rust que devuelven direcciones al programa (`pc_cap_translate`, `pc_text_translate`, `pc_text_for_face`, `pc_options_*`) las asignan dentro de la ventana. Las pilas del hilo del programa y del manejador de interrupciones se crean dentro de la ventana, con `pthread_attr_setstack` en macOS y Linux; Windows x64 se resuelve en la fase 3.

**Coste.** `pc_ptr` es una lectura de la base y un `or`. Compilar por unidad y por imagen aumenta el número de compilaciones respecto del esquema actual, que compila una vez y reescribe el objeto por imagen: medirlo en 1.9.

## Preparación y piloto sin ventana

- **1.1 · Separar los destinos.** Adaptar `build.sh`, `src/.cargo/config.toml`, `src/tools/build.py` y `build_game.py` para seleccionar equipo, destino, perfil, biblioteca y salida. Registrar versiones y hashes, usar Python 3.12 disponible y preparar Rust local para ARM64 sin instalaciones globales ni actualizaciones implícitas. Instalar también en `toolchain/` el LLVM 22.1.8 de la Deck, con sus encabezados y bibliotecas: el Clang de Apple es otra versión y el C debe generarse igual en todos los destinos. Comprobar que la referencia i686 sigue compilando en la Deck y que las salidas no se mezclan.

- **1.2 · Enlazar una prueba mínima.** `src/crates/pe2-host/build.rs` exige `pe2game.lib` (líneas 12–14), lo enlaza con `+whole-archive` y pasa `/LARGEADDRESSAWARE /FIXED /DYNAMICBASE:NO /BASE:0x00400000 /SAFESEH:NO /MAP` (línea 28). Comprobar aquí que un proceso arm64 no puede reservar memoria bajo 4 GiB y que la ventana alineada se obtiene en las ejecuciones repetidas. Separar el enlace del piloto C y Rust del programa completo. Confirmar con `file` y `otool -L` que es Mach-O ARM64 y que puede ejecutarse sin Rosetta, biblioteca i686, pantalla ni discos. Reutilizar los componentes probados al integrar el programa.

- **1.3 · Inventariar los supuestos de 32 bits.** A partir de `src/snapshot/units.json`, revisar las 604 unidades y sus 566 fuentes C distintas, los encabezados, `src/port/` y los accesos inseguros de Rust. Clasificar punteros a datos y funciones, números de tamaño variable, alineación, operaciones con signo, datos empaquetados, ensamblador y llamadas C/Rust. Cada hallazgo queda vinculado a una regla, una revisión manual o una prueba. Método: compilar todas las unidades para el destino de 64 bits sin `-w`, con `-Wint-conversion -Wpointer-to-int-cast -Wint-to-pointer-cast -Wshorten-64-to-32 -Wimplicit-function-declaration -Wincompatible-function-pointer-types`, y contar los avisos por unidad. Volcar con `-Xclang -fdump-record-layouts` la disposición de cada struct en i686 y en 64 bits y compararlas, incluido el orden de los campos de bits: hoy rige la disposición de MSVC y en macOS y Linux regirá la de GCC.

- **1.4 · Resolver direcciones de datos.** Sustituir la conversión directa de `pc_psx_ptr` de `src/port/include/pc/memory.h` y las conversiones equivalentes en Rust por un contrato común de acceso: la ventana alineada y las funciones `pc_ptr` y `pc_addr`, compartidas por C y Rust. Probar traducción en ambos sentidos cuando corresponda, longitud, alineación, alias y vida útil. Verificar que dos ubicaciones nativas distintas producen los mismos datos originales y que una dirección del proceso nunca se trunca a 32 bits.

- **1.5 · Probar la conversión híbrida.** Construir el reescritor y aplicar sus reglas durante la generación y compilación de unidades. Usar `TmdSource` en `src/decomp/src/main/tmd.c` y `mods/models.rs` para comparar tamaño, desplazamientos, pose inicial y lecturas posteriores. Exigir que la disposición de cada struct coincida con la de i686 según `-fdump-record-layouts`, que cada unidad compile y que la salida no cambie al repetir. Exigir que un caso deliberadamente ambiguo detenga la generación con archivo y línea. Probar la corrección manual con `PC_PORT` sin alterar la rama PSX.

**Resultado de 1.5.** El reescritor aplica las reglas 1 a 7 y genera `main/tmd` sin detenciones. Compila para ARM64 con las conversiones de punteros como errores y conserva la disposición i686 de cada record, salvo `GsOT_TAG`, que en ARM64 recupera los 4 bytes de la consola. En el piloto, C crea un modelo desde `TmdSource` y Rust lee las mismas palabras en dos ventanas. Una macro ambigua detiene la generación con archivo y línea, y su corrección bajo `PC_PORT` deja la rama PSX idéntica, también en `main/scratch.h`. La regla 8 se aplaza a 1.10: guardar la dirección de una cadena detiene la generación. En las 604 unidades se generan 156 de 617 pares; el resto se detiene sobre todo por unas pocas macros, que se corrigen en 1.9.

- **1.6 · Resolver llamadas nativas.** Reutilizar la información por imagen de `src/tools/pclink.py`. Sustituir los saltos de `src/port/src/dispatch.s`, las escrituras de código de `boot.c` y la conversión de direcciones a funciones en `runtime/mod.rs` por la tabla compartida, consultada desde las funciones `pc_call_<firma>` que genera el reescritor. Validar firmas, parámetros y retornos con los tres tipos de llamada de la cola de CD. Conservar llamadas directas donde el destino sea inequívoco.

- **1.7 · Entregar interrupciones.** Adaptar `runtime/irq.rs`, `vsync.rs` y `cdrom.rs`. Ordenar por vencimiento y secuencia de inserción. Revisar las esperas explícitas, los bucles activos y las operaciones largas. Atender los eventos sin reentradas ni suspensión del hilo por el sistema operativo. Repetir el reinicio con audio, medir latencia y verificar que pausa, secciones críticas y registros GTE se respetan. Los puntos seguros se insertan de forma automática y completa: en cada salto hacia atrás y en cada entrada de función del C del programa, como llamada opaca que obliga a releer la memoria. Las esperas conocidas no bastan, porque el código descompilado tiene bucles con `goto` y esperas sin cuerpo. Hoy el manejador corre en el hilo IRQ con el programa suspendido (`irq.rs`, líneas 380–422, con `SuspendThread` y `CONTEXT_CONTROL_X86`) y pasará a correr en el hilo del programa. Si la entrega cooperativa no alcanza la paridad, la suspensión existe en macOS (`thread_suspend`) y se puede reproducir en Linux con señales.

- **1.8 · Validar el piloto.** Integrar 1.4 a 1.7 en un mismo caso. Simular una lectura que completa un módulo, actualizar la tabla antes de devolver el control y ejecutar la función esperada. Exigir el mismo orden de eventos, los mismos resultados y la misma memoria lógica que en las pruebas de 32 bits. Repetir con entradas erróneas para verificar el diagnóstico.

**Resultado de 1.8.** Coincidieron los 71 estados de `irq` en i686 y ARM64. Cada prueba comprobó los 32 bytes del módulo tras cada sector, con los cinco bytes del salto normalizados en i686. El piloto ARM64 comprobó por separado el rechazo del búfer fuera de rango, la firma incorrecta y la pérdida del destino al alterar la cabecera o la cola.

### Dos casos que condicionan el diseño

**Cambio de módulo.** `src/snapshot/images.tsv` registra 410 imágenes en 13 direcciones de carga; 168 cargan en `0x8017D5C0`. Según `src/snapshot/symbols/*.tsv`, 32 de ellas tienen una función en `0x8017D5D0`. La dirección guardada se mantiene aunque cambie la imagen. Mantener las huellas de `src/snapshot/` y sus verificaciones en `pclink.py`. `src/port/src/images.c` identifica cada imagen por un FNV enmascarado (líneas 43–88) y detecta una recarga con `thunks_intact` (líneas 119–122), que comprueba el `0xE9` escrito en cada sitio de thunk. Sin thunks en RAM, la recarga de la misma imagen no exige reinstalar nada y la de otra se detecta solo por su huella.

| Estado de la prueba | Dirección | Comportamiento esperado |
| - | - | - |
| A cargado | `0x8017D5D0` | Ejecutar la función de A. |
| A descargado y B incompleto | `0x8017D5D0` | Invalidar A y detectar un intento de llamada prematura. |
| B completo al terminar la lectura | `0x8017D5D0` | Ejecutar la función de B desde la primera llamada. |

**Reinicio.** `gamemain.c` (líneas 177–178) llama a `cdAudioCancelAndWait` antes de `ResetCallback`. El bucle de `src/decomp/src/main/boot.c` (líneas 383–389) solo consulta `stopStep`. El apagado puede necesitar varios avisos de refresco: lo hace avanzar `cdAudioPollDriver`, llamado desde `_displayVSyncCallback` (`gamemain.c`, líneas 265–295). Añadir un punto de entrega dentro de la espera y probar también el caso en que el audio ya se detuvo.

## Integración del programa y las herramientas

- **1.9 · Generalizar el enlace.** Tras validar el piloto, adaptar `gen_units.py`, `gen_port_headers.py`, `build_game.py`, `probe_units.py` y `pclink.py`. Separar símbolos, firmas y huellas de imagen del formato COFF i386: `pclink.py` solo acepta `machine == 0x14C` (línea 251), nombra con el guion bajo de i386 (`_psx_`, `_pcjmp_`, `_pcfn_`, líneas 354–365) y resuelve los stubs con `/alternatename` (línea 797). Mach-O lleva guion bajo; ELF y COFF x64 no. Compilar por grupos, empezando por el código residente y sus dependencias, luego los módulos cargables, y medir el tiempo de compilar por unidad y por imagen. Verificar cada grupo con la fase 0, incluidas funciones estáticas alcanzadas por tabla. Comprobar el inventario completo y emitir un informe de símbolos sin resolver. Para cada conversión, contrastar el tamaño y la posición de los campos con el original. Mantener las aserciones de tamaño y verificar que el código ajeno a `PC_PORT` conserva sus símbolos y unidades.

- **1.10 · Integrar el núcleo.** Adaptar arranque, memoria y bibliotecas de `src/port/src/`, GTE, PGXP, dispositivos, CD, tarjetas y parches de traducción. Comprobar al volver de cada lectura la vigencia de datos y funciones, incluidos los ocho bytes de resultado de `runtime/cdrom.rs` (líneas 188–204). Verificar que una ejecución ordinaria no depende de funciones vacías ni de entrar en el intérprete.

- **1.11 · Portar diagnóstico.** Adaptar `runtime/mips.rs`, `selftest.rs`, `profile.rs`, `watch.rs`, `lowmem.rs`, `crash.c` y `ubsan.c`. Verificar los modos de comparación, traza, vigilancia y recuperación de errores con casos conocidos. Incluir AddressSanitizer en la compilación de diagnóstico de macOS. En `symbolize.py`, `profile_report.py` y `bisect_native.py`, probar una dirección nativa superior a 4 GiB, una dirección original y un destino no encontrado.

- **1.12 · Validar gráficos.** Probar Metal mediante el `wgpu` existente. `gfx.rs` selecciona hoy Vulkan u OpenGL, sin rama para Metal (líneas 26–30), y `present_test.rs` fuerza Vulkan cuando existe `PE2_TEST_VULKAN`. Confirmar API y dispositivo reales, compilar los shaders, comparar una escena sin ventana y luego verificar `runtime/gpu/`, `present.rs` y `video.rs` en pantalla. Revisar transparencia, profundidad, filtros, interpolación y escalado. La viabilidad y el rendimiento de Metal quedan por demostrar.

- **1.13 · Integrar audio y vídeo.** Probar SPU, XA, MDEC, reproducción de películas y reemplazos con las dependencias compiladas para ARM64. Comparar muestras sintéticas, orden y duración de fotogramas, sincronía, pausa y reanudación. Comprobar al oído si hay cortes o desfases en las sesiones locales.

- **1.14 · Completar la aplicación.** Aislar usos de Win32 en `main.rs`, `logfile.rs`, `launcher.rs`, `gamepad.rs`, `xinput.rs` y `runtime/replay.rs`. Probar arranque directo, salida y retorno al lanzador, teclado, mando, pantalla completa y mensajes de error. Conservar el orden de búsqueda de `paths.rs` y probar la prioridad de `PE2_HOME`, el modo portátil y la ruta existente `~/Library/Application Support/PE2PC`.

- **1.15 · Verificar mods y persistencia.** Repetir los recorridos de 0.7 con y sin fondos, máscaras, modelos, iluminación, texturas, películas y traducciones. Comparar imágenes equivalentes y revisar manualmente las diferencias entre GPU. Cargar copias de partidas previas, guardar en un entorno aislado, reabrir y verificar lectura cruzada con la referencia.

- **1.16 · Completar todas las utilidades.** Aplicar la matriz de herramientas del final a ambos paquetes de Rust, sus interfaces, los scripts y las comprobaciones de entrega. Verificar que el importador se abre desde el lanzador y que cada utilidad invoca el ejecutable del mismo destino.

- **1.17 · Aceptar macOS.** Repetir el conjunto completo de la fase 0, el recorrido de inicio a fin, el cambio de disco y las sesiones prolongadas. El usuario valida imagen, controles y sonido. Cerrar la fase con evidencia de paridad y las mediciones de rendimiento siguientes.

## Rendimiento en el Mac

La configuración local y el último arranque registrado confirman escala 8× e interpolación activa (`data/pe2.toml`, línea 5 y `game.log`, líneas 6206–6208). El objetivo de 60 FPS sostenidos en el M2 queda por medir. Mantener la temporización original de 59,94 Hz, unos 16,68 ms por intervalo (`runtime/vsync.rs`, líneas 11–12).

**Escenas con fondos en movimiento.** Conservar la regla que evita vibraciones entre los modelos y el fondo. Cuando la referencia suspende la interpolación, se esperan unas 30 imágenes distintas por segundo, una cada dos intervalos de refresco (`runtime/gpu/mod.rs`, líneas 333–361 y `runtime/gpu/interp.rs`, líneas 112–120). Comprobar los mismos tramos en las dos versiones. Una caída a 30 FPS fuera de los tramos previstos se investigará como posible regresión.

**Medición propuesta.** Separar los avisos de refresco (`video.rs`, líneas 233–248), las imágenes preparadas, incluidas las interpoladas (`runtime/gpu/mod.rs`, líneas 1799–1816), y los envíos a la pantalla (`present.rs`, líneas 508–512 y `camera_trace.rs`, líneas 22–25). Contrastar esos datos con la presentación efectiva en macOS. El contador del título por sí solo no demuestra fluidez.

Repetir recorridos a 8× con las mejoras HD activas, incluidos cambios de cámara, fondos animados y vídeo. Medir la distribución de los tiempos por fotograma, los intervalos perdidos, la pausa máxima, el consumo de memoria y los tiempos de carga. Revisar por separado las sesiones prolongadas y los cambios de zona descritos en `src/docs/TRANSITIONS.md`. Usar escalas inferiores solo para diagnosticar problemas.

**Criterio de rendimiento propuesto.** Registrar por recorrido y por tramo los tiempos mediano, p95, p99 y máximo, las imágenes distintas presentadas y los intervalos perdidos. Contrastar sesiones en frío y en caliente. Un descenso sostenido o repetible fuera de las excepciones previstas deja el objetivo pendiente. Documentar cualquier pausa aislada y su causa. Una media de 60 FPS por sí sola resulta insuficiente.

# Fase 2 · Linux x86-64 nativo en Steam Deck

**Entrada.** Reutilizar el núcleo validado en macOS. Las dos referencias i686 de la Deck seguirán disponibles por separado. El arranque nativo de Linux debe funcionar sin instalación de Proton ni SDK de Windows.

- **2.1 · Aislar la compilación Linux.** Separar en `toolchain/setup.sh`, `setup-linux.sh`, `env.sh` y `build.sh` los componentes nativos de las herramientas de compilación cruzada. Comprobar la instalación local en una ubicación de prueba con `PE2_TOOLCHAIN_DIR`. Validar el destino `x86_64-unknown-linux-gnu` sin variables de enlace de Windows.

- **2.2 · Enlazar y comprobar la arquitectura.** Generar objetos ELF y una biblioteca nativa, compilar los dos paquetes y revisar con `file` y `readelf` arquitectura, dependencias y símbolos. Ejecutar las pruebas de memoria, tabla, interrupciones y diagnósticos directamente en SteamOS y comparar con 0 y 1.

- **2.3 · Arrancar sin Proton.** Adaptar `play.sh` y verificar `PE2DD.desktop` para iniciar `pe2` sin pasar por `play.cmd`, rutas `Z:` ni prefijos de compatibilidad. Conservar opciones de mods, configuración y registro. Probar directorios con espacios, diferencias de mayúsculas, errores de entrada y las rutas de datos de `paths.rs`, incluidas `PE2_HOME` y `XDG_DATA_HOME`.

- **2.4 · Integrar la Deck.** Verificar la ventana del lanzador, los modos escritorio y portátil, el mando integrado, reconexión, audio, pantalla completa, pausa y suspensión del equipo. Probar Vulkan y las demás opciones compatibles con el dispositivo. Registrar la API real y confirmar que la reanudación mantiene estado, controles y sonido.

- **2.5 · Repetir paridad y utilidades.** Ejecutar las pruebas de la fase 0 y la matriz de herramientas en Linux. Comparar una partida de prueba en ambos sentidos con macOS y la referencia de 32 bits. Verificar el recorrido completo y solicitar la revisión visual y de sonido en la Deck.

- **2.6 · Medir en el dispositivo.** Repetir el protocolo de la fase 1 con la misma Deck, perfil energético, refresco y mods de la medición inicial. Separar la mejora respecto de Proton del requisito absoluto. El modo Deck de `launcher.rs` ajusta la interfaz y la pantalla completa. Comprobar en ejecución que la escala interna y los efectos siguen activos.

**Cierre de la fase 2.** Binarios Linux x86-64, ejecución directa, paridad completa y 60 FPS estables a 8× con todas las mejoras HD, salvo los tramos intencionales de 30 FPS. El perfil de 3–4× mencionado en `ROADMAP.md` no sustituye este requisito. Riesgo: bajo Proton, la medición del 28 de diciembre da 55–60 imágenes por segundo (`ROADMAP.md`, tabla de `PE2_MODEL_DEPTH`). Alcanzar el objetivo depende también del trabajo en la GPU, no solo de la migración.

# Fase 3 · Windows x86-64 desde la Steam Deck

**Entrada.** Reutilizar el núcleo común y la separación de destinos. La preparación del entorno x64 puede revisarse antes, manteniendo la prioridad de macOS y Linux.

- **3.1 · Preparar el destino cruzado.** El instalador de `toolchain/setup-linux.sh` y las rutas de `toolchain/env.sh` preparan actualmente i686 y bibliotecas x86. Añadir el destino Rust x64, las bibliotecas x64 de SDK y CRT y su entorno de Clang y LLD. Mantener las versiones fijadas, las licencias y los manifiestos. Verificar por separado que i686 y Linux aún compilan.

- **3.2 · Adaptar el enlace Windows.** Generar objetos COFF AMD64 y vincular el programa, el importador, los recursos y los símbolos de depuración. Limitar las opciones de base fija y supuestos de punteros de cuatro bytes a la referencia i686. Revisar la convención de llamada y las conversiones entre identificadores del sistema y direcciones originales. Windows x64 es LLP64: `long` sigue en 32 bits, pero `HANDLE` y los tamaños del sistema ocupan 8 bytes en el límite C/Rust.

- **3.3 · Comprobar los artefactos.** Inspeccionar con `file` y las herramientas LLVM disponibles que ambos ejecutables son PE32+ AMD64. Revisar dependencias, símbolos, recursos e informes de datos incluidos. Construir también los binarios de prueba para Windows en la Deck y dejar evidencia separada de compilación y ejecución.

- **3.4 · Hacer pruebas preliminares.** Si el ejecutor lo admite, probar los binarios x64 bajo Proton en un prefijo aislado de las referencias. Comprobar `play.cmd`, el lanzador, el importador y las pruebas rápidas. Un fallo del ejecutor y un fallo del programa se registran por separado. La validación de Windows seguirá pendiente.

- **3.5 · Validar en Windows nativo.** Cuando haya un equipo, ejecutar los binarios de prueba y el programa directamente. Revisar `build.cmd` cuando se disponga del entorno de compilación correspondiente, `play.cmd`, consola, rutas portátiles y `%APPDATA%\PE2PC`, mando y XInput, audio, gráficos, guardado y cierre. Repetir los recorridos completos, la matriz de herramientas y la aprobación visual del usuario.

**Cierre de la fase 3.** Registrar dos resultados independientes. La compilación cruzada queda acreditada con los artefactos x64 comprobados. La paridad de Windows requiere la ejecución nativa. Mientras solo haya Mac y Deck, el estado máximo será «compilado, pendiente de validación nativa».

# Matriz de comprobaciones para cada destino

| Área | Trabajo y evidencia esperada |
| - | - |
| Código y compilación | Ejecutar formato, Clippy, pruebas de ambos paquetes y revisión de unidades C por destino. Comparar compilación limpia e incremental. Un cambio de destino o de opciones de compilación debe reconstruir los objetos afectados. |
| Herramientas del programa | Verificar las opciones de `src/crates/pe2-host/src/main.rs`, incluidas `--indexed-check`, `--mod-check`, `--upscale-prepare`, `--build-rgba-cache`, `--dynamic-masks-check` y `--backdrop-seek-check`. Comprobar resultados y códigos de salida con entradas válidas e inválidas. Separar los casos que requieren recursos locales. |
| Importador | Compilar `pe2-lang-import` junto al programa. Probar interfaz, `run` e `import` en entornos temporales. Revisar en `pe2pc.rs` y `pipeline.rs` que se invocan el ejecutable correcto y `--extract`. La validación con recursos reales requiere una sesión local del usuario y comprobar que se carga el mod resultante. |
| Generadores y traducciones | Revisar `gen_asset_names.py`, `gen_glyph_tables.py`, `hd_fonts.py`, `import_dialogue.py` e `import_strings.py`. Comparar formatos y resultados reproducibles con entradas de prueba. Inventariar también los scripts auxiliares de `src/decomp/` y conservar su destino original. |
| Diagnóstico | Ejercitar grabación, reproducción, trazas de interrupción, instrumentación de C, comparación de rutinas, simbolización, perfilado y vigilancia de memoria. Verificar que el error provocado identifica la función, la arquitectura y la dirección esperadas. |
| Entrega | Adaptar `src/tools/third_party.py` al destino y comprobar las licencias de ambos ejecutables. Revisar los binarios con `check_exe_game_data.py` cuando estén disponibles sus entradas locales de verificación. Si faltan, anotar la revisión pendiente antes de distribuir. |

## Seguimiento, recuperación y aprobación

En cada tarea registrar revisión, destino, entorno, comando, resultado, primer fallo, casos omitidos y ubicación de la evidencia local. Revisar la cobertura por módulo y por requisito. Repetir primero el caso afectado y después el conjunto común. Ante una regresión, conservar el caso mínimo, aislar el cambio y volver al último artefacto válido sin alterar las referencias.

Al completar cada paso verificable, actualizar `ROADMAP.md` y la documentación aplicable en `src/docs/engine/`. Actualizar `AGENTS.md` al incorporar la compilación en Mac y los nuevos destinos de la Deck. Las rutas de prueba deben seguir separadas de la instalación. Una futura sustitución de `pe2.exe` requiere respaldo verificado por SHA-256, reemplazo atómico y posibilidad de recuperar la copia anterior.

**Primer avance comprobable.** Conservar los hashes de A y B, ejecutar las pruebas existentes y demostrar que el comparador localiza una diferencia conocida y rechaza un registro incompleto. El comparador pasó las pruebas sintéticas. Faltan las referencias A y B.
