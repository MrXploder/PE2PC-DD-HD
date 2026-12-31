> Rutas relativas a `src/decomp/`.

# Convenciones de nombres

El código aún tiene marcadores basados en direcciones (`func_800xxxxx`, `D_800xxxxx`, `field_XX`). Conviene reemplazarlos por nombres descriptivos en cuanto el rol del símbolo esté claro.

El rol de un campo se registra en su declaración, en el header que posee el tipo. No hay un catálogo aparte: una segunda copia del significado solo envejece, y una copia vieja es peor que ninguna porque parece establecida.

## Esquema

Funciones y datos son **lowerCamelCase, un solo identificador, sin separadores**, y empiezan con el subsistema o paquete dueño del símbolo. El dueño se elige por la implementación, la interfaz y los consumidores, no por el prefijo antiguo. Los nombres con enlace externo deben ser inequívocos entre sus consumidores; las instancias `static` de código fuente compartido incluido pueden reutilizar los nombres del subsistema.

| Marca | Significa | Ejemplo |
|---|---|---|
| ninguna | una función | `fsLoadFile` |
| `g` inicial | un global, público o no | `gFsFileTable` |
| `_` inicial | privado a su unidad de traducción | `_fsReadSector`, `_gSectorCache` |
| PascalCase | un tipo | `FsCdfFile`, privado `_SectorCache` |

Un símbolo privado es el nombre que tendría si fuera público, con `_` antepuesto: una sola regla para todos los tipos de símbolo.

El estándar de C reserva el guion bajo inicial (en ámbito de archivo antes de minúscula; en cualquier ámbito antes de mayúscula, que es el caso de un tipo privado). Nada en esta toolchain lo hace cumplir y la biblioteca Psy-Q ya trae `_SpuInit`, `_spu_init` y `_padStartCom`. Los nombres propios llevan prefijo de módulo o una palabra de rol distinta, así que no chocan con los de la biblioteca.

| Tipo | Patrón | Ejemplos |
|---|---|---|
| Función de módulo | `moduleVerbNoun` | `fsLoadFile`, `cdCmdEnqueue`, `bootLoadInitialFile` |
| Función de overlay | `packageVerbNoun` | `gunbladeFireRound`, `pyrokinesisSpawnFlame` |
| Implementación compartida incluida | `subsystemVerbNoun`, con `_` en las instancias `static` | `_actorContactApplyGridPushback`, `_planarReflectionDraw` |
| Dato global | `gModuleName` | `gFsFileTable`, `gPlayerStatus` |
| Función privada | `_moduleVerbNoun` | `_fsReadSector` |
| Dato privado | `_gModuleName` | `_gSectorCache` |
| Tipos | nombre de rol en PascalCase | `CdCmdQueue`, `TaskDesc`, `PlayerStatus` |
| Miembros conocidos | rol en camelCase | `writeIdx`, `hp`, `hpMax` |
| Miembros desconocidos | `field_XX` / `unknown_XX` | se mantienen hasta probar el rol |
| Símbolos sin nombre | `func_<package>_<VRAM>`, `D_<VRAM>` | generados; solo hasta entender el símbolo |

Elegir el dueño antes de componer el nombre:

- **Código residente (`main`) y de `gameplay`**: usar el subsistema dueño de la guía de abajo (`fs`, `cap`, `inventory`, `actorRender`, `worldCollision`). `gameplay` es un conjunto de subsistemas, no un módulo de nombres: no convertir `Gp_*` mecánicamente en `gp*` ni en un `gameplay*` genérico, ni conservar `Gp` en un tipo por su historia. Vale igual para globales y tipos (`gCap...`, `Cap...`, `Inventory...`, con `_` para lo local a la unidad). Un tipo descriptivo como `PlayerStatus` no necesita dueño delante. Las grafías `gp...` existentes requieren revisión de dueño.
- **Código específico de un paquete de overlay**: la clave del manifiesto en camelCase: `mine_mesa` pasa a `mineMesa…`, `shelter_1f_bulwark` a `shelter1fBulwark…`. No abreviar claves (quitar una palabra inicial puede provocar colisiones). Aplica a rutinas de sala, actor, arma y otras propias de un paquete, no a todo subsistema implementado en el overlay `gameplay`.
- **Actores**: una vez identificado, el overlay de un actor se nombra por lo que es, y ese nombre es su clave de manifiesto y su prefijo: `police_officers` pasa a `policeOfficers…`. Un actor general toma su tipo (`desert_chaser`); la variante local de un escenario dice dónde actúa (`water_tower_desert_chaser`); un actor único de un escenario no necesita más (`police_officers`). El id de disco sigue siendo el `id` de la entrada. Una fuente compilada para varios paquetes o slots conserva un nombre; los paquetes indican el slot o el lugar. Mientras los paquetes no estén identificados, el nombre es el id del actor: `actor00300UpdateTransform`. Un mismo cuerpo sirve a los varios slots de RAM del actor, así que su identidad es el id, no una dirección de carga.
- **Fuente compartida incluida**: la identidad del subsistema compartido (`actorContact`, `capCaption`, `planarReflection`, `roomEffect`, `shop`, `telephone`, `water`). Las instancias `static` conservan `_`; un wrapper de overlay con enlace externo usa el prefijo de su paquete. Wrapper e implementación incluida tienen dueños distintos. No renombrar el código compartido según el primer portador leído ni añadir un componente genérico `Shared` solo por reutilización.
  - Cuando otra imagen referencia la copia compilada de un paquete (la tabla de tareas de `gameplay` apuntando a una tarea de efecto de una sala), esa copia es una exportación del paquete y lleva su prefijo antes de la identidad compartida: `shelterB2PodBottomEffectSpriteRiseTask`. El portador enlaza el nombre compartido a ella antes de incluir el header de la biblioteca (`#define EFFECT_SPRITE_RISE_TASK shelterB2PodBottomEffectSpriteRiseTask`), de modo que la definición y cada referencia llevan un nombre único en el proyecto y el `owner=` de la referencia (ver `tools/check/check_symbols.py`) se puede comprobar por nombre. Una copia que nada fuera del paquete referencia conserva el nombre compartido simple.
  - Los paquetes en que se compila una misma fuente son el mismo caso: la tabla de armas de `gameplay` se indexa por arma, cada índice es un paquete, y cada paquete exporta su handler con nombre propio (`m4a1P1AttackState` junto a `m4a1AttackState`). La fuente define el handler una vez con un nombre ordinario; los nombres de los otros paquetes son alias, declarados en sus slots del manifiesto de overlays (`aliases = { definition = "public name" }`) y emitidos por la línea `PACKAGE_ALIASES` que cierra la fuente, como sentencias `DEFINE_ALIAS`. Ambos nombres se renombran como cualquier símbolo: `rename_item.py --sidecars` reescribe el manifiesto junto con los mapas de símbolos.

Una unidad de traducción o un header puede contener varios subsistemas, y un subsistema puede abarcar varias unidades. Por ejemplo, un handler de efecto en `player_actor.c` sigue perteneciendo al subsistema de efectos. Una función exportada a otros overlays conserva el prefijo de su dueño; sus llamadores no pasan a ser dueños. Si la guía no tiene un subsistema probado, establecer su interfaz y responsabilidad, añadir una entrada descriptiva y comprobar colisiones de nombres. Dejar explícitos los roles no probados en vez de inventar un espacio de nombres desde una dirección, un prefijo viejo o una agrupación temporal de archivos.

Los marcadores generados conservan la forma `func_<package>_<VRAM>`: las herramientas parsean esa forma para reconocer un alias promovido, de modo que solo los nombres asignados a mano siguen la convención.

### Macros

Las macros del proyecto también se nombran: constantes, helpers tipo función, alias/accesores y enlaces de configuración de fuente compartida. Se usa **UPPER_SNAKE_CASE**. Cuando conviene un prefijo, se escribe completo el subsistema o paquete dueño: `INVENTORY_`, `WORLD_COLLISION_`, `ROOM_VISUAL_EFFECTS_`, `FILE_SYSTEM_`; no se reutilizan prefijos C abreviados como `GP_`, `INV_`, `FX_` o `FS_`, ni un prefijo genérico de `gameplay`. Los helpers genéricos (`ARRAY_SIZE`, `OFFSET_OF`, `PARENT_OF` de `common.h`) no necesitan prefijo. **Las macros GTE son la excepción**: conservan la grafía estilo PsyQ (`gte_RotTransLV`), incluidos los wrappers del proyecto que siguen esa interfaz. Los parámetros de macro pueden usar camelCase local.

Las macros no llevan `g` ni `_` y no tienen enlace C. Sus definiciones van en el ámbito más estrecho (fuente, header privado o público) que cubra a sus consumidores, incluidos los portadores de fuente compartida. Revisar juntas todas las definiciones condicionales y los `#undef`. Documentar junto a la definición propósito, unidades, requisitos de argumentos, identificadores capturados, evaluación repetida y otras restricciones no obvias; en los enlaces de configuración, el valor/tipo requerido y las instancias que lo proveen.

Antes de simplificar una macro o reemplazarla por un enum, constante tipada o función inline hay que revisar paréntesis, signo, anchos, efectos secundarios, control de flujo y stringification/token pasting. Ser macro no es motivo para reemplazarla. Las macros del SDK, los include guards y la infraestructura de compilador/ensamblador quedan fuera de la revisión de nombres; los wrappers GTE del proyecto siguen siendo elegibles sin renombrar a mayúsculas.

### Tipos

Un struct lleva tag solo cuando C lo exige: cuando se refiere a sí mismo o cuando otra cosa lo refiere como `struct _Tag`. En el resto, el typedef va solo; así, un tag presente indica uno de esos dos usos.

