# Port a PC: arquitectura

## Capas

```
┌────────────────────────────────────────────────────────────────┐
│ pe2 (Rust) host: ventana, bucle de fotogramas, config, mods    │
├────────────────────────────────────────────────────────────────┤
│ Runtime PSX (Rust, API extern "C")                              │
│  disco/CD (BIN/CUE, CHD) · GPU → wgpu · SPU → cpal · pad → gilrs│
│  memcard → archivos · MDEC → películas · timers/VSync          │
├────────────────────────────────────────────────────────────────┤
│ Lado C (port/): headers y rutinas Psy-Q propias, GTE por       │
│ software, posiciones subpíxel, thunks de imágenes              │
├────────────────────────────────────────────────────────────────┤
│ Código del programa: decomp/src (C, ~740k líneas, y versiones  │
│ en C de su ensamblador manual) compilado con clang por          │
│ tools/build_game.py a una librería estática                    │
└────────────────────────────────────────────────────────────────┘
```

Reglas de diseño:

- El código del programa sigue en C y cerca del decomp; los cambios del port van detrás de `#ifdef PC_PORT`, pequeños y fáciles de rebasar. Transpilar ~740k líneas produciría Rust `unsafe` no idiomático y rompería la sincronía con el decomp.
- La plataforma es Rust: formatos del disco, wgpu, cpal, gilrs y mods.
- El GTE queda en C como funciones `static inline` en un header (centenares de llamadas `gte_*` por fotograma), sin FFI por instrucción.
- Nada derivado de los discos entra en el binario ni en el repositorio; el comportamiento del programa original es la referencia.

## Decisiones técnicas

| Tema | Decisión | Motivo |
|---|---|---|
| Arquitectura | `i686-pc-windows-msvc` (32 bits) | Las estructuras se superponen a datos del disco y asumen punteros de 4 bytes |
| Compilador C | clang (`tools/build_game.py`) | Compila el C del decomp casi sin cambios, para el mismo objetivo que Rust |
| Memoria | RAM y scratchpad de PSX mapeados en sus direcciones de la consola (ver abajo) | El código direcciona datos por dirección fija entre imágenes, y los datos del disco contienen punteros PSX |
| Overlays | Todas las imágenes enlazadas; cada unidad se reescribe por imagen que la enlaza (`tools/pclink.py`) | Todos los overlays de una familia cargan en la misma dirección, así que nombres y direcciones se repiten |
| Datos del programa | Todos los globales (main, gameplay, overlays) viven en la RAM PSX, cargados desde el disco del jugador | Valores iniciales y diseño idénticos a la consola |
| `assets/*.inc` generados | Necesarios para compilar; salen de `snapshot/`, los mismos includes sin ningún valor | Los datos que definen se reasignan a la RAM PSX, así que los valores no importan |
| Generación de código | `-funsigned-char -fwrapv -fno-strict-aliasing -mno-sse` y similares (`tools/build_game.py`) | Semántica del build PSX; los globales solo se alinean como en la PSX |
| Funciones de runtime | `pcrt_<name>` para código sin cuerpo en C: librerías Psy-Q y ensamblador manual | Las no implementadas caen en stubs que registran la llamada, vía `/alternatename` |

## Modelo de memoria

El port conserva el mapa de memoria de la PlayStation. Al arrancar, el host
mapea 2 MiB en `0x80000000` (RAM, KSEG0) y 1 KiB en `0x1F800000` (scratchpad);
requiere un proceso de 32 bits con large-address-aware y base de imagen fija.
El `SLUS_010.42` del jugador se copia a su dirección de carga y se limpia el
BSS, como hacen la BIOS y crt0; el propio programa carga después los overlays.
Todo puntero es entonces un puntero válido del host: direcciones fijas,
punteros en datos del disco y punteros calculados.

El C decompilado se compila de forma nativa y `tools/pclink.py` reenlaza cada
objeto con las direcciones del build PSX del decomp:

