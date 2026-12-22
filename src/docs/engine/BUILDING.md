# Compilación

La compilación lee datos de los discos del usuario (USA, discos 1 y 2). Todo lo derivado queda en directorios ignorados (`decomp/rom`, `decomp/assets`, `decomp/build`, `build/`).

## Requisitos (Windows)

- Rust estable con el target `i686-pc-windows-msvc`
- Visual Studio Build Tools con las bibliotecas x86
- LLVM 18 o superior (`clang`, `llvm-lib`, `llvm-nm`, `llvm-objdump` en `PATH`)
- Python 3.10 o superior
- `chdman` si los volcados son CHD

Mantener `core.autocrlf` desactivado: los parches del decomp no aplican con finales de línea CRLF.

## 1. Preparar el decomp (una vez)

```sh
cd decomp
python -m venv venv
venv/Scripts/python -m pip install -r requirements.txt
```

Colocar las imágenes en `decomp/rom/image/` como `SLUS-01042.bin/.cue` y `SLUS-01055.bin/.cue`. Desde CHD:

```sh
chdman extractcd -i "Disc 1.chd" -o rom/image/SLUS-01042.cue -ob rom/image/SLUS-01042.bin
chdman extractcd -i "Disc 2.chd" -o rom/image/SLUS-01055.cue -ob rom/image/SLUS-01055.bin
```

## 2. Extracción y build PSX

```sh
cd decomp
venv/Scripts/python ninja_config.py --iso_extract   # extrae los discos
venv/Scripts/python ninja_config.py                 # divide y configura
venv/Scripts/ninja                                  # build PSX
```

El build PSX aporta la dirección de cada símbolo y las unidades que enlaza cada imagen. Solo hace falta para cambiar el decomp o refrescar el snapshot.

## 3. Build del port

Desde `src/`:

```sh
python tools/gen_units.py      # unidades e imágenes, desde el build del decomp
python tools/build_game.py     # librería del programa: build/game/pe2game.lib
cargo build                    # ejecutable del host
```

`build` (`build.cmd` en Windows, `./build.sh` en Linux, desde la carpeta de la instalación) o `python tools/build.py` hace los tres pasos en orden, para en el primer error y muestra cuánto tardó cada uno. `check`, `test` e `install`, con o sin `--`, se combinan: `--check` agrega `cargo fmt --all --check` y clippy; `--test`, los tests de `pe2-host`; `--install` reemplaza el `pe2.exe` de la carpeta superior de forma atómica y antes lo guarda como `pe2-<sha256>.exe.bak`. Compila en release.

### Sin los discos

Sin el build PSX del decomp, los mismos tres comandos compilan desde `snapshot/` (o con `PE2_SNAPSHOT=1`): unidades, símbolos y huella de cada imagen, e includes de assets sin ningún valor (solo nombres, tipos y tamaños). El programa lee sus datos de los discos del jugador en ejecución, así que el resultado es equivalente, unidad por unidad.

El snapshot corresponde al commit del decomp de `snapshot/decomp.txt`.

El icono (`pe2.exe`, ventanas del programa y del lanzador) es `crates/pe2-host/res/icon.png`. Para usar otro, colocar un PNG cuadrado en `local/icon.png` y recompilar.

## 4. Ejecución

El host lee las imágenes (`.cue` o `.chd`) directamente:

```sh
target/i686-pc-windows-msvc/debug/pe2.exe "Disc 1.chd" "Disc 2.chd"
```

Sin argumentos, `pe2` abre el lanzador (Setup en el primer arranque: imágenes, memory cards, calidad; Play; Settings; Exit), que escribe `pe2.toml` y ejecuta el programa como `pe2 --play`, volviendo al salir. Las ejecuciones con `PE2_INPUT`, `PE2_REPLAY`, `PE2_LIBTEST` o `PE2_SELFTEST` no lo abren. El modo Deck (`[general] deck_mode`, automático en el Gaming Mode de Steam) lo abre en pantalla completa.

Bajo Proton o Wine en Linux el `pe2.exe` de release corre tal cual: los mandos se leen por XInput y los símbolos del lanzador salen de la fuente integrada si faltan las de Windows.

La configuración vive en `pe2.toml` en la carpeta de datos; `pe2.example.toml` documenta cada opción. Con las imágenes fijadas ahí, `pe2 --play` no necesita argumentos. Los argumentos y las variables `PE2_*` tienen prioridad.