```c
typedef struct ListNode {         /* self-referential: tag required */
    struct ListNode *next;
} ListNode;

typedef struct {                   /* plain value type: no tag */
    s16 x, y, z, yaw;
} PlayerPos;

typedef struct _SectorCache {      /* private, and self-referential */
    struct _SectorCache *next;
} _SectorCache;
```

Un tipo privado se marca con `_` inicial como cualquier otro símbolo privado. Si además necesita tag, tag y typedef comparten grafía (los tags viven en su propio espacio de nombres).

### Público y privado

Cada función, global y tipo va según sus consumidores reales:

- **Una unidad de traducción**: declaraciones y tipos en el prólogo de ese `.c`, nunca en un header.
- **Varias unidades dentro de un overlay**: header privado de módulo junto a la fuente, como `src/gameplay/attachments.h`.
- **Varios overlays, o el ejecutable residente y un overlay**: header público del módulo bajo `include/`, como `include/gameplay/attachments.h`. Los headers públicos no incluyen headers privados del directorio de fuentes.

Contar definiciones y usos reales, incluidos callbacks, helpers inline y tipos requeridos por firmas compartidas. Incluir un header paraguas viejo no hace consumidor de todo lo que declara. Los alias de importación entre imágenes cuentan como compartidos aunque solo una unidad use esa grafía. Los consumidores incluyen el header canónico en vez de copiar declaraciones.

Las declaraciones compartidas se agrupan por subsistema: unidades relacionadas pueden compartir un header, que no tiene que reflejar cada nombre de fuente. Mantener separadas las interfaces públicas y privadas, y mantener headers de tipos aparte donde lo exija el orden de declaración del BSS (ver más abajo).

Los símbolos locales a una unidad llevan `_` y son `static` mientras el build PSX siga idéntico. Un símbolo privado de overlay compartido entre unidades sigue necesitando enlace externo.

Dos cosas deciden esto, y solo una se ve desde C:

- Una función sin llamadores fuera de su `.c` puede seguir alcanzándose desde **ensamblador** (una entrada de tabla de despacho o un `jal` en un cuerpo aún no portado a C). Comprobar con `find_references.py --asm` antes de privatizar; aproximadamente dos tercios de las funciones que parecen privadas desde C se usan así.
- `static` es más seguro de lo que parece: el riesgo habitual es que el compilador inlinee un cuerpo al saber que es local, pero este build usa `-O2` sin `-finline-functions` (que en esta generación del compilador solo viene con `-O3`). Aun así puede afectar la asignación de registros al ver todos los sitios de llamada, así que se añade de a un subsistema y se verifica el checksum.

### Nombres locales a un archivo

Un prefijo nombra un dueño donde el nombre se ve fuera de su ámbito. Funciones y datos son símbolos (los mapas de símbolos y las herramientas identifican un overlay por el nombre de una función), así que un `static` conserva su prefijo de paquete o subsistema y su marca `_`. Todo lo que declare un header público o el `config.h` de una sala también conserva su prefijo.

Los nombres que nada fuera de un `.c` puede ver no llevan prefijo:

| Tipo | Nombre | Ejemplo (una sala) |
|---|---|---|
| función estática | con prefijo, `_` | `_akropolisPlazaTraversalTask` |
| dato estático | con prefijo, `_g` | `_gAkropolisPlazaTraversalCameraSamples` |
| tipo en un `.c` | `_` y su rol | `_TraversalWork` |
| constante en un `.c` | su rol | `EDGE_WALK` |
| constante dentro de una función | su rol en esa función | `WAIT_OFFICERS_SCRIPT` |
| `config.h`, header público | con prefijo | `AKROPOLIS_PLAZA_MOVIE_OPENING` |

Una constante local no lleva `_`: guion bajo y mayúscula es la grafía que compiladores y headers de Sony usan para sus propios nombres. Un choque con un nombre incluido falla al compilar, no cambia el significado. Un fragmento compartido (`.inc.c`) se pega en el archivo de su portador y comparte su ámbito: los fragmentos conservan el prefijo de su subsistema en todo.

### Disposición de fuentes

Una carpeta de fuentes es un overlay: las varias unidades de una sala comparten carpeta porque se enlazan en una imagen. Un overlay de una sola unidad puede ser un archivo suelto junto a otros: el overlay de escenario es `src/stages/<stage>/stage.c` y sus páginas de mapa `src/stages/<stage>/map/<page>.c`. El contenido de un escenario vive bajo él: `src/stages/<stage>/rooms/<room>/` y `src/stages/<stage>/actors/<actor>/` para actores que solo ese escenario carga (sus paquetes están en la carpeta de disco de una sala). Los actores generales reflejan sus familias de assets: `src/enemies/<kind>/`, `src/encounters/<pair>/`, `src/characters/<character>/`, p. ej. `enemies/stranger/lesser` en `src/enemies/stranger/lesser/`. Los headers públicos reflejan las fuentes (`include/stages/akropolis/stage.h`, `include/stages/akropolis/map.h`, `include/stages/akropolis/rooms/plaza.h`, `include/stages/akropolis/actors/police_officers.h`); la API de actores del motor queda en `include/actors/`. La familia de manifiesto `actors` es una familia de slots de carga, no una carpeta: el `src` de cada entrada dice dónde vive su fuente. Las bibliotecas compartidas que portan varios overlays quedan en `src/shared/`.

### Disposición de archivo

Incluir solo los headers cuyas declaraciones, tipos o macros usa el archivo, más los prerrequisitos del SDK. Una fuente empieza con el header público o privado que declara la interfaz que implementa, una línea en blanco, el bloque de includes Psy-Q, otra línea en blanco y los bloques de includes de overlays (cada overlay en su grupo, el actual primero). Los helpers comunes del decomp (`common.h`, `types.h`, `gte.h`), si hacen falta, tienen su propio bloque entre Psy-Q y los overlays. Los headers usan la misma agrupación sin el include inicial de implementación. Los prerrequisitos del SDK van antes de los headers del SDK que los necesitan.

No conservar `common.h` como preámbulo estándar: se incluye por sus macros; si solo hacen falta los typedefs primitivos, `types.h`. Los headers deben compilar de forma independiente, incluidas las dependencias de sus macros públicas.

Una unidad de traducción tiene dos mitades. La primera: includes, definiciones de tipos, declaraciones adelantadas y los globales que puedan vivir ahí con seguridad. La segunda: solo definiciones de funciones.

La división es presentacional para tipos y declaraciones, que el compilador puede ver en cualquier orden. **No** es libre para las definiciones:

- **El BSS sigue el orden de primera declaración en este compilador.** Si incluir primero un header de API cambia el orden del BSS, mantener las definiciones BSS existentes en orden de dirección en el prólogo, tras las declaraciones de tipos necesarias y antes de los headers de API afectados (excepción a la disposición de includes). Elegir un header de implementación seguro primero cuando exista. No cambiar tamaños de objetos, añadir padding ni modificar la alineación del build para arreglar un desajuste de orden de headers.
- **El orden de funciones es el orden de direcciones.** `.text` se emite en orden de definición, así que las funciones conservan su secuencia. La segunda mitad sirve para reunirlas, no para ordenarlas.
- **Algunos globales no se pueden mover.** `.rodata` también se emite en orden de definición, así que un global con posición crítica debe quedar entre las funciones donde está. El caso claro es un padding de alineación insertado para que una jump table generada por el compilador caiga en la dirección correcta; subirlo al inicio del archivo rompe el checksum.

En resumen: tipos y declaraciones se suben libremente, un global solo si nada depende de dónde caen sus bytes, y nunca se reordenan definiciones de funciones.

## Nombres por slot de tabla

Algunos callbacks solo se distinguen por el slot de tabla que los despacha; el slot es el identificador propio del programa, así que va en el nombre en vez de una descripción visual inventada:

| Familia | Patrón | Despachado por |
|---|---|---|
| Tareas de efecto de `gameplay` | `effect<Kind>Task<ID>` (`effectSpriteTask34`) | `taskSpawn(6, ID, …)` vía la tabla `TaskDesc` del banco 6 `gEffectTaskDescriptors`; `effectSpawn(0x6xxxx, …)` pasa el mismo ID. `Kind` describe la primitiva o el rol: `Sprite`, `Line`, `Tile`, `Poly`, `Model`, `Attach` o `Control`. |
| Estados del actor jugador | `playerActor<Mode>State<N>` (`playerActorNormalState5`) | `GameActor.state` indexa `_gPlayerActorNormalStateHandlers` en el modo 0 (`_playerActorTickNormal`) y `_gPlayerActorScriptedStateHandlers` en el modo 2; `mode` elige el modo mediante `_gPlayerActorModeHandlers`, que también tiene un modo 1 (`_playerActorTickDamage`). `_gPlayerActorWorkStateHandlers` es un despachador aparte de cuatro entradas para `Task::state`, no un modo. |

Un handler compartido por varios slots toma un nombre de comportamiento (`effectThrownModelTask` cubre los slots 0x36/0x66/0x67/0x68/0x91 del banco 6).

Los nombres de la evidencia de despacho identifican el código actual, no son prefijos objetivo; aplicar la marca `_` privada al patrón objetivo cuando corresponda.

## Guía de dueños por subsistema

Son prefijos objetivo y puntos de partida para encontrar la interfaz de cada subsistema. Las columnas de fuente y header son ayudas de navegación, no exigen que todo un archivo lleve un solo prefijo: el dueño se confirma por el rol y los consumidores del símbolo. Unidades relacionadas pueden compartir subsistema sin repetir el nombre de archivo. La guía no establece los límites originales de bibliotecas o unidades ni obliga a dividir o mover código.

