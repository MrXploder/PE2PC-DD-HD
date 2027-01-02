# Inventario de 32 bits · 1.3

Desde la raíz en macOS ARM64, con la instalación de 1.1.

```sh
export PATH="${PE2_TOOLCHAIN_DIR:-$PWD/toolchain/mac}/llvm/bin:$PATH"
out=.local-codex/fase13
python3.12 src/tools/audit_sources.py "$out"
python3.12 src/tools/audit_abi.py "$out/compile"
python3.12 -m unittest discover -s src/tools
```

Se usa el orden de `src/snapshot/units.json`, con índice desde cero. Se conservan los defines de cada unidad y las opciones de `probe_units.py`, sin silenciar avisos. En ARM64 se retiran las opciones de SSE, MMX y secciones de datos. Se genera el encabezado del port y se compila a objeto descartando la salida binaria. Los errores de C se registran para el inventario. El éxito del script indica que terminó el análisis, no que haya compilado cada unidad.

- `compile/units.json` contiene los recuentos por unidad y destino. Las categorías ausentes valen cero. `compile/diagnostics.json` agrupa mensajes idénticos con su ubicación, unidades y revisión. Un mismo encabezado puede generar avisos en cientos de unidades.
- `compile/layouts.json` agrupa pares de disposiciones del AST, incluidos los campos anidados y sus posiciones de bits. Se emparejan por nombre y orden de aparición dentro de cada unidad. Los anónimos incluyen ubicación. Se excluyen los registros internos de cadenas y argumentos variables del compilador. Una variante es un par de volcados distintos de los demás, no necesariamente un tipo único. Verificar manualmente homónimos y registros de unidades con errores antes de generar conversiones.
- `compile/raw/` conserva diagnósticos y volcados por índice y destino. Usar `--report-only` solo con las mismas entradas y volcados completos.
- `sources-files.tsv` identifica los archivos por SHA-256. `sources.tsv` indica línea, primera columna por categoría y revisión, con rutas relativas a `src/`. El barrido léxico incluye ramas inactivas, macros, encabezados, ensamblador, el port y Rust. Puede marcar multiplicaciones como punteros y declaraciones como operaciones con signo. No resuelve alias ni infiere tipos. Los candidatos requieren revisión antes de cambiar código.

## Casos para el piloto

| Lugar en src/ | Hallazgo y comprobación |
|---|---|
| port/include/pc/memory.h:35 | `pc_psx_ptr` usa la dirección como puntero. En 1.4 probar ida y vuelta, cero, espejos y límites. |
| port/src/gte.c:329 y libpress.c:303 | Se reducen direcciones a 32 bits para una clave y para restar un límite. En 1.4 probar direcciones con los mismos bits bajos y rechazar punteros externos. |
| decomp/include/main/tmd_types.h:48 | `TmdSource` pasa de 36 a 56 bytes por cinco punteros. En 1.5 conservar las cinco palabras originales y validar cada desplazamiento. |
| decomp/include/main/coord.h:55 | `GfxCoord` pasa de 80 a 120 bytes. Verificar los componentes `long` de las matrices y la alineación de 4 bytes. |
| decomp/include/main/task_types.h:321 | `TaskSpawnArg` pasa de 4 a 8 bytes y pierde la unión transparente. Probar argumentos con signo, sin signo y direcciones en la misma palabra. |
| port/include/psyq/libgs.h:34 | `GsOT_TAG` pasa de 8 a 4 bytes. Tras los 24 bits de `p`, `num` cambia del byte 4 al 3. Contrastar bytes con la referencia antes de decidir la representación. |
| port/src/dispatch.s:11, port/src/boot.c:34 y crates/pe2-host/src/runtime/mod.rs:33 | El salto relativo x86 y la conversión directa a función dependen del destino. En 1.6 probar resolución por imagen, pila, retorno y llamadas de cero a cuatro argumentos. |
| port/include/pc/thunks.h:14 | `PcThunk` combina dirección original y función nativa. Verificar tamaños y posiciones en ambos lados de la interfaz sin truncar la función. |

## Medición del 31 de diciembre de 2026