## Variables de depuración

| Variable | Efecto |
|---|---|
| `PE2_TRACE` | Temas separados por comas, o `all` (ver abajo) |
| `PE2_RECORD_AUDIO=<file.wav>:<inicio>:<segundos>` | Guarda lo que reproduce el chip de sonido en ese intervalo |
| `PE2_SCALE=1..8` | Renderiza a ese múltiplo de la resolución de la consola, en color real sin dithering (las películas de 24 bits mantienen su resolución). El programa relee lo dibujado: un píxel de consola por bloque |
| `PE2_SUBPIXEL=0/1`, `PE2_PERSPECTIVE=0/1`, `PE2_TEXTURE_FILTER=nearest/bilinear`, `PE2_BACKGROUND_FILTER=nearest/bicubic`, `PE2_INTERPOLATION=0/1`, `PE2_INTERP_T=0..1` (posición entre dos fotogramas), `PE2_CRT=0/1`, `PE2_INTEGER_SCALING=0/1`, `PE2_FXAA=0/1` | Ajustes de video para una ejecución, sobre `pe2.toml` |
| `PE2_MODERN_PE=0/1` | Efectos modernos de las habilidades especiales para una ejecución, sobre `[video] modern_pe` de `pe2.toml` (activos por defecto) |
| `PE2_MODS=0/1` | Desactiva o activa los mods en esta ejecución |
| `PE2_HOME=<dir>` | Carpeta de datos alternativa |
| `PE2_MEMCARD1=<archivo>` | Memory card del slot 1 |
| `PE2_REPLAY=<grabación>.txt` | Reproduce una grabación desde el arranque sobre una copia de su memory card, actualización a actualización; pausa al terminar (P reanuda) y guarda una captura |
| `PE2_REPLAY_PAUSE=0` | No pausa al terminar la grabación |
| `PE2_REPLAY_EXIT=<segundos>` | Cierra el programa ese tiempo después del final |
| `PE2_SCREENSHOT=<dir>` | Guarda la imagen mostrada como PNG cada dos segundos |
| `PE2_SCREENSHOT_EVERY=<ms>`, `PE2_SCREENSHOT_AFTER=<segundos>` | Otro intervalo; primera captura más tarde |
| `PE2_SYNC_IRQ=1` | Entrega interrupciones solo donde el programa espera una (VSync, CdSync...), nunca entre dos instrucciones: distingue un fallo de timing de uno de lógica |
| `PE2_INPUT=start@20,cross@31.5` | Pulsa botones en esos segundos tras el inicio; `pause@t`, `screenshot@t` y `menu@t` equivalen a P, F9 y Esc |
| `PE2_WATCH=0x801D49C4[,...]` | Hasta cuatro direcciones: registra cada escritura con la dirección de la instrucción, usando los registros de depuración de la CPU |
| `PE2_PEEK=0x80082818:0x58[,addr:len...]` | Imprime esos bytes de la RAM PSX cada cinco segundos |
| `PE2_GPUDUMP=<segundos>` | Registra las primeras listas de comandos dibujadas tras ese tiempo, una línea por comando (F12 vuelca la actual) |
| `PE2_FONTSHEETS=<dir>` | Guarda las imágenes de texto redibujadas con las fuentes integradas como reemplazos indexados |
| `PE2_VLCDUMP=<dir>` | Guarda los últimos 200 fotogramas de películas y fondos decodificados; entrada de `PE2_LIBTEST=vlcfile` |
| `PE2_VLCPROGRESS` | Imprime el progreso de la decodificación VLC en `PE2_LIBTEST` |
| `PE2_LIBTEST`, `PE2_SELFTEST` | Pruebas internas del port |
| `PE2_LAUNCHER_SHOT=<file.png>` | Guarda la imagen del lanzador una vez estable y sale; `PE2_LAUNCHER_SCREEN=settings/controls/setup/mods` y `PE2_LAUNCHER_TAB=<n>` eligen pantalla y pestaña |
| `PE2_INTERPRET=<addr>,<A-B>...` | Con `build_game.py --route-calls`: ejecuta esas funciones en el intérprete MIPS |
| `PE2_SHADOW=...`, `PE2_SHADOW_SHOW=addr,...` | Ejecuta nativo e intérprete y reporta dónde difieren; `_SHOW` imprime esas palabras cada vez |
| `PE2_SNAPSHOT=0/1` | Fuerza o impide compilar desde `snapshot/` |
| `PE2_ASSET_INCLUDES=<dir>` | Experimentos: carpeta de includes de assets para `build_game.py` |