- **Datos** definidos en C pasan a una referencia a `psx_<ADDR>`, un símbolo absoluto en su dirección PSX, de modo que el programa usa la copia en la RAM PSX.
- **Funciones** conservan su cuerpo nativo (`pcfn_<imagen>_<ADDR>_<nombre>`). Cuando una imagen está en memoria, el runtime escribe un `jmp` al cuerpo nativo en la dirección PSX de cada función. Tomar la dirección de una función da esa dirección PSX, así que los punteros a función guardados en datos funcionan y llamar a otro overlay llega al que esté cargado, como en la consola.
- **Llamadas** dentro de una imagen o hacia `main` siguen siendo llamadas nativas directas.
- **Código sin cuerpo en C** (librerías Psy-Q, rutinas en ensamblador) se llama como `pcrt_<name>` en el runtime. El estado de librería que vive en la RAM PSX se queda allí (por ejemplo, la semilla de `rand`).

La RAM es una sola sección mapeada en cada dirección donde la PSX la espeja y
Windows lo permite: `0x80000000` (KSEG0), `0xA0000000` (KSEG1) y desde
`0x00010000` (KUSEG). Windows nunca mapea los primeros 64 KiB, así que los
accesos allí (el programa lee por punteros nulos en algunos sitios, sin daño en
la consola) fallan, y un manejador decodifica la instrucción y la ejecuta sobre
el espejo de RAM (`runtime/lowmem.rs`: cargas, almacenamientos e instrucciones
ALU con flags exactos).

## Interrupciones

En la consola, los callbacks del programa corren en contexto de interrupción:
VSync, CD (datos listos y comando completo) y después GPU, SPU y timers. El
programa depende de ello, por ejemplo esperando en un bucle un flag que solo
pone un callback.

El runtime mantiene una línea de tiempo de eventos en un hilo de IRQ
(`runtime/irq.rs`). Cuando un evento vence, suspende el hilo del programa,
comprueba que las interrupciones estén habilitadas, ejecuta el manejador en su
propia pila y reanuda el hilo, igual que una interrupción. Las interrupciones
se retienen mientras el programa está en EnterCriticalSection y mientras el
hilo del programa está dentro de una función del runtime, para no suspenderlo
con un bloqueo del runtime o del CRT tomado. Las funciones del runtime que
esperan una interrupción (`VSync`, `CdSync`, `CdControlB`) las dejan pasar
mientras esperan.

## Código de librería

El programa llama a unas 430 rutinas de librería sin cuerpo en C: las
librerías Psy-Q y el ensamblador manual del decomp. Todas son nativas y
propias, así que no se compila ni ejecuta código de Sony:

- **Hardware y BIOS** (CD-ROM, GPU, VSync y timers, interrupciones y eventos, pad, memcard, sonido): Rust (`runtime/`).
- **Código de librería puro** (libgte, ayudas de paquetes de libgpu/libgs, el heap de libapi, libpress): C en `port/src/`, comprobado contra los originales: `PE2_LIBTEST` ejecuta una rutina y su código MIPS original con las mismas entradas aleatorias y compara el resultado.
- **Ensamblador manual** (renderizador TMD, descompresores LZ): C en `src/main/pc/hasm.c` del fork, comprobado llamada a llamada contra el original con `PE2_SHADOW`.

Al arrancar, cada rutina recibe un thunk en su dirección PSX, de modo que los
punteros a función guardados y las llamadas entre imágenes la alcanzan. Las dos
palabras MIPS que sobrescribe un thunk se guardan aparte: un pequeño
intérprete R3000 (`runtime/mips.rs`) puede ejecutar el código original de
cualquier rutina (`PE2_INTERPRET`), pero solo como herramienta de depuración;
una ejecución normal nunca entra en él. Las llamadas nativas a otra imagen
pasan por un trampolín que ejecuta el destino de forma nativa cuando tiene
thunk (`port/src/dispatch.s`).

## Funciones static

clang elimina una función `static` que nada en su archivo referencia, pero
otras imágenes llaman a algunas por dirección (puntos de entrada de overlays).
Cada unidad se compila mediante un pequeño envoltorio que incluye el fuente
original y referencia toda función static que el build PSX emitió para ella
(`tools/build_game.py`), de modo que todas existen de forma nativa.

## Overlays

El programa carga él mismo sus paquetes de código. El build registra, por cada
imagen, su dirección de carga, tamaño y dos hashes de su contenido (cabeza y
cola, con los bytes que cubren los thunks leídos como cero); ningún byte de
imagen llega al binario. Tras cada callback de CD, vertical blank y VSync el
runtime comprueba cada dirección de carga y, cuando hay una imagen distinta (o
la misma recargada sobre sus thunks), instala sus thunks (`port/src/images.c`).
La comprobación justo después de los callbacks de CD es necesaria: el programa
descomprime paquetes dentro de ellos y puede llamar a uno en cuanto vuelve la
interrupción.