Clang 22.1.8 sobre 604 unidades y 566 fuentes distintas. Los totales incluyen cada inclusión de un encabezado.

| Destino | Unidades compiladas | Avisos | Errores |
|---|---:|---:|---:|
| i686 MSVC | 604 | 12.944 | 0 |
| ARM64 macOS | 4 | 28.161 | 66.540 |

En ARM64 hubo 14.541 avisos de puntero a entero, 6.279 reducciones de 64 a 32 bits, 65 firmas de función incompatibles y 5 declaraciones implícitas. Las cuatro unidades que compilaron corresponden a `main/main.c`, `main/gpuext.c`, `main/mem.c` y `debug/nmc_names/nmc_names.c` bajo `decomp/src/`.

Se compararon 1.951 variantes. Coincidieron 1.032 y cambiaron 919, una de ellas con diferencias en campos de bits. El barrido de 2.000 archivos produjo 228.027 candidatos, incluidas 378 líneas con `unsafe`. Estas cifras miden cobertura y repeticiones. No estiman el número de correcciones.

## Ventana de datos · 1.4

El piloto reserva 4 GiB alineados a 4 GiB. En macOS, `tools/window_macos.c` crea RAM de 2 MiB en KSEG0 y comparte sus páginas con KSEG1 y KUSEG desde cero. Las vistas son de lectura y escritura. La página del área temporal es independiente. Solo sus primeros 1.024 bytes son válidos.

Con todos los usuarios detenidos, activar la reserva ya mapeada con `pc_bind_window(base)`. Antes de liberar, descartar punteros y referencias y llamar a `pc_bind_window(0)`. La base permanece fija durante el uso. Una dirección por sí sola no distingue dos reservas sucesivas que reutilicen la misma base.

- `pc_ptr` y `pc_psx_ptr` traducen desplazamientos sin comprobar el acceso. El cero original apunta al inicio de KUSEG. En i686 se conserva la identidad.
- `pc_span` comprueba tamaño positivo, límites de una sola región y alineación. Si el argumento es opcional, cero devuelve nulo. La comprobación lógica evita depender de la granularidad de página.
- `pc_addr` conserva los bits del espejo tras comprobar la ventana. El nulo nativo se codifica como cero. C informa archivo y línea y aborta ante un puntero externo. `pc_try_addr` permite rechazarlo sin abortar. Rust usa esta variante y devuelve `None`.
- El módulo `runtime/memory.rs` comparte la implementación C de 64 bits. La conversión no concede propiedad ni prolonga la vida de un puntero. Para punteros a funciones se requiere la resolución de 1.6.

Repetir `./build.sh --pilot` en release y con `--profile debug`. Cada ejecución compara palabras de dos bases distintas mediante escrituras de C y Rust. Las lecturas cruzadas usan los tres espejos, incluidos el primer y el último bloque de cuatro bytes.

## Funciones y estáticos · 1.5.3

`addr32` recibe `--object <objeto>` (para elegir entre locales del mismo nombre) y los TSV de `snapshot/symbols/` con `--symbols`, primero el de la imagen y después el de `main`. La resolución de un nombre sigue `ImageSymbols.lookup` de `pclink.py`: sin absolutos si hay definidos, sin locales de otra unidad, preferencia por la de la unidad y luego por el único global; un nombre ambiguo cuenta como no encontrado.