Los headers bajo `include/` son públicos; los de `src/` son privados de su overlay o de su implementación incluida. Que un header figure aquí no autoriza a mover a él una declaración local de una unidad. Los headers solo de tipos se quedan donde lo exija el orden de declaración.

### Ejecutable residente

Los helpers de memoria de plataforma de `include/decomp/common.h` describen regiones fijas de hardware PlayStation y usan el prefijo completo `PLAYSTATION_`; dan direcciones de bytes, no asignación ni propiedad. El scratch stack de `include/main/scratch.h` administra bloques temporales en esa región: su cursor, reserva/liberación de bloques y constantes de offset usan `SCRATCH_STACK_`; los escritores inline del cursor usan `scratchStack`, con `_` para la instancia `static` de cada unidad.

Las fuentes de esta tabla son relativas a `src/main/`. Varios prefijos en una fila son responsabilidades distintas del mismo grupo de fuentes.

| Prefijo | Responsabilidad | Fuentes | Headers |
|---|---|---|---|
| `fs`, `cdCmd`, `cdSync`, `cdVol` | Sistema de archivos, pedidos CD en cola, recuperación de la unidad, volumen de CD | `fs.c`, `cdcmd.c`, `cdsync.c`, `cdvol.c` | `include/main/fs.h`, `include/main/fs_types.h`, `src/main/fs.h` |
| `boot`, `gameMain` | Inicialización y bucle principal | `main.c`, `boot.c`, `gamemain.c` | `src/main/boot.h`, `src/main/gamemain.h`, `include/main/gamemain.h` |
| `gameFlow`, `fade` | Flujo de sesión y fundidos de pantalla | `gameflow.c`, `bootload.c` | `include/main/gameflow.h`, `src/main/gameflow.h` |
| `playClock` | Reinicio del acumulador residente de tiempo de partida parcial tras cargar una partida (`gameplay` lo avanza) | `gameflow.c` | `src/main/session.h` |
| `gameDebug` | Controles de diagnóstico residentes, override/replay de entrada y estado de carga de sesión compartido con `gameplay` | `stage.c` (almacenamiento residente), `gamemain.c` (reset) | `include/main/game_debug.h`, `include/main/game_debug_types.h`, `include/gameplay/game_debug.h` (export de override de entrada) |
| `loadUi` | Presentación de carga y cambio de disco | `loadui.c` | `include/main/loadui.h` |
| `stage` | Tareas del modo escenario, transiciones de vista/archivos, su fundido gris y recursos gráficos protegidos, selección de música | `stage.c`, `stage_music.c` | `include/main/stage.h`, `include/main/stage_types.h`, `src/main/stage.h` |
| `display`, `gpu` | Presentación de frames, estado de pantalla y tablas de ordenamiento | `gamemain.c`, `displaymode.c`, `otutil.c` | `include/main/display.h`, `include/main/display_types.h`, `src/main/display.h` |
| `gfx` | Coordenadas, matrices, luces y slots de imagen | `gfxlight.c`, `gfxmtx.c`, `boot.c` | `include/main/gfx.h`, `include/main/gfx_types.h`, `include/main/coord.h`, `src/main/gfx.h` |
| `gpuExt` | Helpers de estado de la GPU | `gpuext.c` | `src/main/gpuext.h` |
| `mem` | Heaps principal y auxiliar, operaciones de memoria | `mem.c` | `include/main/mem.h`, `src/main/mem.h` |
| `task` | Asignación, listas, despacho y bancos de tareas | `task.c`, `taskbank.c`, `taskutil.c` | `include/main/task.h`, `include/main/task_types.h`, `src/main/task.h` |
| `pad` | Estado y sondeo de controles | `pad.c`, `padutil.c` | `include/main/pad.h`, `include/main/pad_types.h`, `src/main/pad.h` |
| `mc`, `mcMenu` | Datos guardados, memory card y sus avisos | `mc.c`, `mcmenu.c` | `include/main/mc.h`, `include/main/mc_types.h`, `src/main/mc.h` |
| `ui` | Ventanas, paneles y listas genéricos | `ui.c`, `mcmenu.c` | `include/main/ui.h`, `include/main/ui_types.h`, `src/main/ui.h` |
| `text`, `font`, `prim` | Layout de texto, glifos y primitivas básicas de dibujo | `textdraw.c`, `textutil.c`, `caption_draw.c` | `include/main/text.h`, `src/main/text.h` |
| `cdAudio` | Reproducción de audio CD | `cdaudio.c` | `include/main/cdaudio.h`, `include/main/cdaudio_types.h`, `src/main/cdaudio.h` |
| `cdStream`, `cdReady` | Streaming CD a SPU y cola de listos | `cdstream.c` | `src/main/cdstream.h` |
| `sndVolume` | Políticas de volumen maestro MIDI/script y sus compuertas de pedido | `sndscript.c`, `sndevt.c` | `src/main/sound.h` |
| `sndOutput` | Selección residente mono/estéreo compartida por MIDI, scripts de sonido, entrada de CD y voces de streaming | `cdvol.c` | `include/main/sound.h`, `src/main/sound.h` |
| `midi`, `sndEvt` | Secuenciación de música y eventos de sonido | `sndevt.c` | `include/main/sound.h`, `include/main/sound_types.h`, `src/main/sound.h` |
| `sndLoad`, `sndScript`, `sndVoice`, `sndBank`, `sndBankSlot` | Carga de sonido, scripts, voces y bancos | `sndscript.c`, `sndbank.c`, `gameplay/scene_runtime.c` (pedidos de archivos PE) | `include/main/sound.h`, `src/main/sound.h`, `src/main/sound_types.h`, `src/gameplay/scene_runtime.h` |
| `sndHeap`, `linInterp`, `audioTick`, `spu`, `asyncCb` | Heap de sonido, rampas, ticks de audio, control de SPU y callbacks | `sndbank.c`, `spu.c` | `include/main/sound.h`, `src/main/sound.h` |
| `stream`, `mdec` | Slots de stream y decodificación MDEC de películas/imágenes; selección de escena/audio, ingreso de sectores de payload, finalización y pedidos de detención | `stream.c`, `stage.c` (decodificación de imágenes), `gameplay/scene_runtime.c` (coordinación de streams de escena) | `include/main/stream.h`, `include/main/stream_types.h`, `src/main/stream.h`, `include/gameplay/scene_runtime.h` |
| `tmd` | Streams de modelos TMD y despacho de primitivas | `tmd.c`, `hasm/` | `include/main/tmd.h`, `include/main/tmd_types.h`, `src/main/tmd.h` |
| `gameFlag` | Flags empaquetados | `gameflag.c`, `gameplay/cap_commands.c` (acceso por nibble y byte completo) | `include/main/gameflag.h`, `include/main/gameflag_types.h`, `include/gameplay/gameflag.h` |
| `game`, `player` | Sesión residente y estado guardado del jugador | `task.c`, `gameflow.c`, `wipsyscfg.c` | `include/main/session.h`, `include/main/session_types.h`, `include/main/wipsys.h`, `include/main/wipsys_types.h` |
| `random` | Secuencia pseudoaleatoria de 32 bits compartida por `gameplay` y overlays cargados; los consumidores avanzan la recurrencia directamente, sin `rand()` del SDK | `gamemain.c` (estado residente) | `include/main/random.h` |

`Wip*` y `Wip_*` son grafías provisionales, no un subsistema a perpetuar: establecer el dueño de cada elemento restante. El nombre histórico `wipsyscfg.c` no convierte su contenido dispar en un módulo. Un tipo `Gp` declarado en un header de `main` tampoco pertenece automáticamente a `gameplay`.

### Subsistemas de `gameplay`

Las fuentes son relativas a `src/gameplay/`. Se usan estas identidades de subsistema en lugar de un prefijo `gp` para todo el overlay. Si una fila ofrece varios prefijos, elegir la responsabilidad que el símbolo realmente implementa.