## GPU, MDEC y streaming

La GPU se emula a nivel de comandos (`runtime/gpu`) y se dibuja en la tarjeta
gráfica con wgpu (`hw.rs`): polígonos, líneas y rectángulos GP0, texturas con
CLUT y ventanas de textura, semitransparencia y bits de máscara, sobre una
textura del tamaño de la VRAM a la resolución interna, alimentada por las
llamadas nativas de libgpu (tablas de ordenación, transferencias de imagen,
entornos de dibujo y de visualización). La CPU conserva la VRAM de 1024x512 en
15 bits que el programa envía desde la CPU (`vram.rs`), de donde salen
texturas y paletas; lo que solo dibujó la tarjeta se lee de vuelta, un píxel de
consola por bloque, cuando el programa lo lee o lo usa como texels indexados.
El área de visualización se muestra en una ventana del host (`video.rs`,
`present.rs`), con el teclado mapeado al pad.

A resoluciones mayores, el GTE por software conserva la posición exacta de cada
proyección y el renderizador la usa cuando la primitiva aún contiene lo
guardado (`port/src/pgxp.c`), con las pruebas de orientación del programa
hechas sobre las posiciones exactas. Esas posiciones llevan además la identidad
de cada vértice del modelo, lo que permite a `gpu/interp.rs` dibujar
fotogramas intermedios a 60 fps con los modelos a medio camino.

El MDEC decodifica macrobloques desde los datos de longitud de racha que le
envía libpress (`runtime/mdec.rs`). Las películas STR se transmiten con un
CdRead2 nativo y un anillo St* (`runtime/stream.rs`) que ensambla los sectores
de cada fotograma de forma contigua en el buffer en anillo del programa. Un
fotograma sale en columnas de 16 píxeles, y la finalización del DMA de cada
columna pide la siguiente; las finalizaciones llegan en un timer a la velocidad
del MDEC de la consola, cada una cronometrada desde que venció la anterior
(`runtime/hw.rs`), y una nueva decodificación, o retirar el callback de salida,
espera al fotograma en salida, como hace la consola con el MDEC ocupado.

## Mods

Los mods cambian lo que muestra el programa, nunca sus datos ni su lógica
([`MODDING.md`](MODDING.md)); `mods/` contiene cada tipo, enganchado donde los
datos del programa pasan por el runtime:

| Tipo | Gancho |
|---|---|
| Archivos | el CD sirve la versión del mod por su primer sector (`runtime/cdrom.rs`, `mods/files.rs`) |
| Fondos | por hash de la imagen enviada a VRAM (`runtime/gpu/mod.rs`, `mods/backgrounds.rs`) |
| Texturas | catálogo de hojas de textura (`mods/sheets.rs`); el renderizador dibuja el reemplazo (`runtime/gpu/textures.rs`, `hw.rs`) |
| Textos | todo lo dibujado con la fuente de los menús pasa por `pc_text_translate` (`mods/strings.rs`); los archivos de diálogo reciben copias traducidas al cargar (`mods/translate.rs`) |
| Música y películas | por hash (`mods/music.rs`, `mods/movies.rs`) |
| Memoria | parches y códigos GameShark en cada vertical blank (`mods/patches.rs`) |

Lo que los mods necesitan de los discos (catálogo, páginas de glifos de los
diálogos, ubicación de los fondos nombrados por lugar) se lee en hilos al
arrancar, y cada tipo de imagen se carga cuando se necesita por primera vez,
dentro de un presupuesto.

## Disco y CD-ROM

El host lee las imágenes del jugador directamente, como BIN/CUE o CHD
(`disc/`), encuentra el ejecutable de arranque por `SYSTEM.CNF` e ISO 9660 y lo
carga como la BIOS. El CD-ROM se emula a nivel de libcd (`runtime/cdrom.rs`):
comandos primitivos, interrupciones de sincronización y de datos listos con sus
callbacks, y sectores entregados en tiempo real a 75 o 150 por segundo, con el
audio XA-ADPCM decodificado en la mezcla del chip de sonido.