- **Punteros a función.** Todo tipo puntero a función pasa a `uint32_t` y su valor es la dirección PSX. `f` o `&f` usados como valor se sustituyen por la constante de esa dirección en la imagen; sin símbolo PSX la generación se detiene. Una conversión entre puntero a función y puntero a datos también detiene.
- **Llamadas indirectas.** `E(args)` pasa a `pc_call_<firma>(E, args)`. La firma es el retorno seguido de cada argumento, separados por `_`. Clases: `v` (solo retorno), `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64` (con o sin signo), `f`, `d`, `p` (puntero a datos nativo, `void*`). Un puntero a función se pasa como `u32`. Los tamaños son los de i686, así que `long` es `i32`. Detienen las llamadas sin prototipo, variádicas, con structs o uniones por valor, o con otro número de argumentos que el prototipo. `pc_calls.h`, en la salida de cada unidad, define las funciones en línea `ret pc_call_<firma>(uint32_t fn, ...)` que usa.
- **Globales y estáticos.** Con símbolo PSX, cada referencia pasa a `(*(__typeof__(x)*)pc_ptr(0xADDRu))`; `&x` o el decaimiento de un arreglo guardados en memoria del programa se reducen a la constante. Las definiciones pasan a `extern` sin inicializador y las estáticas pierden el inicializador, porque los datos vienen del disco. Sin símbolo quedan nativos.
- **Direcciones nativas guardadas.** Detienen la generación el resultado de `pc_cap_translate`, `pc_text_translate`, `pc_text_for_face` y `pc_options_*`, la dirección de un global sin símbolo PSX y la de una cadena literal, cuando se guardan en un campo, global, elemento o destino de puntero. Las cadenas literales usadas como argumento se dejan nativas: copiarlas a la ventana (regla 8) queda para la integración del arranque (1.10).

## Disposición y correcciones manuales · 1.5.4

`build_game.py --addr32 --layouts` compara por unidad el volcado `-fdump-record-layouts` del original i686 con el generado ARM64. La única excepción es `GsOT_TAG`: los campos de bits de MSVC le dan 8 bytes en i686 y ARM64 le da 4, que es la disposición de la consola. El port usa su propia tabla de palabras `uint32_t` en `port/src/libgpu.c` y no recorre `GsOT_TAG` por índice.

La compilación ARM64 trata como errores `int-conversion`, `incompatible-function-pointer-types` e `implicit-function-declaration`, para que una dirección que el reescritor no convirtió no compile en silencio.

Las macros que el reescritor no puede convertir se corrigen bajo `PC_PORT` y dejan el texto original en `#else`. En `main/scratch.h` el cursor del área temporal se guarda como palabra `u32` y se lee y escribe con `pc_ptr` y `pc_addr`. `SCRATCH_STACK_CURSOR` sigue siendo el lvalue original porque unos 173 sitios lo asignan o toman su dirección; `tmd.c` usa `SCRATCH_STACK_GET_CURSOR` y `SCRATCH_STACK_SET_CURSOR`. El resto de usos queda para 1.9.

## Reescritor y piloto de `TmdSource` · 1.5

Desde `src/` en macOS ARM64, con la toolchain de `toolchain/mac` en el `PATH`:

```sh
python3.12 tools/build_game.py --target aarch64-apple-darwin --addr32 --layouts --filter main/tmd
python3.12 tools/build_game.py --target aarch64-apple-darwin --addr32 --measure
python3.12 -m unittest discover -s tools
```

`tools/addr32/` se compila con LibTooling del LLVM 22.1.8 de la toolchain en `build/aarch64-apple-darwin/tools/addr32`. Analiza cada unidad como i686, escribe sus fuentes y encabezados convertidos en `build/addr32/aarch64-apple-darwin/<imagen>/<objeto>/` y los compila para ARM64 en `build/aarch64-apple-darwin/<perfil>/obj/`. `--measure` escribe y compila aunque haya detenciones; `--layouts` compara la disposición con i686. Dos generaciones dan los mismos bytes.

`./build.sh --pilot` genera `main/tmd` del perfil elegido, lo enlaza con `tools/pilot_tmd.c` y ejecuta un `TmdSource` sintético de tres partes en las dos ventanas. `tmdCreateModel` copia la pose de cada hueso, enlaza los padres con direcciones originales, deja `lightMtx`, `colorMtx` y `source` en sus direcciones PSX y llama a `pc_model_created` con la dirección del objeto. `tmdAllocPrimitiveBuffer` lee después `bufferHalfBytes`, reserva el búfer y restituye el cursor del área temporal. `mods/tmd_source.rs` lee los desplazamientos 0x0C, 0x10, 0x14 y 0x1C para `models.rs` y para el piloto, y el esqueleto que lee coincide con el que copió C. Las palabras originales coinciden entre ventanas. Las funciones que el caso no debe alcanzar abortan con su nombre.