| Prefijo | Responsabilidad | Fuentes | Headers |
|---|---|---|---|
| `actorRender` | Dibujo de modelos de actores, actualización de coordenadas, registros de posición/orientación | `actor_render.c` | `include/gameplay/actor_render.h`, `include/gameplay/message.h` (`ActorTransform`), `src/gameplay/actor_render.h` |
| `modelObject`, `animation` | Attachments de modelos, ciclo de vida de tareas de modelos hijos y estado de animación | `model_objects.c`, `player_state.c`, `scene_runtime.c` | `include/gameplay/model_objects.h`, `include/gameplay/animation.h`, `include/gameplay/animation_types.h`, `src/gameplay/model_objects.h` |
| `modelLighting` | Transformaciones de modelos iluminados y emisión de primitivas | `model_lighting.c` | `include/gameplay/model_lighting.h`, `src/gameplay/model_lighting.h` |
| `worldCoord` | Transformaciones de sala/mundo y consultas de luz | `world_coords.c` | `include/gameplay/world_coords.h`, `src/gameplay/world_coords.h` |
| `gfx` | Composición de transformaciones, extracción de Euler y rotaciones de orientación exportadas por `gameplay` | `scene_runtime.c`, `hud_sprites.c`, `object_lists.c` | `include/gameplay/scene_runtime.h`, `include/gameplay/hud_sprites.h` |
| `fade`, `display` | Pulsos y fundidos de color a pantalla completa; fundido de transición de pantalla; redibujo del framebuffer previo para mezcla temporal | `scene_runtime.c`, `item_menu.c` | `include/gameplay/display.h`, `include/gameplay/scene_runtime.h` (los estados de cada tarea son locales a la unidad) |
| `worldCollision` | Grillas de colisión, listas de objetos, despacho de contactos y offsets de contacto | `world_collision.c`, `collision_grid.c`, `object_lists.c`, `scene_runtime.c` | `include/gameplay/world_collision.h`, `include/gameplay/world_collision_types.h`, `include/gameplay/collision.h`, `src/gameplay/world_collision.h` |
| `worldTarget` | Seguimiento de objetivo, fijación, retícula y lecturas flotantes de daño/curación | `world_targets.c` | `include/gameplay/world_targets.h`, `include/gameplay/world_targets_types.h`, `src/gameplay/world_targets.h` |
| `objectTask` | Control de tareas/mensajes de objetos | `object_task.c` | `include/gameplay/object_task.h`, `src/gameplay/object_task.h` |
| `taskMessage` | Mensajes síncronos de tarea por id y transporte de argumentos entero/dirección | `companion_load.c` (`taskMessageDispatch`) | `include/gameplay/message.h` (`TaskMessageArg`, `TaskMessageHandler`, `TaskMessageEntry`) |
| `linkedActor` | Helpers de actores enlazados | `linked_actors.c` | `src/gameplay/linked_actors.h` |
| `area`, `direction` | Layouts de área, entrada, flags, transiciones, orientación y warps | `area_entry.c`, `area_transitions.c`, `direction_input.c`, `direction_facing.c` | `include/gameplay/area.h`, `include/gameplay/areaplace.h`, `include/gameplay/area_entry.h`, `include/gameplay/area_transitions.h`, `include/gameplay/direction.h`, `src/gameplay/area_transitions.h` |
| `loading`, `view` | Carga de `gameplay`, imágenes de vista, registros y aplicación de cámara | `area_cd.c`, `cd_loading.c`, `load_screen.c`, `view_load.c`, `view_image.c`, `hud_sprites.c` | `include/gameplay/loading.h`, `include/gameplay/view.h`, `src/gameplay/loading.h` |
| `gameFlow` | Recarga de sesión desde el estado guardado vivo: salida de combate, retención de pantalla y reconstrucción de recursos | `companion_load.c`, `load_screen.c` | `include/gameplay/companion_load.h`, `src/gameplay/companion_load.h` |
| `sprite` | Asignación y enlace de sprites | `sprite_link.c` | `include/gameplay/sprites.h`, `include/gameplay/loading.h` |
| `companion` | Selección de acompañante, setup de actor, movimiento/reproducción con script, tiempos de decisión y bandas de salud | `companion_load.c`, `player_state.c` | `include/gameplay/companion_load.h`, `include/gameplay/player_state.h`, `src/gameplay/companion_load.h` |
| `inventory`, `item` | Contenido y cantidades del inventario, orden, propiedades y uso de ítems | `item_inventory.c`, `item_sort.c`, `item_collect.c`, `item_boost.c`, `item_use.c`, `starter_inventory.c` | `include/gameplay/items.h`, `include/gameplay/inventory.h`, `include/gameplay/battle_reward.h`, `src/gameplay/items.h`, `src/gameplay/item_use.h` |
| `equipment`, `attachment` | Selección de equipo, combinaciones de attachments, modificadores, contactos de objetivo de habilidades y wireframes de área | `equipment.c`, `attachments.c`, `attach_combo.c`, `attachment_stats.c`, `attachment_menu.c`, `object_lists.c`, `linked_actors.c` | `include/gameplay/items.h`, `include/gameplay/attachments.h`, `include/gameplay/attachment_state.h`, `src/gameplay/attachments.h` |
| `itemMenu`, `menu`, `menuMap` | Paneles y comandos de inventario, flujo de menús, carga/navegación/render de la pantalla de mapa | `item_menu.c`, `item_panels.c`, `item_stats.c`, `menu_root.c`, `menu_actions.c`, `menu_armor.c`, `menu_prompt.c` | `include/gameplay/item_menu.h`, `include/gameplay/map.h` (registros de mapa que definen los paquetes `mapui`), `src/gameplay/item_menu.h`, `src/gameplay/menu.h` |
| `shop` | Despacho desde el área guardada a las sesiones de tienda propias de cada sala | `menu_actions.c` | `include/gameplay/item_menu.h`; implementaciones en `src/shared/room/shop.h` |
| `telephone` | Despacho desde el área guardada a los menús de guardado/estadísticas de teléfono propios de cada sala | `item_sort.c` | `src/gameplay/telephone.h`; implementaciones en `src/shared/room/telephone.h` |
| `itemPickup`, `itemPlacement` | Despacho de recogida e ítems colocados | `pickup_dispatch.c`, `item_placement.c` | `include/gameplay/item_placement.h`, `src/gameplay/item_placement.h` |
| `weapon` | Propiedades residentes de armas/munición y su presentación de estadísticas | `weapon_stats.c` | `src/gameplay/weapon_data.h` |
| `damage` | Cálculo de daño, propiedades de ataque y peligros, reacciones a golpes de enemigos y modificadores de combate | `damage.c`, `object_fields.c` | `include/gameplay/damage.h`, `src/gameplay/damage.h` |
| `enemy` | Objetos de trabajo de enemigos y parámetros compartidos de un tipo de enemigo | `scene_runtime.c` (`_enemyAllocateWork`) | `include/gameplay/enemy.h`, `include/gameplay/enemy_params.h` |
| `cap` | Relocación, diálogo, comandos, render y reproducción de CAP | `cap_commands.c`, `cap_control.c`, `cap_reloc.c`, `cap_script.c`, `cap_start.c`, `captions.c` | `include/gameplay/cap.h`, `include/gameplay/captions.h`, `src/gameplay/cap.h`, `src/gameplay/captions.h` |
| `evs` | Despacho de scripts de eventos | `evs_scripts.c` | `include/gameplay/evs.h`, `include/gameplay/evs_scripts.h`, `src/gameplay/evs_scripts.h` |
| `effect` | Tareas de efecto de `gameplay` y registros de workspace scratch compartidos por los dibujadores de efectos entre overlays | `effect_tasks.c`, `effect_attach.c`, `player_actor.c` | `include/gameplay/effect_tasks.h`, `include/gameplay/effects.h`, `src/gameplay/effect_tasks.h` |
| `gpu` | Interpolación de paletas RGB555, cargas de texturas y paletas a VRAM y comandos de blend de paquetes GPU enlazados a la tabla de ordenamiento actual | `scene_runtime.c`, `world_targets.c`, `room_effects.c` | `include/gameplay/scene_runtime.h`, `include/gameplay/gpu_image_upload.h`, `include/gameplay/actor_render.h`, `include/gameplay/room_effects.h` |
| `roomEffect` | Estado y tareas de efectos de sala | `room_effects.c` | `include/gameplay/room_effects.h`, `src/gameplay/room_effects.h` |
| `hud` | Sprites del HUD, números, barras de estado y seguimiento | `hud_sprites.c`, `linked_actors.c` | `include/gameplay/hud_sprites.h`, `src/gameplay/hud_sprites.h` |
| `playClock` | Tarea que corre la partida en curso: tiempo jugado, chequeos de muerte de jugador y acompañante y actualización por frame del HUD | `model_lighting.c`, `ending.c`, `hud_sprites.c` | `src/gameplay/model_lighting.h`, `src/gameplay/ending.h`, `src/gameplay/hud_sprites.h` |
| `actionPrompt` | Cursores de acción apuntar-y-hacer-clic compartidos por overlays de salas y actores | `menu_actions.c` (slots residentes por puerto) | `include/gameplay/action_prompt.h`, `src/shared/room/action_prompt.h` |
| `padInput`, `padScript` | Mapeo de entrada de `gameplay` y vibración con script (on/off e intensidad variable) | `pad_input.c`, `pad_scripts.c` | `include/gameplay/pad_input.h`, `include/gameplay/pad_script.h`, `src/gameplay/pad_input.h`, `src/gameplay/pad_script.h` |
| `playerActor`, `playerState` | Despacho del actor jugador, movimiento y estados de acción | `player_actor.c`, `player_state.c` | `include/gameplay/player_actor.h`, `include/gameplay/player_state.h`, `include/gameplay/actor_spawn_types.h`, `src/gameplay/actor.h`, `src/gameplay/player_actor.h`, `src/gameplay/player_state.h` |
| `scene` | Tareas de escena, ruteo de comandos de actores, estado de combate y coordinación del runtime | `scene_runtime.c`, `world_targets.c` | `include/gameplay/scene_runtime.h`, `include/gameplay/scene_combat.h`, `include/gameplay/world_state.h`, `include/gameplay/message.h` (`ActorCommand`), `src/gameplay/scene_runtime.h` |
| `ending` | Control de la secuencia final y puente de spawn de la recompensa tras los créditos | `ending.c`, `scene_runtime.c` | `include/gameplay/ending.h`, `src/gameplay/ending.h` |

No es una asignación de todos los símbolos de esos archivos: estado de inventario, efectos y estado del jugador son dueños distintos aunque se implementen en una misma unidad. Revisar las referencias de cada elemento antes de elegir prefijo. Los bloques de estado inciertos en archivos por lo demás entendidos siguen sujetos a análisis.

`include/gameplay/actor_presentation.h` agrupa los mensajes de presentación del jugador y acompañante actuales y los escritores del índice de banco de animación, bajo `playerActor` y `companion`. `include/gameplay/sound.h` declara los pedidos de script de `sndEvt` relativos al escenario y el resolvedor de id de escenario de `sndScript`. Son exportaciones de `gameplay` aunque su estado guardado y la cola de sonido sean residentes.

### Paquetes e implementaciones compartidas incluidas

