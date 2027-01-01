# Registros comparables

Un archivo JSON Lines UTF-8 por caso. Ejemplo completo de la versión 1.

```jsonl
{"type":"case","version":1,"name":"inicio","revision":"a","architecture":"i686","config":{},"seed":0,"inputs":[]}
{"type":"event","seq":1,"name":"carga","data":{}}
{"type":"state","seq":2,"name":"memoria","fields":{"address":"0x80001000","value":7}}
{"type":"end","count":2,"status":"ok"}
```

Numerar eventos y estados desde 1 en orden lógico. El recuento incluye ambos. Para `fail` y `skipped` incluir `reason`. Registrar campos explícitos y direcciones originales de ocho dígitos hexadecimales. Excluir relleno, punteros del proceso y horas absolutas. Se rechazan cadenas con más de ocho dígitos hexadecimales tras `0x`. Guardar duraciones en `<caso>.timing.jsonl` con el mismo `seq`.

Ejecutar `python3 src/tools/compare_cases.py a.jsonl b.jsonl`. Se omiten revisión, arquitectura y claves que empiezan por `_`. El orden de las listas importa. Los dos archivos deben estar completos y compartir cabecera comparable.

- 0 si coinciden, incluso si ambos registran el mismo fallo.
- 1 ante la primera diferencia de contenido, orden o cantidad.
- 2 ante condiciones distintas, JSON inválido, cierre ausente o recuento incorrecto.
- 3 si un caso quedó pendiente.

Para revisar una reproducción individual usar `python3 src/tools/compare_cases.py --replay game.log` con un registro por ejecución. Se exige `done at update` y se informa el primer `out of step`. Las diferencias de intervalos entre actualizaciones se omiten. El código de salida del programa no interviene.

## Casos sintéticos de la Deck

`pe2-test-proton` usa el prefijo `.test-proton/`. Si la instalación ya está preparada y su `dist.lock` es de solo lectura, el lanzador enlaza los archivos de Proton dentro del prefijo y crea allí su propio bloqueo. Si faltan el prefijo base o los ajustes de la distribución, hay que completar la preparación de Proton con acceso de escritura. Wine necesita permiso para ejecutar procesos i686 y crear el socket local de `wineserver`.

En una copia de trabajo independiente de las referencias, con la toolchain local enlazada, ejecutar desde la raíz. La salida se crea en una carpeta nueva para conservar las anteriores. El banco de audio necesita Linux x86-64 con soporte i686, Clang, LLD y la biblioteca C de 32 bits en `/usr/lib32`. El resto se ejecuta en Windows i686 mediante Proton. No hacen falta discos ni partidas.

```bash
set -e
source toolchain/env.sh
mkdir -p .local-codex
out=$(mktemp -d "$PWD/.local-codex/casos.XXXXXXXX")
mkdir -p "$out/home" "$out/tmp"
export TMPDIR="$out/tmp" PE2_HOME="Z:$out/home" PE2_MEMCARD1="Z:$out/home/test.mcr"
export PATH="$PATH:$PWD/src/tools"
export CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUNNER=pe2-test-proton
export PE2_CASE_DIR="Z:$out/uno"
./build.sh --test
python3 -B src/port/tests/stream_cases.py "$out/uno"
export PE2_CASE_DIR="Z:$out/dos"
(cd src && cargo test --release -p pe2-host)
python3 -B src/port/tests/stream_cases.py "$out/dos"
for caso in memory tmd_source modules irq gte memcard cdstream_queue audio_idle audio_immediate audio_fade audio_opening audio_missing_read; do
    python3 -B src/tools/compare_cases.py "$out/uno/$caso.jsonl" "$out/dos/$caso.jsonl"
done
```

Comprobar primero la salida de las pruebas. El comparador acepta dos fallos idénticos. La semilla es `0x504532`. Sin `PE2_CASE_DIR` las pruebas Rust ejecutan las mismas comprobaciones sin escribir registros. El archivo `irq.timing.jsonl` contiene los retrasos en nanosegundos, incluida la espera provocada por la prueba. Los registros de GTE modificados por el manejador se restauran deliberadamente.