Medición sobre las 604 unidades, 617 pares de unidad e imagen, tras corregir `scratch.h`: 156 pares generados y 461 detenidos. Casi todas las detenciones vienen de macros. En número de líneas detenidas dominan la familia `SCRATCH_STACK_CURSOR` (unas 6.100), `setaddr` (284), `PSX_GTE_SET_MATRIX` (140), `gte_SetTransMatrix` (100), `TASK_MESSAGE_DISPATCH_POINTER` (54) y `ARRAY_SIZE` (44). Fuera de las macros quedan 10 structs anónimos definidos en la declaración, 10 direcciones nativas guardadas en `main/pc/menu.c`, 5 funciones sin símbolo PSX usadas como valor, 4 declaraciones implícitas, 2 llamadas indirectas variádicas y 1 sin prototipo. Es el trabajo de 1.9.

El `size_t` del programa sigue siendo el de 32 bits de `port/include/psyq`. Una función nativa que lo implemente o lo reciba debe declarar el parámetro como `uint32_t`: en ARM64 los 32 bits altos de un argumento de 32 bits no están definidos.

## Llamadas nativas · 1.6

En 64 bits, `port/src/calls.c` mantiene fuera de la RAM una entrada por palabra de KSEG0. Cada entrada apunta a un `PcThunk` de la imagen activa con dirección, función nativa y firma. Las tablas de imagen deben permanecer vivas mientras estén instaladas. El reescritor conserva las llamadas directas y genera para cada firma indirecta un adaptador que comprueba la firma antes de invocar el destino. Una dirección ausente o incompatible detiene la llamada con diagnóstico. Desde Rust, `runtime/calls.rs` pasa las palabras a la misma tabla. Se admiten `v`, `v_p`, `i32_p`, `u32_u32` y `v_u8_p`. El puente traduce los argumentos de datos en la ventana activa.

En el piloto no se enlaza `dispatch.s`. Las escrituras de saltos de `boot.c` quedan para i686. En 64 bits, `images.c` vuelve a comprobar el contenido aunque coincida la cabecera y retira los destinos de la imagen anterior si deja de coincidir. Se conserva la máscara de cinco bytes de las huellas originales. El coste de comprobar imágenes completas en cada barrido aún no se ha medido con el programa.

`./build.sh --pilot` convierte `tools/pilot_queue.c` y comprueba el tamaño de 20 bytes. El piloto usa dos imágenes identificadas por `pclink.py` con una función en 0x8017D5D0. Los bytes de ambas imágenes, sus huellas y los cuerpos de prueba son sintéticos. El sondeo devuelve 0 y después −7. Se comprueban el orden de finalización y cancelación, los campos opcionales nulos, la dirección del argumento, la firma incorrecta, la carga parcial y el retorno 42 al cambiar de imagen sin cambiar la dirección guardada. La generación de tablas para todas las unidades corresponde a 1.9 y la integración del arranque a 1.10.

## Entrega cooperativa · 1.7

En 64 bits, `runtime/cooperative.rs` usa el mismo orden que `irq.rs` de i686. La cola asigna una secuencia al insertar bajo el bloqueo y se ordena por vencimiento y luego por secuencia. Solo entrega el hilo que ejecutó `irq::start`. Retira un evento y libera la cola antes de entrar al manejador, que puede programar el siguiente. Se guardan y restauran los 64 registros GTE. No se permite otra entrega durante el manejador.

La pausa detiene el hilo en un punto seguro hasta que se reanuda. La máscara de la sección crítica y las protecciones del runtime difieren la entrega. En una espera explícita se sueltan temporalmente las protecciones, se atiende la cola y se recupera la profundidad anterior. Un evento anterior al próximo vencimiento despierta el hilo. Los sondeos de VSync, CdSync y CdReady consultan la cola antes de adquirir la protección. Las esperas de `libpress.c` mediante `pc_console_cpu_time` usan el mismo mecanismo con su propio plazo. El recorrido de paquetes de GPU conserva su protección mientras mantiene el estado del dispositivo. Queda por medir cuánto se difiere la entrega en ese recorrido con el host completo.

### Puntos seguros