`package` posee los metadatos de formato que emiten las herramientas de empaquetado de overlays. La primera palabra de 32 bits de solo lectura de una imagen es su id de manifiesto, extendido con ceros. Ninguna fuente la define ni la nombra: la escribe el linker script (`tools/splat_ext/pkgid.py`).

El código específico de un paquete conserva su prefijo derivado del manifiesto. La interfaz de título es `include/title/title.h`, implementada por `src/title/title.c`. Las APIs residentes `playerActor` y `weapon` son distintas de los paquetes de actor/arma, cuyos puntos de entrada conservan identidad de paquete.

Convenciones comunes a las implementaciones compartidas incluidas:

- Cada portador mantiene instancias `static` marcadas con `_` (prefijo `_<subsistema>`) y las declara en su prólogo antes de incluir el header o fragmento.
- Las macros de configuración `<SUBSISTEMA>_*` (`*_TASK`, `*_WORK_T`, `*_KIND`, etc.) seleccionan el identificador o tipo de cada instancia: el portador las enlaza alrededor de la inclusión del fragmento y luego las deshace con `#undef`.
- Una instancia que otra unidad del mismo paquete referencia conserva enlace externo y se declara en el header privado del overlay.
- Las APIs residentes (`enemy`, `animation`, colisión, daño, render, sonido) conservan su identidad; el subsistema compartido no las posee.
- Los bloques scratch privados a una interfaz se declaran en ese header; los que comparten varios paquetes, en `include/actors/actor.h` (`Actor*Scratch`), `include/overlay.h` o `include/rooms/room_common.h`.

Las interfaces de implementación están junto a su fuente en `src/shared/`. Cuando un subsistema compartido y uno de `gameplay` tienen nombres parecidos, distinguir dueño y enlace reales antes de introducir un calificador: no son necesariamente la misma API.

Helpers inline de `include/actors/actor.h` y `include/overlay.h` (cada unidad conserva su instancia `static` con `_`):

| Prefijo | Qué posee |
|---|---|
| `actorRender` | Transformación inline de punto local, reconstrucción de yaw, composición de rotaciones de articulaciones, enlace de textura de colocación de área y actualización de color del modelo |
| `actorContact` | Selector inline de empuje por eje (correcciones de grilla y de objeto, en unidades enteras de coordenadas de sala) |
| `damage` | Adaptador inline de ataque enemigo a jugador (lee una entrada de la tabla de ataques y envía la clave de daño al jugador vivo) |
| `actorMovement` | Pasos de traslación a lo largo de un eje local normalizado, sujetos al congelamiento vivo de actores; distancias en unidades del sistema padre |
| `actorRange` | Predicados horizontales offset-contra-radio (percepción, alcance de ataque, llegada a waypoint, elegibilidad de objetivo); Y se ignora y la igualdad cumple el radio |
| `actorPosition` | Consultas de posición relativa solo de traslación (el offset al jugador resta las traslaciones locales de las raíces en su sistema padre común, recortadas a 16 bits con signo) |
| `actorAngle` | Normalización de rumbo y ángulo de giro (4096 unidades por vuelta), giro hacia un offset X/Z o el jugador, rumbos de punto XZ/XY y rumbo con frame cacheado |

Subsistemas implementados en `src/shared/` (prefijo, qué posee, interfaz):

| Prefijo | Qué posee | Interfaz |
|---|---|---|
| `actorMsg` | Handlers estándar de mensajes de actor: colocación de modelo, visibilidad, modos de dibujo, consultas de presencia, liberación de retención del jugador (`ACTOR_MESSAGE_`) | `src/shared/actor/actor_messages.h` |
| `modelPlacement` | Colocación de coordenadas TMD y estados de attachment de modelos hijos (`MODEL_PLACEMENT_`) | `src/shared/actor/model_placement.h` |
| `actorContact` | Empujes por rumbos de obstáculos, selector de contacto de ataque, profundidad de contacto (`ACTOR_CONTACT_`) | `src/shared/actor/actor_contacts.h` |
| `actorRender` (coordenadas) | Fragmentos de coordenadas: transformación local a mundo y reconstrucción de yaw | `src/shared/actor/coord_math.h`, `src/shared/actor/coord_math_local_to_world.inc.c`, `src/shared/actor/coord_math_yaw_scale.inc.c`, `src/shared/actor/actor_contacts_turn_joint.inc.c` |
| `actorRender` (frame de caminante) | Estado de frame común: compone la raíz, muestrea la luz, llama a la actualización de movimiento/animación del portador y dibuja la sombra; se enlazan `ACTOR_RENDER_WALKER_FRAME` y `ACTOR_RENDER_UPDATE_WALKER` | `src/shared/walk/walker_frame.inc.c` |
| `animDriver` | Driver de pedidos de animación de cuatro familias de actores | `src/shared/actor/anim_driver.h` |
| `actorMotion` | Handlers de pedidos de animación y pasos de caminata con script (rigs de 19 o 20 partes; `ACTOR_MOTION_`) | `src/shared/actor/actor_motion.h` |
| `playerDetection` | Orientación, distancia y pruebas de visión del enemigo; la visión recorre oclusores de sala en espacio de vista | `src/shared/actor/player_detection.h` |
| `limbShadow` | Sombra de extremidad: quad sustractivo bajo el segmento entre dos partes de modelo | `src/shared/actor/limb_shadows.h` |
| `modelMorph` | Deformación de un modelo TMD por una rampa (deltas de vértice escalados sobre una copia de la forma en reposo, normales interpoladas); el registro `ModelMorph` está en `include/overlay.h` | `src/shared/actor/model_morph.h` |
| `viewFigure` | Figura padre de la coordenada de vista (`ViewFigureWork`; `VIEW_FIGURE_`) | `src/shared/actor/view_figure.h` |
| `bezierCurve` | Conversión de coeficientes de Bezier cúbica y muestreo 3D inverso (términos polinomiales de halfword con signo; parámetro con 16 bits fraccionarios) | `src/shared/actor/bezier_curve.h` |
| `screenFade` | Tareas de fundido sustractivo a pantalla completa (`SCREEN_FADE_`) | `src/shared/screen/screen_fade.h` |
| `screenNegative` | Conversión a negativo en escala de grises del workspace RGB555 residente y tarea de captura (`SCREEN_NEGATIVE_`; `SCREEN_NEGATIVE_FILTER`) | `src/shared/screen/screen_negative.h` |
| `screenWave` | Redibujo del frame capturado como grilla de quads texturados desplazados por ondas senoidales (`SCREEN_WAVE_`; `ScreenWaveCtx` en `include/overlay.h`) | `src/shared/screen/screen_wave.h` |
| `frameCapture` | Copia ordenada por profundidad del buffer de dibujo actual a VRAM fuera de pantalla para efectos de escena texturados (`FRAME_CAPTURE_`; `FRAME_CAPTURE_QUEUE`) | `src/shared/screen/frame_capture.h` |
| `crossfade` | Redibujo de un fondo congelado y del buffer actual con niveles de modulación RGB complementarios (`CROSSFADE_`) | `src/shared/room/backdrop_crossfade.h` |
| `planarReflection` | Reflejos del jugador y de objetos sostenidos; `gameplay` despacha mediante `include/gameplay/planar_reflection.h` y los wrappers de sala exportan la implementación con su prefijo de paquete | `src/shared/room/planar_reflection.h` |
| `roomVisualEffects` | Halo, destello, estela y efectos voladores (`ROOM_VISUAL_EFFECTS_`); las funciones `RoomFx_…` y macros `ROOM_FX_` restantes son grafías heredadas | `src/shared/room/room_visual_effects.h` |
| `water` | Salpicadura, deriva, distorsión y refracción (`WATER_`) | `src/shared/effects/water_effects.h` |
| `glow` | Brillo proyectado, destellos y haces de luz (`GLOW_`) | `src/shared/effects/glow_draw.h` |
| `jukebox` | Menú SELECT que lista pistas y reproduce la secuencia elegida (`JukeboxTrack`, `JukeboxTrackLists` en `include/rooms/rooms_shared_8018055c.h`) | `src/shared/room/jukebox.h` |
| `shop`, `telephone` | Implementaciones de sala de las sesiones de tienda y de teléfono | `src/shared/room/shop.h`, `src/shared/room/telephone.h` |
| `capCaption` | Subtítulos CAP incluidos | `src/shared/room/cap_captions.h` |
| `actionPrompt` (incluido) | Movimiento, dibujo, prueba de hotspots y contorno del cursor de acción (`ActionPromptHotspot` en `include/gameplay/action_prompt.h`); un paquete incluye solo los fragmentos que porta | `src/shared/room/action_prompt.h` |
| `roomEvent` | Compuertas de evento de sala, registros latched y tareas (tipos compartidos en `include/rooms/room_common.h`) | `src/shared/room/room_events.h` |
| `roomCutscene` | Ejecutor de cutscenes de sala y su tarea de sonido temporizada (`ROOM_CUTSCENE_SOUND_`) | `src/shared/room/room_cutscene.h` |
| `roomVariant` | Selección de sala destino según progreso (`ROOM_VARIANT_`); una sala de mapa exporta su instancia con prefijo de paquete, las copias locales de sala conservan identidad compartida y enlace `static` | `src/shared/room/room_variants.h` |
| `roamer` | Controladores de pools de enemigos de reserva (`ROAMER_`) | `src/shared/room/roaming_enemies.h` |
| `followCollision` | Reconstrucción de obstáculos de colisión que siguen a un actor (`FOLLOW_COLLISION_OBSTACLE_`) | `src/shared/room/follow_collision.h`, `src/shared/room/follow_collision_rebuild.inc.c` |
| `capDialogue` | Bucle reutilizable de diálogo de sala: repite la reproducción CAP hasta la elección de salida y restaura el control del jugador | `src/shared/room/cap_dialogue.h` |
| `bridgeModel` | Setup fijo de plano translúcido compartido por dos salas | `src/shared/room/bridge_model.h` |
| `streamedScene` | Tareas de película de sala: presentación, reproducción, cancelación y restauración de recursos (el decodificado lo poseen `stream` y `cdCmd`) | `src/shared/room/streamed_scene.h` |
| `shelterElevator` | Tarea de selección de piso del ascensor compartida por tres salas (`SHELTER_ELEVATOR_`) | `src/shared/room/shelter_elevator.h` |
| `effectSprite`, `spriteQuad` | Tareas de sprite animado y escombros; quads texturados orientados a la cámara (`EFFECT_SPRITE_`, `SPRITE_QUAD_`) | `src/shared/effects/effect_sprite.h`, `src/shared/effects/sprite_quad.h` |
| `pyroFlame`, `beamStrip`, `groundGlow`, `jetCone`, `redBeacon`, `fireball`, `leaf`, `bladeTrail`, `muzzleFlash`, `risingSpark`, `pykeFlame`, `grenadeShell` | Dibujadores y tareas de efectos de armas y ambientales (constantes `PYRO_FLAME_`, `BEAM_STRIP_`, `GROUND_GLOW_`, `JET_CONE_`, `RED_BEACON_`, `FIREBALL_`, `LEAF_`, `MUZZLE_FLASH_`, `RISING_SPARK_`, `PYKE_FLAME_`) | `src/shared/effects/pyro_flame.h`, `beam_strip.h`, `ground_glow.h`, `jet_cone.h`, `red_beacon.h`, `fireball.h`, `falling_leaves.h`, `blade_trail.h`, `muzzle_flash.h`, `rising_spark.h`, `pyke_flame.h`, `grenade_shell.h` |
| `overlayEncounter` | Bookkeeping de encuentros con script de `actor_342400` y la biblioteca del enemigo `madChaser` (`OVERLAY_ENCOUNTER_`; registros en `include/overlay.h`) | `src/actors/actor_342400/actor_342400.c` |
| `reverseWalk`, `scriptedWalk`, `pacedWalk`, `strideWalk`, `pairWalk`, `footstepWalk` | Caminatas de NPC de 19 o 20 partes movidos por scripts de cutscene (`PACED_WALK_`, `SCRIPTED_WALK_`, `STRIDE_WALK_`, `FOOTSTEP_WALK_`); `pacedWalk` provee los fragmentos de tick, reinicio, blend y colocación que reutilizan los demás | `src/shared/walk/reversing_walker.h`, `scripted_walk.h`, `paced_walk.h`, `stride_walk.h`, `pair_walk.h`, `footstep_walk.h` |
| `golemPawnRook`, `golemKnightBishop`, `no9Golem` | Comportamiento compartido de variantes de un mismo tipo de enemigo y sus tareas hijas | `src/shared/creatures/golem/golem_pawn_rook.h`, `src/shared/creatures/golem/golem_knight_bishop.h`, `src/shared/creatures/golem/no9_golem_aim_head.inc.c`, `src/shared/creatures/golem/no9_golem_draw_shadow.inc.c` |
| `glutton`, `bossStranger`, `generator`, `madChaser`, `desertChaser`, `oddStranger`, `stalkerZebraIvory`, `diver`, `sucklerceph`, `skullStalker`, `maggotCaterpillar`, `rat`, `moth` | Enemigos compartidos entre paquetes: un fragmento por función, con el tipo de trabajo (`<Nombre>Work`) y constantes `<NOMBRE>_*`; `desertChaser` y `oddStranger` se compilan en varias variantes seleccionadas con `DESERT_CHASER_BUILD` y `ODD_STRANGER_BUILD` | `src/shared/creatures/<nombre>/<nombre>.h` (`glutton/glutton.h`, `boss_stranger/boss_stranger.h`, `generator/generator.h`, `mad_chaser/mad_chaser.h`, `desert_chaser/desert_chaser.h`, `odd_stranger/odd_stranger.h`, `stalker_zebra_ivory/stalker_zebra_ivory.h`, `diver/diver.h`, `sucklerceph/sucklerceph.h`, `skull_stalker/skull_stalker.h`, `maggot_caterpillar/maggot_caterpillar.h`, `rat/rat.h`, `moth/moth.h`) |