| Caso | Comprobación |
|---|---|
| `memory`, `tmd_source` | Límites, espejos de RAM, área temporal, nulo opcional, lectura de nueve campos en C y Rust, recuentos y direcciones inválidos. En accesos válidos, `_mapped=0` indica que se usó la vista canónica por no estar disponible el espejo. |
| `modules`, `irq` | Dos destinos en una dirección, recarga incompleta, lectura por sectores, cancelación de la validez del destino anterior, pausa, orden y entrega única. La prueba de interrupciones se ejecuta en un proceso hijo con límite de 15 segundos. |
| `gte`, `memcard` | Comprobaciones de `gte_test.c`, 64 registros, escritura entre bloques, reapertura y rechazo de una tarjeta truncada. |
| `cdstream_queue` | Entradas de 20 bytes, sondeo, finalización, cancelación en dos pasos y campos opcionales. |
| `audio_*` | Reinicio en reposo, cancelación inmediata, reducción de volumen, apertura pendiente y falta de fin de lectura. En el último caso se espera que el supervisor detecte la espera y termine únicamente el proceso de prueba. |

Para aislar el diagnóstico de C después de generar las unidades, ejecutar desde `src/` el comando `python3 -B tools/probe_units.py --show 5`. Comparte opciones y cabeceras con el compilador. Devuelve 0 si todas las unidades seleccionadas pasan, 1 ante errores de compilación y 2 si la selección está vacía.

## Comparación externa de dos ejecutables i686

Desde la raíz en la Deck, con Proton y FFmpeg con libx264. Elegir un directorio de salida que aún no exista. Los ejecutables de entrada deben ser las dos referencias locales verificadas.

```bash
python3 -B src/tools/reference_cases.py pe2.exe .local-codex/fase0/B-release.exe .local-codex/comparacion-01
```

El ejecutor genera una sola vez las entradas sintéticas, comprueba sus huellas y ejecuta una copia de cada binario con el mismo lote de comandos. Usa un prefijo de Proton exclusivo del lote y separa el directorio de trabajo, la configuración, la tarjeta y los temporales de A y B. El límite es de 180 segundos por versión. Cada carpeta conserva los registros originales, códigos de salida, archivos producidos y registros JSONL. No se reemplaza una referencia previa. Ante una divergencia, conservar ambas carpetas, comprobar las huellas de las entradas, repetir en otro directorio y revisar el primer campo distinto antes de aprobar el caso.

| Grupo | Qué se compara |
|---|---|
| `effects`, `screen`, `cold` | A escala 8×, recuentos de píxeles de 18 efectos y recortes normales e invertidos. El segundo recorrido de pantalla añade un fondo sintético cargado en frío. |
| `seek`, `zero` | Siete búsquedas exactas en un vídeo H.264 de 45 fotogramas sin audio y rechazo del fotograma cero. Los tiempos quedan en `seek.timing.jsonl`. |
| `indexed`, `invalid`, `truncated`, `scale`, `overflow`, `convert`, `roundtrip` | Texturas de 4 y 8 bits, índice fuera de rango, PNG truncado, límite de 2048, conservación de la salida válida tras excederlo, conversión desde una escala de grises y relectura. |
| `prepare`, `finish`, `mod`, `cache` | Preparación y acabado de una textura, comparación con un fondo y una textura sintéticos, dimensiones y contenido de las cachés RGBA. |

Se comparan los campos lógicos y las huellas de las salidas, con tiempos y mensajes de entorno separados. Los casos negativos deben devolver 1. Se comprueba también el estado final de cada caso, ya que dos fallos idénticos pueden coincidir. Las pruebas internas instrumentadas se ejecutan aparte. Las cámaras, máscaras y recorridos que dependen de discos necesitan una sesión local con los recursos del usuario.