`build_game.py --addr32` emite bitcode antes de las optimizaciones, ejecuta `addr32 --interrupts` y compila el resultado con el perfil solicitado. Junto a cada objeto quedan `.bc` y `.irq.bc`. En cada función definida, `tools/addr32/interrupts.cpp` inserta una llamada externa a `pc_irq_poll` en la entrada y al comienzo de cada bloque destino de una arista hacia el mismo bloque o uno anterior. Una vuelta de cualquier ciclo del grafo pasa por al menos una de esas aristas. El destino puede tener otras entradas. La llamada opaca precede a la relectura de la condición. Se verifica el módulo antes de escribirlo. El código del port y el propio despachador quedan fuera del paso.

### Reinicio y tiempos

`./build.sh --pilot` extrae para la prueba las funciones de espera, cancelación, desvanecimiento, interpolación y parada desde `boot.c`, `cdaudio.c` y `sndbank.c` de `decomp/src/main/`. Usa los tipos de progreso y rampa originales y simula el dispositivo de audio y las voces. El temporizador comparte con VSync el intervalo de 16.683.350 ns y la resincronización al perder un intervalo. Se comprueban los estados de `port/tests/stream_cases.py` para audio detenido y desvanecimiento. El primero retorna sin refrescos. En el segundo se comprueba el estado 1 durante 32 refrescos, 2 en el siguiente y 4 en el último, con volumen decreciente, una parada y dos liberaciones.

El piloto comprueba también la entrada, el salto atrás con `goto`, la espera vacía sobre memoria sin `volatile`, la pausa, la máscara, las protecciones anidadas, el orden, la ausencia de reentrada, los registros GTE y la entrega durante una espera por ciclos. Cada proceso tiene un límite de 15 segundos. La mediana y el máximo de los 34 retrasos se miden en nanosegundos al entrar al manejador. No representan el coste de una sesión con vídeo, lectura y audio reales.

## Lectura integrada · 1.8

El piloto enlaza `runtime/cdrom.rs` con dos sectores sintéticos. El callback en 0x801F0030 recibe ocho bytes dentro de la ventana. El piloto reserva 0x801F0040 para ellos mediante `bind_result`. La asignación definitiva del host corresponde a 1.10. Se comprueban los datos por KSEG1 tras cada transferencia y el destino de 0x801F0014 antes y después de cada cambio. La función inicial suma uno. Tras el primer sector no hay destino y tras el segundo la nueva función resta uno. La llamada indirecta pasa por el C convertido. Se rechazan un búfer fuera de rango y una firma incorrecta. Corromper la cabecera o la cola retira el destino.

Tras `./build.sh --pilot`, ejecutar `src/target/aarch64-apple-darwin/release/pilot ruta-nueva.jsonl` para exportar el caso `irq`. Se exige igualdad entre ventanas. En i686 se normalizan los bytes 20 a 24 del módulo antes de verificar la memoria lógica. Comparar los registros con `src/tools/compare_cases.py` según [SYNC.md](../../../SYNC.md).

## Inventario por imagen · 1.9 en curso

Desde `src/`, con la toolchain ARM64 activada o instalada en la ubicación predeterminada:

```sh
python3.12 tools/gen_units.py
python3.12 tools/probe_units.py --addr32 --image main
python3.12 tools/probe_units.py --addr32
```

Cada invocación devuelve error si se detiene la generación, falla la compilación, difiere la disposición de los campos o falta una función estática esperada. El informe queda en `build/aarch64-apple-darwin/release/addr32-report.json`. Con `--image` o `--filter` se escribe `addr32-selection.json` para conservar la medición completa. Los tiempos de compilación por imagen suman los de sus unidades. Se ejecutan en paralelo, por lo que la suma no equivale al tiempo de pared. Este último cubre la generación, compilación y comparación de estructuras, sin la lectura posterior de símbolos.

El conversor registra las firmas de las definiciones de cada unidad en `signatures.tsv` antes de transformar los tipos. La firma vacía señala un tipo no representable en la tabla actual. Se conserva la función estática tomando su dirección en un archivo C auxiliar. El inventario cruza las definiciones con los símbolos de texto observados en el objeto y compara el resumen de direcciones con `snapshot/images.tsv`. Una coincidencia acredita el conjunto de direcciones, sin validar las firmas ni el enlace.