Salas de un mismo escenario con código compartido entre sus variantes de día y noche o entre salas pareadas: `factory` (`src/stages/dryfield/rooms/factory/factory_private.h`; `FACTORY_ROOM_`, `FACTORY_GLOW_`, `FACTORY_DRAW_GLOWS_TASK`) y las interfaces `src/shared/*.h` de `mainStreet`, `junkYard`, `motelRoom6`, `trailerCoach`, `waterTower`, `waterHole`, `waterTank`, `driveway`, `garage`, `gasStation`, `cellar`, `parkingLot`, `generalStore`, `toilet`, `underpass`, `motelBalcony` (constantes con el nombre del subsistema en UPPER_SNAKE_CASE). `src/stages/dryfield/dryfield_time.h` define las constantes `DRYFIELD_`; el portador enlaza `DRYFIELD_TIME` antes del header compartido para elegir la variante diurna o nocturna (valores discriminadores, distintos de los números de escenario en tiempo de ejecución). Los resolvedores de sala destino y los mapeos de cues de sonido (`ROOM_MESSAGE_SOUND`) de esas salas usan `roomVariant` y el subsistema de cada sala respectivamente.

## Documentación

[`include/main/mem.h`](../../decomp/include/main/mem.h) es el ejemplo de referencia: leerlo antes de documentar un módulo nuevo. Sus símbolos aún no están migrados, así que los ejemplos de abajo usan el nombre objetivo y no una cita literal.

Los comentarios de documentación usan `///` inmediatamente sobre lo descrito (es el estilo ya dominante en los headers; `/** */` no aparece). Un comentario dice **qué** es algo y **por qué** existe; lo demás va tras una línea `///` en blanco, para poder leer el resumen solo:

```c
/// Allocates a block of memory.
///
/// Prior to allocating the data, it sets the active heap.
/// See `_memSetActiveHeap` for more details.
///
/// @param size Number of bytes to allocate.
/// @return Allocated block or `NULL`.
```

Las referencias cruzadas van entre backticks, para poder buscarlas y renombrarlas.

### Campos de struct

[`src/main/gpuext.c`](../../decomp/src/main/gpuext.c) es el ejemplo. El tipo lleva un bloque `///`; los campos llevan `//` final alineado, que mantiene la declaración legible como tabla:

```c
/// The player character: position, health, energy and equipment.
typedef struct {
    s16 hp;       // Current health (clamped to hpMax)
    s16 hpMax;    // Maximum health (level base + training + armour, capped at 250)
    u8  weapon;   // Equipped weapon (itemId - 0x7F, 0=none)
} PlayerStatus;
```

- Cuando un campo toma un conjunto pequeño de valores, enumerarlos entre paréntesis: `(0=Off, 1=On)`, `(0=4bit, 1=8bit, 2=15bit)`.
- Mantener el comentario en una línea cuando el struct mezcla anchos de campo: clang-format alinea una racha de comentarios finales y uno de dos líneas la corta.
- **Los bitfields son para layouts con bits de significado probado**, como `_GpuStatusRegister` (registro de hardware) y `AnimationPackedRotation` (rotación Euler empaquetada 11-10-11), donde cada componente tiene nombre. Un byte que solo es una máscara de flags sin identificar sigue siendo un entero con comentario: los bitfields sin nombre añaden estructura sin información y reescribir una prueba multibit como `& 0x84` en dos lecturas booleanas cambia el código generado. Cuando los bits adquieren nombre, considerar una union del valor completo con un struct bitfield con nombre, donde el layout y los accesos de la toolchain coincidan. Este compilador no soporta miembros anónimos. Conservar las operaciones sobre el valor completo y preferir constantes de máscara con nombre cuando los bitfields cambien el código generado.
- El sufijo Doxygen `///<` se consideró y se difirió: `//` es lo que usa casi todo el árbol. No reabrirlo por archivo: o se mueve todo el árbol o ninguno.
- **Lo mismo vale para los parámetros de funciones**, nombrados en el prototipo del header y en la definición del `.c`. `rename_item.py` acepta `<file>/<function>::<param>` y empareja el parámetro por posición, así que reescribe declaraciones y definición juntas. Eso incluye menciones en comentarios; como `argN` es la grafía de placeholder usada en ejemplos de todo el árbol, renombrar un parámetro que aún lo lleva edita notas de funciones ajenas: usar `--no-comments` para esos casos.
- **Un campo que se puede describir se puede nombrar.** Comentar el rol de un campo y dejarlo llamado `field_14` es contradictorio: `field_XX` dice que el rol es desconocido. Nombrarlo con la misma lectura y mantener `field_XX` solo donde el comentario falta o dice que el rol no está probado.
- **Los campos no llevan anotaciones de offset.** El layout ya lo expresan los tipos de campo y lo fija `STATIC_ASSERT_SIZEOF`; nada parsea esas anotaciones y un `/* 0x1A */` final ocupa la columna que necesita la documentación. Un campo no probado conserva su nombre `field_XX`, que lleva el offset donde aún se quiere.

### Qué prueba un build idéntico

Se puede confiar en que el build PSX produce los mismos bytes y en lo ya verificado. El resto del árbol son hipótesis que compilaron.

Un checksum idéntico prueba que el compilador emitió las mismas instrucciones. Restringe el tipo declarado de un campo solo donde el código lo accede (ahí aparecen ancho y signo). No prueba nada sobre:

