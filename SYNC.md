# SYNC.md

Archivo de traspaso del proyecto. Mantener las reglas de [AGENTS.md](AGENTS.md). Al terminar, reescribir este archivo con los resultados y los pasos pendientes.

## Continuar en Mac ARM64 · 1.9

En la rama `64bits`, continuar [1.9](PLAN-64bits.md#integración-del-programa-y-las-herramientas). El programa completo aún no se enlaza. Mantener un commit local por etapa.

Siguiente en 1.9: enlazar los cuerpos ARM64 con los nombres por imagen (`pcfn_<imagen>_<dirección>_<nombre>`) que ya usa `thunks.c` y comparar cada grupo con la fase 0. En la Deck, recompilar i686 y pasar `./build.sh --quick --check --no-install`: los cambios del decomp solo afectan a `PC_ADDR32`, pero falta confirmarlo con la compilación.

Pendiente para 1.10: implementar `pc_window_cap_translate` y `pc_window_options_category`, que deben devolver memoria de la ventana; llamar a `pc_install_port(&pc_port)` tras cada enlace de ventana; y leer en el host las direcciones `uint32_t` que devuelve `pcMenuTexts` en 64 bits. Los datos del port que el programa guarde y no estén reservados abortan en `pc_addr` con archivo y línea. Añadirlos a `src/port/reserved.tsv` a medida que aparezcan.

### Mac ARM64 (M5) · 2 de enero de 2027 · tablas completas

- `./toolchain/setup.sh` instaló la toolchain en `toolchain/mac/`. Los seis paquetes coincidieron con el manifiesto. No se instaló nada fuera del repositorio.
- [Validación de tablas](src/docs/engine/ABI.md#inventario-por-imagen--19-en-curso). La ejecución completa contrasta el inventario con los 617 pares y escribe `link/thunks.c` e `images.tsv` solo si no hay defectos. Primera medición: 612 pares y seis defectos en tres imágenes. Los cinco pares detenidos se resolvieron así:
  - `patio_leaping_strangers`: con `PC_ADDR32`, llama a `printf` donde usaba `GPU_printf`. Ningún código reasigna ese puntero y la imagen no contiene `SetDumpFnt`.
  - [Reserva del port](src/docs/engine/ABI.md#reserva-del-port--19). Cinco funciones y 21 datos del port tienen direcciones fijas en `src/port/reserved.tsv`, dentro de una región de 64 bits en 0x80800000.
  - Los dos punteros del host pasan, con `PC_ADDR32`, a `pc_window_cap_translate` y `pc_window_options_category`.
- En release se generaron y compilaron los 617 pares, sin diferencias de disposición, con las 10.033 funciones estáticas previstas y 12.813 funciones con firma válida. Las 410 imágenes coinciden con su resumen. El lote devuelve 0 y escribe las tablas. `images.tsv` es idéntico a `snapshot/images.tsv`, y `pc_port` contiene 5 claves de función y 21 datos. El informe contiene 707 nombres externos, entre ellos las dos funciones `pc_window_*` pendientes.
- La ejecución tardó 1.010,69 s de pared, frente a 127,48 s de la primera. La mediana de compilación por par pasó de 0,87 s a 6,99 s mientras Microsoft Defender y el indexador de VS Code ocupaban la CPU. No comparar ese tiempo con otras mediciones.
- `./build.sh --pilot` pasó cinco ejecuciones por perfil en release y debug, incluido el caso del port en ambas ventanas. Los 71 estados de `irq` coinciden con la referencia de 1.8 en los dos perfiles. El preprocesado i686 y el de la rama sin `PC_PORT` de `menu.c`, `captions.c` y `patio_leaping_strangers.c` son idénticos a los anteriores. Pasaron 57 pruebas de Python 3.12, sin omisiones.
- Registros en `.local-codex/`: `full19z.log`, `full19z2.log`, `addr32-19z.json`, `addr32-19z2.json`, `pilot19z-release.log`, `pilot19z-debug.log`, `irq19z-release.jsonl`, `irq19z-debug.jsonl` y `tests19z.log`.

### Mac ARM64 · 1 de enero de 2027 · avance parcial

- [Inventario y comandos](src/docs/engine/ABI.md#inventario-por-imagen--19-en-curso). En release se generaron y compilaron 534 de 617 pares en 46,68 s de pared, con cero diferencias de disposición y las 7.268 funciones estáticas previstas para esos pares. Se detuvo la generación de 83 pares. El lote devuelve 1. De 410 imágenes, 343 completaron sus unidades y coincidieron con el resumen de direcciones esperado.
- En `main` compilan 40 de 41 pares. Las 795 direcciones coinciden con el resumen de referencia. Queda `main/pc/menu` por el callback de la línea 126 y los datos y textos propios del port. Mantener la reserva de direcciones del port en 1.10. El resumen coincidente por sí solo no demuestra que la imagen esté completa.
- Se identificaron 9.617 firmas. Las diez funciones con `TaskSpawnArg` por valor usan una palabra de 32 bits. Los 37.167 archivos C y cabeceras de los 528 pares anteriores coincidieron byte a byte al probar el conversor en el lote 19x. Queda sin firma `neoArkShrineDrawPuzzleFrame`. Revisar sus llamadas con cero argumentos o con `Task*` antes de definir el despacho. El informe parcial contiene 674 nombres externos distintos, incluidos símbolos del host y del sistema. Falta enlazar los cuerpos con nombres por imagen, validar las tablas completas y comparar cada grupo con la fase 0.
- El control de punteros de mensajes detectó 260 usos de pila en 64 pares. En 55 son la única detención. En `gameplay/direction_input.c:304,336`, el receptor `playerActorTurnToYaw` lee solo `transform->rot.vy` y no retiene el puntero. La inicialización de `player_actor.c:5180` asigna la tabla que contiene esa entrada en la línea 897. Verificar posibles cambios de tabla y revisar el identificador dinámico de `gameplay/evs_scripts.c:496`. Comprobar quién conserva, modifica o devuelve el contenido antes de asignar espacio en la ventana. No truncar direcciones ni omitir el control. Otras detenciones incluyen macros, literales y llamadas indirectas sin prototipo.
- Pasaron 43 pruebas con Python 3.12, la comprobación sintáctica i686 de 604 unidades y cinco ejecuciones del piloto por perfil. Coincidieron los 71 estados de `irq` en debug y release con el registro de 1.8. Se comparó el preprocesado MIPS sin `PC_PORT` con la copia inicial, sin diferencias tras normalizar espacios en 615 pares. Quedan la verificación binaria PSX y la compilación y pruebas de la Deck.
- Resultados locales en `.local-codex/addr32-19y.json`, `full19y.log`, `tests19x.log`, `i68619y.log`, `psx19y.log`, `pilot19x-*.log` e `irq19x-*.jsonl`.

## Deck · 31 de diciembre de 2026 · 1.8 completa

- Base `42262ae`. `./build.sh --no-install` generó un PE32 i386 en release. Con `./build.sh --quick --check --no-install` pasaron formato, Clippy, 604 unidades de C, 21 pruebas de Python, 4 del importador y 120 del host. Se verificaron los doce casos sintéticos. Se omitió el grupo `Addr32` por falta de `xcrun`. La pasada rápida excluye los recursos opcionales, Vulkan, la repetición y los 16 casos externos.
- Coincidieron los 71 estados de `irq` con el [registro ARM64](sync/20261231-64bits/irq-arm64.jsonl). Siete entregas, tres callbacks, traza `0x91c`, ocho sondeos y resultado 4294967295. Se verificó la memoria tras ambos sectores. Sin instalación, ejecución del programa ni acceso a discos. SHA-256 de `pe2.exe` sin cambios, `66489786eb7faf964650d7ef98b1f8820981edffcf0a36f7d3b62d595459b8a8`.
- Registros en `.local-codex/fase18-deck.XBc1xGY3/`. El primer intento se detuvo al abrir `dist.lock` en una instalación de solo lectura. Con acceso de escritura pasó el lote `.local-codex/validacion.xniq3w72/`.
- [Lanzador de pruebas](src/docs/engine/CASES.md#casos-sintéticos-de-la-deck) con bloqueo local. Con Proton 10.0, directorio de prueba de solo lectura y permiso para ejecutar Wine, pasó el lote `.local-codex/validacion.o61t165t/`. Coincidieron los doce registros anteriores y el caso `irq` de ARM64. El bloqueo de Steam conservó su fecha, tamaño e inodo. En el entorno restringido el bloqueo local funcionó, pero `winepath` terminó con SIGSYS y en modo WoW64 se denegó el socket de `wineserver`. Ejecutar las pruebas de Proton en un entorno que permita ambos.

Para repetir el contraste desde la raíz, revisar las pruebas y las omisiones antes de aceptar el resultado. Si hay diferencias, conservar ambos registros y localizar el primer campo distinto.

```bash
set -euo pipefail
git status -sb
git log -3 --oneline
test "$(git branch --show-current)" = 64bits
ref=sync/20261231-64bits/irq-arm64.jsonl
test -s "$ref"
mkdir -p .local-codex
work=$(mktemp -d .local-codex/fase18-deck.XXXXXXXX)
sha256sum pe2.exe > "$work/antes.sha256"
./build.sh --no-install 2>&1 | tee "$work/build.log"
./build.sh --quick --check --no-install 2>&1 | tee "$work/quick.log"
out=$(sed -n 's/^Registros en //p' "$work/quick.log" | tail -1)
test -s "$out/1/irq.jsonl"
cat "$out/omisiones.log"
sha256sum -c "$work/antes.sha256"
python3 -B src/tools/compare_cases.py "$out/1/irq.jsonl" "$ref" | tee "$work/compare.log"
```

### Mac ARM64 · 31 de diciembre de 2026

Base `a169390` más cambios de 1.8. Cinco procesos por perfil y una exportación adicional por perfil en dos ventanas por proceso. Coincidieron debug y release. Pasaron 28 pruebas de Python 3.12, formato de Rust y sintaxis de 604 unidades i686. Sin discos ni instalación. Registros locales en `.local-codex/fase18/`. La referencia i686 no estaba disponible en el Mac.

## Mac ARM64 · 31 de diciembre de 2026 · 1.7 completa

- [Entrega cooperativa](src/docs/engine/ABI.md) en el hilo del programa. Se verificaron orden por vencimiento y secuencia, pausa, máscara, protecciones anidadas, ausencia de reentrada, los 64 registros GTE y la espera por ciclos. En cada perfil se comprobaron en el bitcode 36 entradas de función y 13 destinos de saltos hacia atrás.
- Cinco procesos correctos por perfil con `./build.sh --pilot` en release y debug. El reinicio con audio detenido no necesitó refrescos. Con desvanecimiento coincidieron los 34 estados esperados. Dispositivos simulados. Pasaron 28 pruebas de Python 3.12, formato de Rust y sintaxis de 604 unidades i686. Registros en `.local-codex/fase17/`.
- Retraso máximo en las cinco pasadas finales de release de 4.007.867 ns y en debug de 26.525 ns. En la prueba inicial con avisos preprogramados y rampa simulada se observó un máximo de 33.992 µs. La versión final usa el cálculo de vencimiento de VSync y la interpolación original. No se determinó la causa del pico inicial.
- Sin discos ni instalación. Pendiente recompilar i686 en la Deck tras 1.6 y 1.7. El host completo y los tiempos con dispositivos reales siguen sin validar. Para 1.8 comprobar la actualización de la tabla al terminar la lectura, antes de devolver el control.

## Mac ARM64 · 31 de diciembre de 2026 · 1.6 completa

- [Tabla de llamadas](src/docs/engine/ABI.md) compartida entre C y Rust. La cola sintética de 20 bytes pasa por el reescritor. En ambas ventanas se verificaron sondeo, finalización, cancelación, opcionales nulos y cambio de imagen en 0x8017D5D0. Durante la carga parcial no había destino. La RAM conservó los bytes de prueba.
- Cinco procesos correctos en release y cinco en debug con `./build.sh --pilot`. Pasaron 28 pruebas de Python 3.12, formato de Rust y sintaxis de 604 unidades i686 y de `boot.c` en ARM64. Registros en `.local-codex/fase16/`.
- Pendiente recompilar y probar i686 en la Deck. Sin enlace del programa completo, instalación ni discos. La generación general de tablas queda para 1.9 y el arranque para 1.10.

## Deck · 31 de diciembre de 2026 · Comprobación i686 de 1.5

- Rama `64bits`, revisión `8e5c4384e9bdae7394efb9c2186d3218b11d13c1`. Registros en `.local-codex/fase15-deck/`.
- `./build.sh --no-install` generó un PE32 i386 en release. Pasaron formato, Clippy y 120 pruebas del programa con `./build.sh --check --test`. En el primer intento el entorno de solo lectura impidió abrir `dist.lock` antes de ejecutar las pruebas. La repetición con acceso a ese archivo terminó sin fallos.
- `./build.sh --quick` pasó las 604 unidades de C, 120 pruebas del programa, 4 del importador y 21 de Python (12 en 0.8). Los doce registros sintéticos coincidieron con la pasada rápida de 0.8 mediante `compare_cases.py`, excluidos los tiempos. Mismas omisiones en `omisiones.log`, incluidos Vulkan, recursos opcionales, repetición y casos externos. Sin fallos nuevos.
- El SHA-256 de `pe2.exe` antes y después fue `66489786eb7faf964650d7ef98b1f8820981edffcf0a36f7d3b62d595459b8a8`. Sin instalación ni acceso a discos.
- Clang 22.1.8. En `toolchain/sysroot` está `usr/include/clang/Tooling/Tooling.h` y falta `libclangTooling.a`. La preparación de `test_addr32.Addr32` omitió sus siete pruebas porque busca `xcrun` en la Deck.

## M5 · 31 de diciembre de 2026 · 1.5 completa

### 1.5 · Conversión híbrida

- Mac del trabajo (Apple M5, SDK 26.5). `./toolchain/setup.sh` verificó los seis paquetes de `toolchain/manifests/macos-arm64.sha256` y Python 3.12.16 se instaló para el usuario con `uv`. El piloto de 1.4 dio los mismos resultados que en el M2. Registros en `.local-codex/m5/` y `.local-codex/fase15/`.
- [Reescritor y piloto](src/docs/engine/ABI.md). `tools/addr32` (LibTooling) aplica las reglas 1 a 7 y escribe la unidad convertida en `build/addr32/`. `main/tmd` se genera sin detenciones, compila para ARM64 con `int-conversion`, `incompatible-function-pointer-types` e `implicit-function-declaration` como errores y conserva la disposición i686 de cada record salvo `GsOT_TAG`, que pasa de 8 a 4 bytes como en la consola. Dos generaciones dan los mismos bytes.
- `./build.sh --pilot` y `--profile debug`: cinco procesos correctos por perfil. Además del caso de memoria, el `tmd.o` convertido crea un modelo desde un `TmdSource` sintético, copia la pose inicial, reserva el búfer y llama a `pc_model_created` con la dirección original. Rust lee las mismas palabras con `tmd_source.rs` y coinciden en las dos ventanas. Pasaron 28 pruebas de Python, `rustfmt` y la comprobación sintáctica de 604 unidades i686.
- Correcciones manuales bajo `PC_PORT` con la rama PSX idéntica (`clang -E -P` sin `PC_PORT`, comparado byte a byte): el cursor del área temporal en `main/scratch.h` y su uso en `tmd.c`. `pc_model_created` pasa a recibir `u32`, como la declara Rust.
- Medición para 1.9: se generan 156 de 617 pares de unidad e imagen. Casi todas las detenciones vienen de unas pocas macros, sobre todo la familia `SCRATCH_STACK_CURSOR`, `setaddr` y las de matrices GTE. La regla 8 (cadenas en la ventana) queda para 1.10: guardar la dirección de una cadena detiene la generación.
- Sin instalación, sin discos y sin ejecutar el programa.

## M2 · 31 de diciembre de 2026 · 1.4 completa

### 1.4 · Direcciones de datos

- [Contrato y límites](src/docs/engine/ABI.md). Pasaron cinco procesos por perfil con `./build.sh --pilot` y `./build.sh --pilot --profile debug`. Cada proceso reservó dos ventanas independientes de 4 GiB. Coincidieron las palabras originales. Se probaron los tres espejos desde cero, nulo opcional, área temporal, límites, alineación, punteros externos, desactivación y liberación.
- Pasaron 21 pruebas de Python, el formato de Rust y la comprobación sintáctica de 604 unidades i686. Evidencias en `.local-codex/fase14/`. La comprobación i686 de 1.5 incluye estos cambios de Rust. El piloto ARM64 enlaza el módulo de memoria, no el host completo. Sin instalación ni discos.
- Antes de usar el intérprete en 64 bits, asignar su pila dentro de la ventana. El vector actual de `pc_mips_call` se rechaza si queda fuera. Las llamadas de código se tratan en 1.6. La integración del arranque y de los punteros persistentes del host queda para 1.10 y el diagnóstico para 1.11.

### 1.3 · Inventario de 32 bits

- [Procedimiento y casos prioritarios](src/docs/engine/ABI.md). Clang 22.1.8, 604 unidades y 566 fuentes. Compilaron 604 en i686 y 4 en ARM64. En ARM64 se registraron 66.540 errores y 28.161 avisos, incluidas repeticiones de encabezados. No se desactivaron las comprobaciones de tamaño.
- 1.032 variantes iguales y 919 diferentes. En `GsOT_TAG` cambia la posición de `num`. Revisar también `TmdSource`, `GfxCoord` y `TaskSpawnArg` antes de la conversión. Pasaron 21 pruebas de Python. Resultados en `.local-codex/fase13/compile/` y `.local-codex/fase13/sources*.tsv`. Sin cambios de comportamiento, instalación ni acceso a discos.

### 1.2 · Piloto nativo

- Pasaron `./build.sh --pilot` y `./build.sh --pilot --profile debug` con cinco procesos por perfil. `file` indicó Mach-O ARM64 y `otool -L` solo libSystem. Sin Rosetta, biblioteca i686, pantalla, discos ni instalación.
- En ambos perfiles `otool -l` mostró __PAGEZERO de 4 GiB desde cero. Las reservas fijas sin sobrescritura en 0, 0x10000, 0x80000000 y 0xffffc000 devolvieron KERN_INVALID_ADDRESS. La reserva alineada de 4 GiB sin permisos rechazó otras reservas al inicio, al centro y en la última página. La primera página volvió a estar disponible tras liberar la ventana.
- Pasaron 15 pruebas con Python 3.12. Registros en `.local-codex/fase12/`. La reserva está en `src/tools/window_macos.c`. Los espejos y las conversiones de direcciones quedan para 1.4.

### 1.1 · Separación de destinos

- Deck, rama `64bits`, revisión `f29dcfa`. Pasaron `./build.sh --toolchain-check` y `./build.sh --no-install` en release. Los objetos de prueba de C y Rust son COFF i386 y quedaron en las rutas de `i686-pc-windows-msvc/release` de cada herramienta.
- La compilación incremental reutilizó las 606 unidades de C. Se regeneró la biblioteca y se verificaron sus 635 objetos COFF i386. El nuevo ejecutable es PE32 i386. A conservó su SHA-256 antes y después. Sin instalación ni ejecución del programa. Registros, versiones y huellas en `.local-codex/fase11/`.

```
2aed2750af5cdd20125677fff8d944c638f8da90df7a927e446906b3de0f1daf  src/build/game/pe2game.lib
cecb42806d359005c6f505549b1376311f6143a26f8d3af786abbe36e4a84968  src/target/i686-pc-windows-msvc/release/pe2.exe
66489786eb7faf964650d7ef98b1f8820981edffcf0a36f7d3b62d595459b8a8  pe2.exe
```

- M2 con SDK 26.5, Python 3.12.13, Rust y Cargo 1.100.1 y LLVM 22.1.8. Se verificaron los seis archivos de [herramientas](toolchain/manifests/macos-arm64.sha256) y la inclusión de `clang/Tooling/Tooling.h` con Clang++. Enlace de LibTooling pendiente.
- `./build.sh --toolchain-check` y la variante con `--profile debug` generaron cuatro objetos Mach-O ARM64. Se comprobó por separado un objeto C i686 COFF con `build_game.py --target i686-pc-windows-msvc --toolchain-check`. Pasaron las 14 pruebas de Python con el LLVM local. Sin enlace del programa ni instalación.
- La fase 0 terminó en la Deck sin discos. Las referencias siguientes corresponden a esa máquina.

### 0.8 · Validación automática

- [Comandos y requisitos](src/docs/engine/CASES.md). Usar `./build.sh --quick` para una pasada y `./build.sh --extended` para repetir, comparar y probar los recursos disponibles. Revisar `omisiones.log` en cada lote. Con las cinco entradas y Vulkan, las dos pasadas ampliadas dieron 120 pruebas correctas cada una. Pasaron las 604 unidades de C, 12 pruebas de Python y 4 del importador. Coincidieron los 12 casos sintéticos repetidos y los 16 externos de A y B.
- Controles negativos separados. Se rechazaron registros ausentes, truncados, alterados y omitidos, así como cuatro combinaciones incompatibles de opciones. Sin recursos ni referencias se identificaron siete omisiones. Los recorridos, la revisión visual, el audio real y la lectura cruzada quedan pendientes.
- Se usó el worktree de pruebas `pe2-pruebas/PE2PC-DD-HD`, base `43ebc15` con las fuentes locales sincronizadas. Se retiraron los dos worktrees temporales de la fase 0. Los registros se conservaron en la copia principal, en `.local-codex/fase08/validacion.o_bczxbv/` para la rápida y `.local-codex/fase08/validacion.c5s56d5e/` para la ampliada. A y B conservaron sus huellas. No se instaló ningún ejecutable.

### 0.7 · Recorridos breves

- [Procedimiento](src/docs/engine/CASES.md) para grabar y repetir controles en perfiles aislados de la Deck. Pasaron 12 pruebas de Python, incluidas cuatro nuevas con entradas sintéticas. No se ejecutó una sesión real.
- Una vez que funcione la versión de 64 bits, comparar tramos breves desde copias de partidas y añadir casos para los fallos encontrados. La revisión completa queda para la aceptación de la plataforma. No condiciona el inicio de 1.1.

### 0.6 · Comparación externa

- Coincidieron los 16 casos de A y B. [Manifiesto](sync/20261231-64bits/externas.json) y [procedimiento](src/docs/engine/CASES.md). Salidas originales separadas en `.local-codex/fase06/externas/A/` y `B/`. Se comprobaron las huellas de los ejecutables y de las 16 entradas. Los 11 archivos generados por cada versión coinciden byte a byte.
- Vulkan a 8×. Coincidieron los recuentos de 18 efectos y las 21 verificaciones de pantalla, incluida la carga en frío de un fondo sintético. Las siete búsquedas de vídeo devolvieron el fotograma exacto. Las duraciones se conservaron aparte y no sirven para estimar el rendimiento de una sesión.
- Ambas referencias rechazaron el fotograma cero, el índice 16 en 4 bits, un PNG truncado y el escalado por 9 de una textura de 256 píxeles de ancho. Este último devolvió 1 sin mensaje capturado y conservó la salida válida de 2048 píxeles.
- Solo en la copia instrumentada con las pruebas de 0.5 se ejecutó `python3 tools/build_game.py --sanitize` seguido de `cargo test --offline --locked --release -p pe2-host`. Pasaron 120 pruebas sin avisos de UBSan. Sus seis registros lógicos coincidieron con 0.5. Clang pedía una biblioteca externa al enlazar. Con `-fno-rtlib-defaultlib` usa los manejadores de `src/port/src/ubsan.c`. Un control separado detectó un desplazamiento de 32 y un índice 2 en un arreglo de dos elementos. Evidencias en `.local-codex/fase06/`.
- Las comprobaciones de cámaras, máscaras y sesiones que requieren los discos permanecen pendientes. Tampoco se probó la captura final en pantalla. No se accedió a discos ni partidas originales ni se sustituyó el ejecutable instalado.

### 0.5 · Pruebas sintéticas

- El diagnóstico de C comparte las opciones de `build_game.py`. Pasaron 604/604 unidades. La prueba de regresión comprueba una unidad válida, una con error y un filtro vacío (salidas 0, 1 y 2). También pasaron las siete pruebas del comparador.
- Dos ejecuciones con 120 pruebas de `pe2-host` aprobadas en cada una. Las pruebas de memoria y GTE se enlazan desde `pe2tests.lib` solo en el ejecutable de pruebas. Se activaron Vulkan sin ventana y las cinco rutas opcionales de recursos de 0.2. Los seis casos de cola y audio usan un proceso Linux i686 aparte. Los [doce registros lógicos](src/docs/engine/CASES.md) coincidieron al repetirlos. Los tiempos de entrega se guardan aparte.
- La prueba de interrupciones reprodujo una entrega durante la pausa. En el estado 3 se registró una entrega con el programa suspendido. Al comprobar la pausa antes de entregar el evento ya extraído de la cola, el valor bajó a cero. Tras reanudar se entregaron los siete eventos previstos. El comparador detectó la primera diferencia en `seq=3`, campo `delivered`.
- Las tarjetas inexistentes se crean al guardar. Una lectura fallida o de tamaño incorrecto se diagnostica y queda como tarjeta sin formato. Se comprobó la reapertura de una partida temporal y el rechazo de una copia truncada.
- En estas ejecuciones se pudo mapear KSEG1. KUSEG en `0x00010000` no estaba disponible y se comprobó la vista canónica. Quedan por validar ese espejo físico, el piloto en el Mac y las direcciones del proceso por encima de 4 GiB. La falta del fin de lectura se detectó tras el cuarto VBlank sin tocar el bucle del programa.
- Evidencias locales en `.local-codex/fase05/`, con `irq-antes/`, `uno/` y `dos/`. La copia de pruebas parte de `43ebc159d` con cambios locales. A y B conservan sus huellas. No se instaló nada ni se abrió el programa.

### Historial

Al empezar, `64bits` en `43ebc159d29055de1278160cae014234469de27c`, árbol limpio. El cambio de historial ya estaba hecho. Se verificaron en el remoto ambas puntas y la base común. Se conservó el antiguo `master` desde el historial local en `refs/backup/20261231/master` (`e7f825d674965ce6806f77edcb18813ee3ee84f8`). Sin fusionar ramas ni instalar nada.

### 0.1 · Dos ejecutables i686

- **A**, instalado, versión 0.9.3, revisión incrustada `e7f825d67`. 27 395 072 bytes, 30 de diciembre a las 14:09:17 −03. CodeView solo indica `pe2.pdb`. El perfil se confirmó por coincidencia con `src/target/i686-pc-windows-msvc/release/pe2.exe`. Sin binario debug ni coincidencias entre los 15 respaldos. SHA-256 antes y después de las pruebas, `66489786eb7faf964650d7ef98b1f8820981edffcf0a36f7d3b62d595459b8a8`.
- **B**, base de `64bits` y `master` en `5732c234017d93a1e199d870a5cb588c76c7851c`. Se compiló en la copia temporal `pe2-fase0/PE2PC-DD-HD`, ya retirada. Versión 0.9.3, 27 390 464 bytes. Salida inicial en `src/target/i686-pc-windows-msvc/release/pe2.exe` de esa copia. SHA-256 `cd7c1c00aec7832b7c6d143098978e71c53aa4c9e7b59a076e24cf2a52309163`.
- La revisión incrustada de A no basta para reconstruirlo. Su huella coincide con la instalación de capturas finales registrada en `master` (`72f9b31:sync/20261230-capturas/verified.sha256`). El árbol `src` de la revisión antigua es idéntico al de la base de B. Los cambios de captura de `72f9b31` quedan fuera de B. Tenerlo en cuenta al comparar imágenes.

### Configuración de A

`PE2DD.desktop` abre `play.sh`, que selecciona Proton según `PROTON_PATH` o la instalación local, fija `STEAM_COMPAT_CLIENT_INSTALL_PATH`, `STEAM_COMPAT_DATA_PATH` en el directorio local `proton/`, `SteamAppId=0`, `SteamGameId=0`, `PE2_HOME` en `data/`, `PE2_MODS=1` y `PE2_MODEL_DUMP=1`. `play.cmd` fija raíz, datos, mods y las rutas de ambos discos. Por defecto usa `PE2_MODEL_LIGHT=pixel`, `PE2_MODEL_DEPTH=1`, `PE2_MODEL_DUMP=1` y `PE2_TRACE=models`.

Modo experimental, escala 8, pantalla completa, fuentes HD, FXAA y filtro bicúbico. Mando automático con vibración y movimiento tipo tanque. Ajustes completos en la copia local `ajustes.toml`. Manifiesto ordenado por ruta, con SHA-256, tamaño en bytes y ruta separados por tabuladores. 2757 archivos, 10 362 819 276 bytes.

```
5e9801b06d4167c3f50494b15d5cec225dfd109e50594a77077641ab41607635  data/pe2.toml
6daa970f76085444fcc787431e665a850d9f2523c273cc17b13c022702bf8cf3  play.sh
118710f2e073cd570a7a7d11d20874d77c7fe872a0d0cc5895f71705d82840b2  play.cmd
24dac0400f0e83f657b2f6bac0e7afc0d3f25ef91e730726bbed454aa9b43e0f  PE2DD.desktop
baaf0486898b6cc9678195d23397c69099fbe2af1f41ad7398fccb5170e521c1  mods.tsv
```

### 0.2 · Resultados en la Deck

Linux x86-64, 265 GiB disponibles al inicio. Rust 1.100.1, Cargo 1.100.1, Clang 22.1.8 y Python 3.14.6. Enlaces locales a `bin`, `cargo`, `rustup`, `sysroot`, `windows-sdk` y `packages` en `toolchain/`. No existía `windows-cache`. Se usó el ejecutor `pe2-test-proton` con prefijo independiente. Registros completos y manifiesto en `.local-codex/fase0/` del repositorio principal, excluido por `.gitignore`. Los materiales anteriores están en `.local-codex/anterior/`. Usar el repositorio como espacio de trabajo.

| Comando | Resultado |
|---|---|
| `./build.sh --no-install` | Correcto. 604 unidades de `snapshot/` y dos del port. Sin advertencias en la salida. |
| `./build.sh --check` | Formato y Clippy correctos, sin advertencias. |
| `./build.sh --test` | 114 pruebas correctas, 0 fallidas, 0 ignoradas. Sin advertencias. Proton inicializó el prefijo de pruebas. |
| `cargo test --release -p pe2-lang-import` | 4 correctas, 0 fallidas, 0 ignoradas. Sin advertencias. |
| `python3 tools/probe_units.py` | **187/604 correctas, 417 con errores**, aunque devuelve 0. El script silencia las advertencias con `-w`. |
| `python3 -B -m unittest discover -s src/tools -p test_compare_cases.py -v` en `64bits` | 7 correctas, sin omisiones ni advertencias. |

Para repetir las pruebas adicionales, desde la raíz de B cargar `source toolchain/env.sh`, añadir `src/tools` al PATH, exportar `CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUNNER=pe2-test-proton` y entrar en `src/`. Se aislaron `PE2_HOME`, `PE2_MEMCARD1` y los temporales. Se activó `PE2_TEST_VULKAN=1` y se usaron copias de los mods para `PE2_TEST_SURFACE_GLB`, `PE2_TEST_FLOOR`, `PE2_TEST_PORCH`, `PE2_TEST_STREET` y `PE2_TEST_WEATHER`. No se inició el programa ni se accedió a los discos.

**Fallo previo del diagnóstico.** Con `--show 604` se confirmaron 416 unidades sin includes de `assets/` y dos conflictos de sección en una misma unidad, `src/gameplay/item_panels.c`, líneas 339 y 347. La prueba de control con las opciones reales de compilación dio 604/604. Se conservan ambos resultados de 0.2. La corrección de 0.5 incorpora esas opciones al diagnóstico.

**Referencia para comparar.** Usar `.local-codex/fase0/B-release.exe`, copia verificada de la primera compilación. Los comandos posteriores volvieron a enlazar B. La salida final del worktree tenía SHA-256 `f38e153a26fdc168aee1228672779cef52901ebada632f280ab3cb35063f60a4`. Solo difieren 12 bytes en las fechas de las cabeceras y el identificador CodeView. Ambos árboles seguían limpios después de las pruebas, antes de editar la documentación.

### Preferencias del usuario

- Español en respuestas y documentos; con el usuario, lenguaje llano y sin jerga.
- Código nuevo sin comentarios ni docstrings. Constantes e interfaces de un solo uso, escritas donde se usan.
- Pruebas pocas, acotadas y precisas; no probar textos ni registros.
- Commits en Conventional Commits, con tipo y ámbito en inglés y descripción en español. Sin créditos a IA ni `Co-Authored-By`, y sin mencionar otros proyectos.

### Comparador

Se mantienen el [formato](src/docs/engine/CASES.md), la opción `--replay game.log` y los resultados anteriores de [pruebas](sync/20261231-64bits/tests.txt) y [línea de comandos](sync/20261231-64bits/cli.txt).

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