La sección `unresolved` contiene las referencias externas de los objetos compilados, descontando las definiciones de su propia imagen y de la residente presentes en la misma ejecución. Incluye dependencias del host y del sistema. Las imágenes detenidas pueden dejar referencias pendientes. No se usan objetos conservados de ejecuciones anteriores para completar el informe. Las tablas definitivas requieren firmas válidas, direcciones únicas y la huella prevista.

Las tablas por imagen solo se generan en la ejecución completa, sin `--image` ni `--filter`. Se contrasta el inventario con todos los pares de `units.json`. Se rechazan los pares que falten, estén duplicados o no estén previstos, así como los que no hayan compilado o tengan disposiciones o funciones estáticas sin comprobar o distintas. También se rechazan los nombres que no sean identificadores, las direcciones repetidas, desalineadas o fuera de la imagen, las firmas ajenas a los tipos de la llamada indirecta y cualquier imagen de `snapshot/images.tsv` sin pares o cuyo resumen de direcciones no coincida, incluidas las tablas vacías. Basta un defecto para no publicar ninguna tabla. Los defectos quedan por imagen en `table_defects`. Sin defectos, `build/aarch64-apple-darwin/<perfil>/link/` contiene `thunks.c`, con la firma de cada cuerpo, e `images.tsv`. Cada ejecución borra esa carpeta antes de validar, para no conservar tablas de una ejecución anterior.

## Reserva del port · 1.9

Las funciones y los datos propios del port no tienen dirección PSX. Cuando el programa guarda una función del port como valor, o la dirección de un dato del port, en 64 bits necesitan una dirección fija. La región solo existe en 64 bits y queda fuera de la RAM y de sus espejos de 8 MiB. Los enlaces de 24 bits de la lista de primitivas la alcanzan.

| Rango | Uso |
|---|---|
| 0x80800000–0x8080FFFF | Claves de funciones del port en la tabla de llamadas. No ocupan memoria |
| 0x80810000–0x80FFFFFF | Datos del port, mapeados en la ventana y aceptados por `pc_span` |

`src/port/reserved.tsv` asigna cada dirección. Sus columnas son nombre, dirección, marcas (`f` función, `l` local), archivo e imagen, con el formato de `snapshot/symbols/`. `build_game.py` la pasa al reescritor con `--port-symbols`, como última tabla. Un nombre solo se resuelve en ella si ninguna tabla PSX lo conoce.

- **Funciones.** Usadas como valor, pasan a su constante. Sus firmas se registran en `signatures.tsv`. Las estáticas se conservan con `pc_keep.c`, porque tras la conversión solo se usan como constante.
- **Datos.** Las referencias se reescriben como las de un global PSX. La definición pasa a `extern T x;` más un respaldo nativo `T pc_port_init_XXXXXXXX`, que conserva el inicializador ya convertido. `port_data.tsv` registra nombre, dirección y tamaño. Un grupo de declaradores que mezcle datos del port con otras variables detiene la generación.
- **Tablas.** `validate_tables` exige que cada entrada reservada aparezca una sola vez, en su imagen y su objeto, con firma válida. Los datos deben estar alineados a 4 y no solaparse. Las claves del port no entran en la huella de su imagen. `thunks.c` define `pc_port` con las claves y los respaldos.
- **Runtime.** `pc_install_port(&pc_port)` valida todas las entradas antes de modificar nada. Después instala las claves, que `pc_clear_thunks` no borra, y copia los respaldos a la ventana activa. Debe llamarse tras cada enlace de ventana.

Con `PC_ADDR32`, `pc_cap_translate` y `pc_options_category` pasan a `pc_window_cap_translate` y `pc_window_options_category`, que deben devolver memoria de la ventana. `pcMenuTexts` devuelve direcciones `uint32_t`. Ambas cosas quedan para la integración del host en 1.10. Un dato del port sin reserva que el programa guarde aborta en `pc_addr` con archivo y línea.