- **Un campo que nada lee.** Su tipo, signo, o incluso si son uno o varios campos, queda sin restricción: cualquier declaración con layout compatible coincide.
- **La identidad de tipos.** Dos structs con nombres distintos pueden ser un mismo tipo inventado dos veces. Solo sus escritores y consumidores establecen el significado.
- **El tamaño de un tipo alcanzado solo por puntero.** Si el código solo lee campos a offsets de un `T*`, nada fija dónde termina `T`: la declaración puede ser una ventana a un objeto mayor. El tamaño queda fijado solo si el resultado depende de él (un `sizeof`, un stride de arreglo, aritmética de punteros o el tipo embebido por valor). Un `STATIC_ASSERT_SIZEOF` es el decomp afirmando su propia suposición, no evidencia del disco.
- **Cualquier nombre.** Un nombre es la hipótesis de un lector anterior y no tiene más autoridad que un comentario.

Dos cosas ayudan a establecer un tamaño real, porque ponen el número en el flujo de instrucciones: el tipo copiado por valor (`*dest = *src` emite una copia de exactamente su tamaño) y una operación de memoria dimensionada al tipo (asignación, relleno, copia) con una constante igual al tamaño declarado. Ninguna es prueba; su peso depende de cuán distintivo sea el tamaño (8, 16 o 32 coinciden constantemente; `0x4CC` es del tipo útil: cuatro tipos `…Work` con nombres distintos lo declaran y varios overlays de actores asignan con `memCalloc(0x4CC, 0)`, lo que corrobora el tamaño y sugiere que son un único tipo).

Una struct es un *layout compatible*, no un tipo correcto. Al trabajar en una, usar los sitios de acceso (`find_references.py` los reporta con clasificación lectura/escritura) para establecer qué campos están fijados y decir cuáles son plausibles. Si dos tipos se parecen, preguntarse si son uno.

### Los comentarios existentes no son evidencia

Suponer que la documentación presente en el árbol es errónea: pudo escribirse desde una suposición, desde un entendimiento luego corregido o sobre un símbolo vecino. Un comentario es una pista de dónde mirar, nunca una fuente a citar.

Al renombrar, derivar qué es el símbolo del código que lo lee y escribe, y redactar el comentario solo desde esa lectura, sin arrastrar el texto anterior. Si el código no zanja la pregunta, decir que el rol no está probado.

### Los overlays de struct son un artefacto

Un tipo que describe bytes de otro tipo, a un offset dentro de él, es un producto de la decompilación. Lo que suele significar es que **una franja del struct dueño es una sola cosa**, y el dueño debe decirlo como tipo anidado; la forma depende del uso:

- Solo se usa como grupo: **miembro struct anidado con nombre**.
- Se usa como grupo y campo a campo: también **miembro struct anidado con nombre**, con los campos en el tipo anidado (`GameSession.location`: `&session->location` es la clave de 6 bytes pasada a consultas y `session->location.stage` son los mismos bytes por campo).
- Una vista de bytes no exige una union: convertir la dirección del agregado a puntero a byte para APIs que leen su representación, y copiar el agregado completo cuando la transferencia incluye bytes más allá de los campos interpretados.
- Un conjunto fijo de bits en vez de campos: ver la regla de bitfields.

```c
typedef struct {
    s8 field_0;
    GameLocationKey location;  /* location.view / location.stage */
    ...
```

**Todo miembro debe tener nombre.** Este compilador acepta la declaración de un struct o union anónimo pero rechaza cada acceso a él. `_GpuStatusRegister` en `src/main/gpuext.c` es el ejemplo: sus bitfields están en un miembro `bits` junto al `word` completo, así que un campo es `status.bits.displayDisabled`.

**Rara vez hay solo uno.** La misma franja suele estar descrita por varios tipos inventados, alcanzados desde distintos llamadores, y el primero encontrado no suele ser el más usado. Enumerarlos antes de fusionar (los tipos a los que se convierte el dueño y a los que se convierte `&owner->member`):

```
grep -rhoE '\(\s*[A-Za-z_][A-Za-z0-9_]*\s*\*\s*\)\s*&?\s*gOwner(->member)?' src include \
  | sort | uniq -c | sort -rn
```

Los tipos que describen la misma franja son uno: el miembro toma un único tipo y el resto se elimina; el nombre que sobrevive se decide por la evidencia (normalmente el conteo). Un duplicado dejado en su sitio conserva su propio `field_0..field_N` y su propia mitad de la documentación.

**Una union necesita evidencia de varias interpretaciones del mismo almacenamiento.** Plegar una vista en su dueño puede cambiar cálculos de direcciones o asignación de registros sin implicar otra interpretación; leer los accesos antes de elegir agregado o union. Donde ambas vistas están justificadas, usar miembros con nombre:

```c
/* A stream descriptor key is compared as a word or matched by group and id. */
union {
    s32 word;
    struct { u16 group; u16 id; } parts;
} key;
```

No introducir una union solo para esconder un cast. Los casts pueden expresar vistas de bytes necesarias, codificaciones de direcciones de hardware, comprobaciones de alineación o centinelas del SDK: establecer su propósito caso a caso.

### Tan general como el tema permita

Un comentario dice qué es algo y por qué existe, y recurre a lo específico solo donde eso es lo que hace comprensible la cosa. Nombrar el mecanismo es el fallo habitual: "Frames left before the body is released" dice qué es el campo; "counted down by `taskCountdownCallback`" añade el nombre de la función que lo hace, que cambia si se reorganiza el código. Los específicos se justifican cuando el significado no está disponible de otro modo: un conjunto pequeño de valores se enumera (`Body kind (0 none, 1 TMD model, 2 2D display)`), y una referencia cruzada vale cuando el otro símbolo *es* la explicación.

Prueba: si la frase seguiría siendo verdadera y útil tras renombrar o mover una función vecina, está a la altura correcta.

### Qué no escribir

Cómo se dedujo originalmente un significado es andamiaje: sirve mientras se identifica el símbolo y es ruido después. Un símbolo cuyo rol no está probado se deja sin documentar, o su comentario dice solo lo observado y que el rol no está probado: un comentario sin marca se lee como hecho establecido, así que una suposición nunca debe pasar por descripción. `mem.h` muestra la forma honesta: un `extern int D_80068F98;` sin comentario y un `// TODO:` donde el comportamiento se sospecha pero no se confirmó.

### Dónde vive un comentario

La documentación sigue a la visibilidad: un símbolo público se documenta en su declaración del header del módulo, una sola vez; uno privado, en su definición en el `.c`. Nunca dos veces. `@param` y `@return` son para parámetros cuyo significado no es obvio desde un nombre probado; no son obligatorios y sobre una firma con `index` no aportan nada.

### Orden de trabajo

Nombrar bien un elemento exige saber de qué está hecho: una función no se describe con honestidad antes que las funciones que llama, los globales que toca y los tipos que pasa. `tools/refactor/dep_graph.py` mantiene ese orden: `ready <spec>` dice si todo lo que usa un elemento ya fue procesado, `next` da la siguiente hoja, `worklist` agrupa lotes (`--batch`, `--batch-funcs`, `--batch-data`, `--batch-consts`) y `--build` reconstruye el grafo (caché bajo el directorio local `local/`, ignorado por git). Un ciclo se trata como una sola unidad de trabajo; un ciclo entre una tabla de despacho y sus callbacks se rompe (`break_table_cycles`) para que la tabla no espere a cada entrada.

**Fusionar un duplicado en cuanto el elemento en mano lo zanje**: la prueba es si los dos tipos significan lo mismo según cómo los usa el código, no si comparten layout. Solo se difiere un par sin relación con el elemento procesado.

### Resolver valores inmediatos durante la revisión

Nombrar los literales con significado mientras se entiende el contexto: estados, flags, ids de mensaje, centinelas y escalas de punto fijo. Reutilizar constantes existentes y dejar las nuevas en el ámbito más estrecho que cubra a sus usuarios. Las constantes aritméticas ordinarias no necesitan nombre solo para quitar literales.

Reemplazar tamaños literales de asignación, copia y limpieza por `sizeof(T)` o `sizeof(*object)` donde el tipo y su extensión completa estén establecidos; `ARRAY_SIZE` para un límite de arreglo completo probado, nunca sobre un puntero. Copias parciales, longitudes serializadas y capacidades distintas del conteo activo pueden necesitar constantes propias. Conservar anchos de enteros, promociones y layout: nombrar los estados de un byte no exige guardar un enum en su lugar. `memCalloc(sizeof(T), 0)` solo mantiene el build idéntico mientras `T` tenga el tamaño requerido; eso comprueba la relación de tamaño, no la identidad de tipo. `tools/refactor/name_index.py --types` lista candidatos: tipos cuyo tamaño ya corrobora una operación de memoria.

### Revisión de cuerpos de función y contratos

Revisar el cuerpo completo, incluidos nombres locales y andamiaje de decompilación. Separar usos no relacionados de un temporal y simplificar expresiones donde el build lo permita, conservando efectos secundarios, orden de evaluación, desbordamiento y truncamiento. Comprobar el shadowing antes de editar. Conservar el comportamiento existente aunque parezca un bug.

Usar comentarios `//` escasos y gruesos en fronteras significativas dentro del cuerpo: fases no obvias, invariantes y orden necesario (transiciones de estado, conversiones de coordenadas, formatos empaquetados, propiedad, cálculos de varias etapas). No narrar sentencias ni comentar cada bucle o rama. Marcar interpretaciones inciertas. Los comentarios de declaración explican el contrato; los de cuerpo, pasos y restricciones significativos.