Temas de `PE2_TRACE`:

- CD y archivos: `cd` (comandos), `cdsector` (cada sector entregado), `files` (cada archivo leído, por su nombre de mod), `images` (overlays reconocidos en RAM), `mc` (memory cards), `startup` (tiempo, paso a paso, de leer los discos para fuentes y mods).
- Gráficos: `gpu` (listas de comandos y cambios de pantalla), `gpubig` (polígonos grandes), `dma`, `vram`, `hw` y `present` (renderizador), `textures`, `models`, `pgxp` (vértices con y sin posición exacta), `interp`, `interpcheck` e `interpshots` (fotogramas intermedios).
- Películas y sonido: `stream` (fotogramas de película), `mdec`, `movies` (inicio y fin, por hash), `xa` (sectores XA), `spu` y `spukeys`, `music` (canciones y ganancia de reemplazos).
- Tiempos: `vsyncwait`, `vsyncmode`, `waits`, `scene`, `pace`, `cputime`, `hang`, `lowmem`.
- Rendimiento: `cpu` imprime el uso de CPU de cada hilo cada 10 s (y el costo de entrega de interrupciones); `prof` muestrea el hilo del programa cada milisegundo en `pe2-prof.bin`, que se resume por función con `python tools/profile_report.py pe2-prof.bin [--skip SEGUNDOS]` (usa `target/i686-pc-windows-msvc/release/deps/pe2.map`).
- Otros: `move` (movimiento moderno), `rooms`, `text` (archivos de diálogo traducidos cargados), `stubs`.

Con `[debug] record_input = true` en `pe2.toml` (desactivado por defecto), cada sesión graba el mando en `recordings/<fecha>_<hora>.txt` de la carpeta de datos (las últimas diez, cada una con la memory card con que empezó).

Ante un cierre nativo se imprimen la dirección del fallo y la pila; `python tools/symbolize.py <addr>...` las traduce a funciones usando el mapa del linker (`target/.../deps/pe2.map`).

Para localizar una función nativa que se comporta mal frente al código MIPS original: compilar con `python tools/build_game.py --route-calls`, ejecutar con `PE2_INTERPRET` o `PE2_SHADOW`, y usar `python tools/bisect_native.py` para bisecar las funciones que rompen la geometría 3D.

## Controles

Flechas = d-pad, Z/X/A/S = Cross/Circle/Square/Triangle, Enter = Start, Backspace = Select, Q/W/E/R = L1/R1/L2/R2. Alt+Enter alterna pantalla completa sin bordes (`fullscreen = true` en `pe2.toml` arranca así; el cursor se oculta salvo `hide_cursor = false`). Esc (o Start + Select juntos en un mando; L3 + R3 o ninguno con `[input] menu_button`) abre el menú de pausa (`src/main/pc/menu.c` del fork; sus Options vienen de `crates/pe2-host/src/settings.rs`); donde no puede abrirse, como en películas, Esc pide salir (`[general] confirm_exit = false` sale de inmediato). P pausa y reanuda, F8 lista las texturas dibujadas (ver MODDING.md), F9 guarda una captura a la resolución interna en `screenshots/`, F10 cambia de disco a mano; para depurar, F11 escribe una marca de tiempo en el log y F12 vuelca la lista de comandos de la GPU.

## Carpeta de datos

Contiene `pe2.toml`, las memory cards por defecto (`memcards/`), capturas, grabaciones (`recordings/`), mods (`mods/`), lo que guarda la extracción (`dumps/`), `background-places.tsv` (ubicación en los discos de los fondos de mods nombrados por lugar; se puede borrar) y `pe2.log`. Está en `%APPDATA%\PE2PC` en Windows, `~/Library/Application Support/PE2PC` en macOS y `$XDG_DATA_HOME/pe2pc` (`~/.local/share/pe2pc`) en otros. Con un `portable.txt` vacío junto a `pe2.exe`, todo queda en la carpeta de `pe2.exe` (también si ya hay un `pe2.toml` ahí). `PE2_HOME` indica otra carpeta.

## Verificaciones

```sh
python tools/probe_units.py          # cada unidad compila para PC
cargo fmt --check                    # formato (rustfmt.toml)
cargo clippy --release -p pe2-host --tests   # sin avisos de lint
```