## Recorridos breves en la Deck

El usuario ejecuta estos comandos desde la raíz con Proton y la instalación local. Cada grabación necesita una carpeta nueva. Al terminar el tramo, cerrar el programa normalmente. La reproducción se cierra sola. Para repetir con otra referencia, indicar su ruta mediante `--exe`.

```bash
python3 src/tools/replay_session.py record .local-codex/tramo-01
python3 src/tools/replay_session.py replay .local-codex/tramo-01
python3 src/tools/replay_session.py replay .local-codex/tramo-01 --exe .local-codex/fase0/B-release.exe
```

Sin opciones se parte de una tarjeta vacía, sin mods, a 8×. Al grabar, `--card ruta.mcd` copia una tarjeta de 128 KiB y `--mods` copia los mods locales. Reservar espacio para una copia de los mods en la carpeta de referencia y otra por ejecución. El perfil inicial, los controles y la tarjeta se comprueban por SHA-256. Cada ejecución tiene su propio ejecutable, prefijo, configuración, tarjeta de trabajo y `session.log`. Conservar la carpeta completa fuera de Git.

El código 1 indica una diferencia de posición, orientación o temporización. El 2 indica un error de ejecución o una reproducción sin confirmar, incluido el límite de 600 segundos, ajustable con `--timeout`. El 0 al reproducir confirma el inicio y el final esperados sin diferencias notificadas. El número de posiciones indica cuántas se grabaron. El programa no confirma cada comparación individual. Con cero posiciones solo se comprueba el recorrido de los controles y su temporización. La presentación, el audio y el guardado requieren comprobaciones aparte.

## Validación automática en la Deck

Desde la raíz de una copia de trabajo con la toolchain local, Proton y las dependencias de Cargo ya disponibles, ejecutar `./build.sh --quick`. Usa el snapshot, comprueba las 604 unidades de C, ejecuta las pruebas de Python y de ambos paquetes de Rust y valida los doce casos sintéticos. Los casos de cola y audio requieren la biblioteca de 32 bits de Linux descrita arriba. Añadir `--check` para incluir formato y Clippy. Ambos modos de validación usan las carpetas de compilación de la copia de trabajo y rechazan la instalación.

Para repetir los doce casos y comparar los registros, usar `./build.sh --extended`. Con las dos referencias y FFmpeg con libx264 también ejecuta los 16 casos externos, que requieren Vulkan. Las rutas de `--a`, `--b` y los recursos pueden ser absolutas o relativas a la raíz. Este ejemplo usa las copias locales preparadas en la Deck y muestra las rutas predeterminadas de A y B.

```bash
D=.local-codex/fase0/pe2dd
PE2_TEST_VULKAN=1 \
PE2_TEST_SURFACE_GLB="$D/models/bb455a4fa4b6bf73.glb" \
PE2_TEST_PORCH="$D/backgrounds/stage2_201_file7_1.png" \
PE2_TEST_FLOOR="$D/backgrounds/stage2_101_file2_1.png" \
PE2_TEST_STREET="$D/backgrounds/stage2_201_file2_1.png" \
PE2_TEST_WEATHER="$D/restored/stage2_201_file2_1.png" \
./build.sh --extended --a pe2.exe --b .local-codex/fase0/B-release.exe
```

Cada lote crea `.local-codex/validacion.XXXXXXXX/`. Revisar primero `omisiones.log`. El contador de Rust incluye pruebas que retornan antes de comprobar un recurso ausente. El código cero solo cubre las comprobaciones ejecutadas. Un fallo interrumpe el lote y muestra el comando y su registro. Repetir el mismo comando de validación con las mismas variables. Para revisar un caso, comparar `1/<caso>.jsonl` y `2/<caso>.jsonl` con `compare_cases.py`. Las salidas externas quedan en `externos/A/` y `externos/B/`. Los perfiles, tarjetas y prefijos de Proton de las pruebas se guardan aparte de los de uso normal.