Establecer unidades, escalas de punto fijo, rangos de índice válidos, centinelas, propiedad y tiempo de vida. Los tamaños de arreglo existentes no prueban dominios de índice, y los accesos observados establecen una extensión mínima, no el final del objeto. No inventar padding ni cambiar la alineación del BSS para ajustar un tipo.

Usar `PARENT_OF` para una relación de contención establecida. Corregir juntos las declaraciones, definiciones, tablas y llamadores de un callback. Distinguir las codificaciones de direcciones necesarias de las conversiones causadas por tipos incorrectos. Propagar las conclusiones a todo consumidor y configuración de una fuente compartida, conservando la propiedad pública, privada de overlay y local de unidad (incluido el enlace `static` por instancia). Eliminar declaraciones e includes que la limpieza deje redundantes, salvo las excepciones de orden del BSS. Direcciones de carga o layouts iguales no prueban identidad de símbolo/tipo compartido.

### Verificación de una pasada de nombres

`./tools/build-and-verify.sh` verifica los checksums de las imágenes. Conservar las excepciones de prototipo establecidas sin añadir nuevas ni declaraciones implícitas.

**Nunca añadir un hack de build idéntico para conservar una limpieza.** Un registro fijado (`register T x asm("reg")`), una sentencia `asm` o una macro de dirección del compilador (`SOFT_TOUCH_REG` y `SOFT_USE_REG` de `include/decomp/common.h`, o la familia eliminada `TOUCH_REG`, `USE_REG`, `SOFT_BARRIER`, ...) no debe introducirse en una pasada de nombres; `tools/check/check_hack_sites.py` hace fallar la verificación. Si un cambio deseado (un `return` explícito, un local separado, un literal en vez de una variable, una macro borrada) cambia el código generado, el código estaba escrito de la otra forma: restaurar esa parte tal cual y dejar un comentario si la forma sorprende (un handler declarado con retorno pero sin `return` también cae al final en el binario). Lo mismo para un `do { } while (0)` falso, un store muerto o un local constante añadido solo para dirigir al compilador.

## Codificación de file-id de FS

Al cargar con `fsLoadFile` / `cdCmdEnqueue` (cmd `0x21`):

```text
fileId = entry->fileGroup * 10000 + entry->args.file.fileIdHundreds * 100 + entry->fileIndex
```

Tablas por categoría:

| id / 10000 | Tabla en runtime |
|---|---|
| 0 | `_gFsStage0Category0Sectors` |
| 1–4 | `_gFsStage0Category1Files` a `_gFsStage0Category4Files` |
| 5 | `_gFsStage0Category5Sectors` |
| 90 | `_gFsStage0Category90Sectors` |
| resto de categorías ≥ 10 (ids completos ≥ 100000) | `_gFsStage0FullIdFiles` |

## Comandos de CD (no exhaustivo)

| `cmd` | Significado |
|---|---|
| `0x21` | Cargar archivo CDF por id empaquetado |
| `0x54` | Leer la lista de carpetas CDF de escenario (`fsStartStageFolderListRead`) |
| `0x55` | Iniciar la lectura de `STAGE0.HED` (`fsStartStage0HeaderRead`) |
| `0x81` / `0x82` | Relacionados con stream / audio |

## Qué no hacer

- No inventar nombres para `func_800*` / `D_800*` sin analizar solo por "limpiar": registrar la evidencia de un campo de rol no probado y dejar el nombre.
- Preferir un commit de renombrado por subsistema, para que fuentes y mapas de símbolos se muevan juntos.
- Renombrar en un mapa de símbolos basta para una función portada a C: la unidad se vuelve a dividir y los `.s` generados se renombran y podan solos. Una que sigue como `INCLUDE_ASM` también necesita actualizar el argumento de `INCLUDE_ASM` (su nombre está escrito en el C y nada lo regenera); no se puede renombrar con `rename_item.py` porque no tiene declaración C que el parser resuelva: renombrar en el mapa de símbolos, actualizar el argumento y volver a dividir.
- Un nombre que resuelve a un cuerpo ya portado no es lo mismo que uno que resuelve a una dirección. Antes de confiar en una dirección, comprobar que es única: las imágenes que cargan en una base compartida dan varios significados a una misma dirección.

## Herramientas

La búsqueda de referencias y el renombrado pasan por `tools/refactor/`. Las declaraciones C se resuelven con libclang y la base de datos de compilación; las macros usan el inventario de preprocesador separado descrito abajo.

- `find_references.py <spec> [<spec>…]`: toda referencia, clasificada como lectura, escritura, lectura-escritura, dirección, llamada, declaración o definición. `--asm` añade referencias de ensamblador e informa si la dirección del símbolo es única o compartida entre imágenes. Una consulta cubre también lo que el símbolo contiene (un tipo trae sus campos, una función sus parámetros) en un solo escaneo; sus sitios van a un archivo bajo `local/refs/` y la salida estándar solo los resume. `--shallow` consulta solo el símbolo nombrado. Varios specs dados a la vez comparten un escaneo. Las menciones en prosa se cuentan para nombres con significado y se omiten para los generados.
- `rename_item.py <spec> <newName>`: reescribe la declaración y cada referencia en las ubicaciones exactas que reporta el parser, junto con las menciones del nombre en comentarios y prosa. `--dry-run` muestra el plan; `--sidecars` reescribe además el árbol `configs/` de la versión (mapas de símbolos, configs de splat, manifiesto de overlays), que no pertenece a ninguna unidad de traducción; se rechaza para un campo o parámetro (se omite en esas líneas de un `--batch`). Los linker scripts generados se dejan: el siguiente split los reconstruye y no están versionados. En prosa, un campo o parámetro solo se reescribe donde se nombra a su dueño (`Type::field`). `--batch FILE` aplica un `<spec> <newName>` por línea en orden, en un solo proceso (cada línea se resuelve contra el árbol que dejaron las anteriores) y se detiene en el primer fallo salvo `--keep-going`.

Un spec es una ruta de fuente con el símbolo añadido:

```
<header>/<Type>::<member>      <source>/<function>::<param>
<header>/<Type>               <source>/<name>
<header>                       (renombra el header y cada include de él)
```

Ambas herramientas aceptan `--version` (por defecto `USA`).

**Las macros usan `<definition-file>/<MACRO>` como identidad.** Macros no relacionadas con la misma grafía son elementos separados; las definiciones condicionales de un archivo son un solo elemento. Las claves definidas por el build en `configs/USA/overlays.toml` son elementos de configuración. Reconstruir el grafo de dependencias y la worklist para incluirlas:

```sh
venv/bin/python3 tools/refactor/dep_graph.py --build
venv/bin/python3 tools/refactor/dep_graph.py worklist
venv/bin/python3 tools/refactor/find_references.py include/decomp/common.h/PARENT_OF
venv/bin/python3 tools/refactor/rename_item.py <file>/<MACRO> <NEW_MACRO> --dry-run
```

`macro_refs.py` escanea definiciones del proyecto, tokens de reemplazo, pruebas condicionales, `#undef` y usos potenciales en toda rama, más las claves `defines` del manifiesto; excluye comentarios y contenido de strings. La alcanzabilidad de includes limita candidatos pero no resuelve orden de include, expansión condicional, colisiones con el SDK ni tokens fabricados con `#`/`##`: son candidatos léxicos, no usos probados por el parser. Tras inspeccionar referencias y el dry run, `rename_item.py ... --macro-reviewed` aplica un renombrado léxico sin ambigüedad. Los enlaces ambiguos y las claves de configuración del manifiesto requieren ediciones explícitas coordinadas. Los renombrados de macros no ejecutan el pase de prosa C ni de sidecars: revisar aparte comentarios, ensamblador inline, configuración de build, tokens generados y todas las variantes. En cambios manuales, registrar cada identidad con `rename_item.record_rename(root, "local/renames.tsv", "macro", "<file>/<OLD>", "<file>/<NEW>", "<file>", edits)`.

**La ruta de un spec es donde el símbolo se declara**, no donde se usa. Una ruta que no lo declara no puede resolverse, y las herramientas lo dicen solo tras parsear cada unidad de traducción, lo que parece un cuelgue.

**Lo que las herramientas no alcanzan** (ediciones a mano):

- ensamblador escrito a mano bajo un árbol de fuentes (sus etiquetas y símbolos hermanos a los que salta); `--asm` solo escanea el árbol generado. El ensamblador generado nunca se edita: renombrar en el mapa de símbolos y volver a dividir;
- notas de un mapa de símbolos que nombran un símbolo distinto del renombrado;
- ensamblador inline en C (es una relocación, no una referencia parseada);
- referencias a símbolos C alcanzadas a través de una macro (se listan, no se editan: el nombre está escrito en el cuerpo de la macro);
- una referencia que una invocación de macro lleva *como argumento*: el parser la reporta en la invocación. Un símbolo usado así en todas partes no se puede renombrar con la herramienta: la ejecución rechaza el archivo entero con `expected '<old>', found '<other>'`; esos sitios son ediciones a mano y conviene separar el renombrado en edición manual del resto más una ejecución sobre lo que queda;
- prosa fuera del conjunto escaneado, como los archivos de reglas de agentes y docstrings de herramientas.

`rename_item.py` registra funciones, globales, tipos e identidades de macros calificadas en `local/renames.tsv`; un renombrado de campo o parámetro no deja fila, por diseño.

Por qué un parser y no buscar y reemplazar: cientos de tipos no relacionados declaran un miembro con el mismo nombre placeholder, y una función puede declarar el mismo identificador en varios bloques anidados con tipos distintos. Solo la declaración resuelta los distingue; la sustitución de texto edita en silencio el struct equivocado.
