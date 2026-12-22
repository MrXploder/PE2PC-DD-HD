> Rutas relativas a `src/decomp/`.

# Sistema de tareas (modelo de actores)

Los actores del programa son **tareas** cooperativas: un `Task` es un objeto de 0x48 bytes con un callback por fotograma, enlaces opcionales padre/hijo y un modelo TMD o cuerpo de una sola coordenada opcional. No hay lista de entidades aparte: enemigos, interfaz, cámara, memcard, título y overlays de sala se crean igual.

Campos: [`include/main/task_types.h`](../../decomp/include/main/task_types.h). Slots de RAM de overlays donde viven muchos callbacks: [`OVERLAYS.md`](OVERLAYS.md). Nombres: [`NAMING.md`](NAMING.md).

| Área | Código / datos |
|------|----------------|
| Tipos y API | `include/main/task.h`, `src/main/task.c`, `src/main/taskutil.c` |
| Listas extra / spawn en OT | `src/main/otutil.c` (`displaySpawnTaskFromTable`, `displaySpawnTask`, `taskSpawnFromTableOnDefaultList`, `taskSpawnOnDefaultList`) |
| Tick por fotograma | `src/main/gamemain.c` (`_gameMainRunLoop` -> `taskExecDefaultList`) |
| Tablas de bancos | `src/main/textdraw.c` (`gTaskDescBanks`); cada tabla residente define su propia extensión |
| Extras del título | `src/title/title.c`, `gTitleStartupTaskDescriptors` |
| Enemigos | `src/gameplay/scene_runtime.c` (`_enemySpawn`, `enemySpawnFromTable`) |
| Descriptores de pila de interfaz | `src/main/ui.c` (`uiSpawnObject`) |

---

## 1. Ciclo de vida

### 1.1 `Task` (0x48)

Se asigna con `memCalloc(sizeof(Task), 0)` y se inserta en la **lista activa** (la que encabeza `_gTaskActiveList`) por **prioridad**: menor `priority` se ejecuta antes.

| Prioridad | Quién |
|-----------|-------|
| `0x10` | Arranque, memcard |
| `0x18` | Flujo principal |
| `0x20`–`0x2F` | Vista / HUD / parte de la jugabilidad |
| `0x50`–`0x70` | Anexos TMD tipo 1 (banco 7) y efectos de partes sueltas (`effectBurstModelPartTask`) |
| `0xC0` | Actor por defecto |
| `0xE0`–`0xF8` | Dibujo / espera de carga (al final de la lista) |

Padre/hijo es un **anillo de hermanos**: `firstChild` es la cabeza, `nextSibling` recorre el anillo y apunta a sí mismo si es hijo único. `taskKill` ejecuta primero el `exitCallback` de cada hijo (con `parent` limpiado). `taskReparent` desliga una tarea viva de su anillo y la agrega al del nuevo padre conservando su cabeza; reasignar al mismo padre puede cambiar el orden de cierre de los hijos. No cambia la pertenencia a la lista de ejecución.

`work` es un `void*` opaco al almacenamiento del callback. El cierre por defecto pasa un valor no NULL a `memFree`, así que debe venir del heap primario; el callback libera antes los recursos anidados. Un callback con almacenamiento prestado debe limpiar `work` antes del cierre por defecto (las tareas de `actor_503500` usan slots estáticos y lo limpian en su exit handler).

### 1.2 Spawn

```c
Task* taskSpawn(s32 bank, TaskSpawnArg selector, TaskSpawnArg spawnArg1, TaskSpawnArg spawnArg2);
Task* taskSpawnFromTable(TaskDesc* table, s32 index, TaskSpawnArg spawnArg1, TaskSpawnArg spawnArg2);
static Task* _taskSpawnFromDesc(TaskDesc* desc, TaskSpawnArg spawnArg1, TaskSpawnArg spawnArg2, TaskNode* listHead);
```

Para `bank` 0..14, `taskSpawn` usa `gTaskDescBanks[bank][selector.value]` (índice con signo). Todo `bank` negativo usa el descriptor en `selector.pointer`, sin indexar. Ninguna vía valida el selector: el descriptor debe estar vivo y no ser un terminador, y la cabeza de la lista de ejecución seleccionada debe estar inicializada.

Los dos words de carga pasan sin cambios a `Task::spawnArg1` / `spawnArg2`; el callback define su interpretación y la propiedad de lo apuntado. El spawn lee el descriptor de forma síncrona, no guarda su puntero y no ejecuta el callback; una tarea insertada después del cursor del recorrido actual puede ejecutarse en ese mismo recorrido. La tarea es dueña de su cuerpo; el código del callback y la geometría prestada deben seguir cargados mientras se usen. Si falla la asignación o el cuerpo requerido, devuelve NULL sin insertar. Inserta por prioridad ascendente (orden de spawn entre iguales) y deja `exitCallback = taskKill`. Un tipo de cuerpo distinto de cero no reconocido falla; la falta de buffer de primitivas del modelo por sí sola no.

`TaskDesc` (0xC):

| Off | Miembro | Función |
|-----|---------|---------|
| 0x0 | `header.fields.flags` | Byte bajo = tipo de cuerpo (0/1/2); `TASK_DESC_SKIP_AUTO_MODEL_BUFFER` desactiva la asignación automática del buffer de primitivas TMD y su recuperación |
| 0x2 | `header.fields.priority` | Byte bajo copiado a `Task::priority` |
| 0x4 | `callback` | Entrada por fotograma (`Task::callback`) |
| 0x8 | `data.model` / `data.value` | Solo tipo 1: el `TmdSource*` para `modelObjectAttachTmdWithBufferFlags`; otros tipos lo ignoran |

`header.word` lee ambos halfwords como un word little-endian (flags abajo, prioridad arriba). La selección por ubicación compara ese word con prioridad 32 / cuerpo 0 y luego `data.value` con `stage * 10000 + area * 100 + room` o con la clave de área con sala 0. El recorrido termina cuando el halfword completo de flags es `TASK_DESC_END`. `taskSpawnFromTable` recibe un índice con signo sin comprobar.

`TASK_DESC_SKIP_AUTO_MODEL_BUFFER` es el bit 8 (`0x100`) del descriptor. En un cuerpo TMD se traduce al bit 0 (`1`) de creación: deja el buffer de primitivas en NULL y activa la máscara de runtime `TMD_OBJECT_SKIP_AUTO_BUFFER` (`0x04`). El modelo y sus coordenadas sí se asignan. La recuperación de buffer ausente omite el modelo mientras ese bit siga activo; la asignación y liberación explícitas lo ignoran. Otros tipos de cuerpo ignoran la opción.

Tipo de cuerpo (byte bajo de `flags`, guardado en `Task::bodyKind`):

| Tipo | Anexo (`Task::extra`) | Cierre |
|------|-----------------------|--------|
| 0 (`TASK_BODY_NONE`) | sin asignación; `extra.allocation = NULL` | nada que liberar; el cierre normal marca la tarea para recolección, el inmediato la libera |
| 1 (`TASK_BODY_TMD`) | `modelObjectAttachTmdWithBufferFlags(task, data.model, flags)` -> `extra.tmd` | desliga y libera el TMD (el cierre normal espera dos despachos del callback de cuenta atrás) |
| 2 | `modelObjectAttachCoordBody(task)` -> `extra.coordBody` | desliga y libera el cuerpo de coordenadas de inmediato |

`TaskBody` guarda un único puntero; el miembro tipado se elige con `bodyKind`: un modelo posee `partCount` coordenadas, un cuerpo de coordenadas exactamente una. `extra.allocation` da la comprobación de NULL independiente del tipo. Una copia de esta unión solo presta el cuerpo; el cierre no cambia los bits del puntero, así que el marcador de liberación (`bodyKind` 0xFF, `TASK_BODY_RELEASED` privado en `src/main/task.c`) prohíbe seguir accediendo al cuerpo. Marca la tarea como lista para recolección aunque nunca tuviera cuerpo; `TASK_BODY_NONE` es una tarea viva sin cuerpo, que aún puede tener `work` e hijos, y un anexo posterior exitoso reemplaza ese tipo.

Si el anexo falla, el spawn devuelve NULL y libera el `Task`.

### 1.3 Tick

`_gameMainRunLoop` reconstruye la OT y luego ejecuta `taskExecDefaultList()` (recorre y selecciona `gTaskDefaultList`). Tras el `callback` de cada nodo se comprueba:

- `gDisplayState.stopTaskWalk == 1`: aborta el resto de la lista en ese fotograma (el flujo principal lo usa tras destruir el mundo y reaparecer).
- `bodyKind == TASK_BODY_RELEASED` (0xFF): desliga y hace `memFree` del nodo, y continúa. El callback puede poner el marcador en el mismo recorrido. Una petición de parada tiene precedencia y deja el nodo marcado para otro recorrido.

`taskExecList` es el mismo recorrido sobre una lista arbitraria. `taskExecListForPriority(list, pri)` solo ejecuta callbacks de nodos con `priority == pri & 0xFF` (la carga de escenario usa `0x62`), pero comprueba la liberación en todos. `taskCallExitForPriority` hace la misma recolección tras despachar los exit callbacks seleccionados.

Los recorridos sin filtro dejan su cabeza seleccionada; los filtrados guardan y restauran la selección previa, también tras una parada. Los callbacks deben restaurar los cambios temporales de lista para que el desligado de la cola use la cabeza dueña. Los recorridos leen el enlace siguiente tras el despacho: lo insertado después del cursor corre en el mismo recorrido, lo insertado antes espera al siguiente. El recorrido por defecto ignora el parámetro `unusedListHead` de su definición; su declaración privada queda sin prototipo porque el bucle principal no pasa argumento y la ruta de display pasa la cabeza por defecto, y ambas secuencias de llamada deben coincidir.

`taskCallExit` despacha el exit handler instalado; no marca ni libera la tarea por sí mismo, pero el handler puede liberarla de inmediato. El recorrido de salida filtrado aún lee `bodyKind` y el enlace siguiente del cursor después, salvo parada; por eso las salidas inmediatas de granadas requieren que esos bytes sigan intactos hasta avanzar (el `free` del heap primario conserva el contenido, pero el callback no debe reutilizarlo antes de esa lectura). La recolección de una tarea marcada guarda su sucesora antes de desligar y liberar.

### 1.4 Cierre

`taskKill` es también el `exitCallback` por defecto:

1. Desliga a los hijos y llama al `exitCallback` de cada uno.
2. Se desliga del anillo del padre.
3. Libera `work` si existe.
4. Cierra `extra` según `bodyKind`; libera los cuerpos de inmediato si `gDisplayState.immediateTaskFree` está activo.
5. Normalmente marca las tareas sin modelo con `bodyKind = 0xFF` en esta llamada; los modelos reciben la marca al terminar su cuenta atrás. Un recorrido puede recolectar la tarea marcada tras el callback, salvo que una parada termine antes el recorrido. La ruta inmediata desliga y libera la tarea en esta llamada sin marcarla.

El cierre normal de tipo 1 instala `taskCountdownCallback` con `killCountdown` 2 en vez de liberar el modelo en esa llamada; el callback desliga y libera el modelo en el despacho que deja cero y luego marca `bodyKind` 0xFF. El cierre normal instala `taskNoopCallback` como `exitCallback` para evitar limpiezas repetidas; en tipos 0/2 también reemplaza `callback` por ese handler inerte y marca `bodyKind` en la misma llamada.

La tarea debe estar viva y sin cierre previo. Un `taskKill` directo ignora cualquier exit handler de reemplazo, así que antes hay que liberar recursos anidados y limpiar el `work` prestado. Los punteros de `work` y cuerpo liberados no se limpian. La liberación inmediata de la última tarea de una lista exige que sea `gTaskDefaultList`, también cuando viene del exit handler de un hijo: el desligado actualiza la cola de esa cabeza sea cual sea la lista seleccionada. Se restaura la selección previa. Los exit handlers de hijos deben preservar al hermano sucesor hasta la lectura posterior del padre, también al liberarse de inmediato; no se debe acceder a una tarea tras su liberación inmediata.

`taskRequestKill(task, result)` pone `status = 0xFF`, guarda el resultado con signo en `extraState.value` e instala `taskNoopCallback` para suspender las actualizaciones. Limpia el padre de cada hijo, despacha su exit handler (con el mismo contrato de lectura posterior) y limpia `firstChild`. No toca los recursos de la tarea, su relación con el padre ni su lista, y no despacha su propio exit handler.

`taskPollKill(task, resultOut)` devuelve false, sin cambiar la salida ni despachar nada, salvo que `status` sea 0xFF. Si lo es, copia el resultado a `resultOut` (si no es NULL) antes de llamar al `exitCallback` actual y devuelve true. El booleano indica que se despachó la salida, no el resultado guardado ni la liberación completa: un handler propio puede retener la tarea y el cierre de modelo por defecto sigue diferido. `status` no cambia. Tras un éxito no se debe seguir sondeando: una salida inmediata pudo liberar la tarea. Ambas funciones requieren una tarea viva no NULL y exit handlers cargados.

### 1.5 Listas

| Lista | Función |
|-------|---------|
| `gTaskDefaultList` | Cabeza residente de la lista de ejecución por defecto, ordenada por prioridad; se inicializa y selecciona en el arranque y en el reinicio de sesión |
| `_gTaskActiveList` | Puntero privado prestado que elige la cabeza usada para spawn y desligado de cola |
| `gDisplayTaskList` | Lista de presentación propia de las tareas. `displaySpawnTaskFromTable` / `displaySpawnTask` configuran dos OT de 64 tags y la arena estática de primitivas, inicializan y seleccionan la lista, crean la tarea y restauran la selección previa |

Ambos spawners de display devuelven NULL sin cambios cuando el bucle principal no controla la presentación. Un spawn exitoso selecciona la presentación propia y solicita el modo OT mínimo; el callback corre en un recorrido de presentación posterior. Si falla la asignación o el cuerpo, la propiedad y el modo pendiente no cambian, pero la configuración de buffers y la lista de display vacía permanecen. La forma por tabla usa un índice sin comprobar; la forma por banco sigue el contrato de `taskSpawn`.

`taskSpawnFromTableOnDefaultList` / `taskSpawnOnDefaultList` cambian temporalmente `_gTaskActiveList` a la lista por defecto para que un spawn desde otra lista caiga en el recorrido principal.

`gTaskDefaultList` debe inicializarse antes de crear tareas: su BSS en cero no tiene cola autoapuntada. Reiniciarla descarta los enlaces sin invocar exit callbacks ni liberar; el arranque y el reinicio de sesión lo acompañan de una reinicialización del heap. La selección presta una `TaskNode` de cabeza viva e inicializada, sin poseerla ni a sus tareas; antes de inicializar es NULL. Una lista vacía tiene cabeza con `next == NULL` y `prev` apuntando a la cabeza. Inicializar una lista la selecciona. Otros cambios temporales usan `taskGetActiveList` / `taskSetActiveList`. Elegir una cabeza cambia el contexto de spawn y desligado sin mover tareas entre listas.

---

## 2. `gTaskDescBanks`

15 punteros (0x3C bytes en `0x8005EF74`). Los bancos **11–13 son alias del banco 2**. Hay **996** descriptores sin duplicados (~1047 contando alias); unos 155 son marcadores `taskKill` y 13 son NULL.

| Banco | Símbolo | n | Contenido |
|-------|---------|--:|-----------|
| 0 | `_gTaskSystemDescs` | 39 | Sistema: arranque, título, flujo, memcard, vista, HUD |
| 1 | `gTaskBank1Descs` | 51 | Enemigos / coordenadas de sala / ayudas TMD + `0x807xxxxx` overlay |
| 2 (=11–13) | `gTaskBank2Descs` | 17 | Reproducción CAP, scripts de pad, tareas de sala, efectos de partes de modelo y un callback de desarrollo |
| 3 | `gTaskBank3Descs` | 8 | Cuatro stubs `taskKill` + cuatro `0x807xxxxx` |
| 4 | `gTaskBank4Descs` | 9 | Stubs + TMD / overlay |
| 5 | `gTaskBank5Descs` | 5 | Stubs + `taskDebugLaunchCallback` + un overlay |
| 6 | `gEffectTaskDescriptors` | **667** | Efectos residentes y callbacks de tareas de overlays cargados |
| 7 | `gTaskBank7Descs` | 164 | Cuerpos de personaje, anexos de mano/arma, proyectiles, compañeros y objetos de escenario |
| 8 | `gTaskBank8Descs` | 6 | Stubs + `effectBurstModelPartTask` compartido |
| 9 | `gTaskBank9Descs` | 19 | FX / espera: sacudida, fundido de volumen y de sonido, espera de fin |
| 10 | `gEffectBurstTaskDescriptors` | 6 | Stubs + `effectBurstModelPartTask`; los actores fijan el modelo del último descriptor |
| 14 | `gTaskBank14Descs` | 5 | Slots de cierre sin cuerpo 0..3; el slot 4 apunta a RAM de desarrollo, rol sin probar |

Los callbacks caen en cuatro ventanas:

| Rango | Residente |
|-------|-----------|
| `0x8001xxxx`–`0x800937FF` | Ejecutable principal |
| `0x80093800`–`0x80115769` | Overlay de jugabilidad *o* de título |
| `0x80115770`+ | Overlays de personaje / arma / actor / **sala** ([`OVERLAYS.md`](OVERLAYS.md) §2) |
| `0x807xxxxx` | Overlay importado, sin código fuente en este árbol |

`effectBurstModelPartTask` es el efecto de parte de modelo suelta reutilizado en los bancos 1, 2, 4, 6, 8 y 10 (y los alias del 2): hace rodar, rebotar y atenuar o colapsar un modelo dado por el descriptor, con un `EffectWork` propio en `spawnArg2`. La entrada 6 del banco 2 no pide cuerpo ni da modelo, así que no aporta el cuerpo TMD que el callback requiere.

---

## 3. Banco 0: sistema

Se crea con `taskSpawn(0, type, spawnArg1, spawnArg2)`.

| Tipo | Pri | Callback | Notas |
|------|-----|----------|-------|
| `00` | `C0` | `taskNoopCallback` | Handler inerte; también suprime actualizaciones y cierres repetidos |
| `01` | `C0` | `taskCountdownCallback` | Decrementa `killCountdown` (con signo); en cero libera el cuerpo y marca para recolección |
| `02` | `C0` | `titleScreenTask` | Máquina de fases del título. Lo crean `_uiVibrationOptionsTask`, el flujo principal y el título; `spawnArg1` `0x80000000` omite el TILE de fundido |
| `03` | `C0` | `gameFlowLaunchSessionTask` | Preparación del lanzamiento: `spawnArg1` 0 reinicia el progreso de partida nueva conservando la vibración, 2 restaura una demo tras su carga, otros valores conservan la partida viva. Reinicia recursos de sesión y encola el slot 9. También entrada de `_gTitleMenuTaskSlots` |
| `04` | `C0` | `gameFlowLoadDialogTask` | Carga desde memcard: reinicio, crear/esperar/cerrar el diálogo y volver al título o iniciar la sesión cargada. También entrada de `_gTitleMenuTaskSlots` |
| `05` | `C0` | `_uiVibrationOptionsTask` | Abre el panel de opciones solo de vibración, espera confirmar/cancelar y diez ticks de cierre, y crea el aviso del título con retardo de doce callbacks. También entrada de `_gTitleMenuTaskSlots` |
| `06` | `C0` | `titleExitTask` | Despacha el exit handler instalado de la tarea (inicialmente `taskKill`). También entrada de `_gTitleMenuTaskSlots`; requiere el overlay de título |
| `07` | `C0` | `taskKill` | Sin uso |
| `08` | `00` | NULL | Sin uso |
| `09` | `18` | `gameFlowStartSessionTask` | Inicio de sesión: restaura la ubicación de la partida viva, espera el disco requerido, encola la carga inicial y cede cuando la cola de CD se vacía |
| `0A` | `10` | `mcSaveDialogTask` | Diálogo de guardado en memcard |
| `0B` | `10` | `mcLoadDialogTask` | Diálogo de carga y selección de archivo |
| `0C` | `C0` | `func_80036A1C` | Despachador del menú de memcard (`mcmenu.c`) |
| `0D` | `10` | `_bootStartTitleTask` | Sube paletas de texto, selecciona framebuffers por defecto, limpia el estado de sesión, crea `gTitleStartupTaskDescriptors[0]` y se destruye. El arranque en frío lo encola tras su fundido de imagen |
| `0E` | `2F` | `viewApplyCoordTask` | Tipo **2** (cuerpo de coordenadas). Despachador de jugabilidad |
| `0F` | `2F` | `viewApplyCameraTask` | Cámara / vista. `viewQueueCamera` / `viewQueueCurrentCameraAndPackets` |
| `10` | `40` | `loadingRoomResourcesTask` | Colisión de sala, refresco de vista y recorte; el despacho congelado suprime el fondo |
| `11` | `28` | `gameFlowReloadSessionTask` | Recarga desde la partida viva: salida de combate, retención de display, reconstrucción de recursos; el primer argumento elige el manejo de display y puede omitir el escape de batalla |
| `12` | `10` | `mcSaveDialogTask` | Igual que `0A` |
| `13` | `10` | `mcLoadDialogTask` | Igual que `0B` |
| `14` | `1F` | `directionTask` | Tarea de disparador de dirección (`area_transitions.c`) |
| `15` | `C0` | `taskKill` | Sin uso |
| `16` | `30` | `viewTransitionGateTask` | Vigila cambios de vista guardada, admite la carga de vista y condiciona la disponibilidad con una retención de menú de dos actualizaciones |
| `17` | `2F` | `spriteAllocateViewCachedPacketsTask` | Asigna e inicializa los dos buffers de sprites en caché de la vista de sala y se destruye; se crea al terminar la carga de imagen de vista |
| `18` | `C0` | `taskExitCallback` | Despacha el exit handler actual de la tarea |
| `19` | `C0` | `0x807011D8` | Overlay de escenario, no está en este árbol |
| `1A` | `E0` | `modelObjectDrawTemporaryListsTask` | Compone las listas temporales de modelos/cuerpos de coordenadas vivos y dibuja los activos en `gGpuCurrentOt` seleccionada; ignora el argumento. Se crea como `_gModelObjectTemporaryDrawTask` mientras las listas previas están guardadas |
| `1B` | `D0` | `spriteViewTask` | Selecciona el fondo de la vista y enlaza los sprites en caché cada fotograma; se congela con el despacho de objetos de sala. Es padre de la tarea de objetos de sala |
| `1C` | `2F` | `loadingSessionLoadTask` | Carga de recursos de sesión en ocho fases e inicio de sala |
| `1D` | `18` | `playClockTask` | Tiempo de partida/HUD, presentación de muerte y reinicio de sesión; seis estados |
| `1E` | `F8` | `loadingViewLoadTask` | Carga de recursos/imagen de vista en seis estados; al terminar reanuda el bucle principal o publica la disponibilidad de escena según el modo de spawn |
| `1F` | `10` | `bootColdStartTask` | Arranque en frío: descubrimiento ISO/HED, decodificación de INIT.BS y fundidos, y retención mínima de 90 callbacks mientras carga el archivo 1 de la etapa cero; luego slot 0D. Lo elige `_gameMainSpawnStartupTask` con contador de inicialización 1 |
| `20` | `10` | `bootReloadTitleTask` | Encola el archivo 1 de la etapa cero con la pantalla oculta, espera CD libre y crea directamente `gTitleStartupTaskDescriptors[0]`. Lo elige `_gameMainSpawnStartupTask` tras la primera inicialización |
| `21` | `2F` | `fadeResumeSessionTask` | Mantiene negro, revela la sesión cargada y libera las retenciones de display/pausa (`companion_load.c`) |
| `22` | `F8` | NULL | Sin uso |
| `23` | `C0` | `0x80701400` | Overlay de escenario, no está en este árbol |
| `24` | `2F` | NULL | Sin uso |
| `25` | `F8` | `viewCommitIndexTask` | Confirma el índice de vista (byte bajo) en la sesión y la partida viva; se destruye |
| `26` | `F8` | `loadingRestoreViewGraphicsTask` | Restaura paquetes de modelo/sprite, se destruye y reanuda la presentación del bucle principal |

`_gTitleMenuTaskSlots` (6 words) es `{6, 6, 3, 4, 5, 6}`: tipos del banco 0 que `_titleUpdateScreenTask` crea al confirmar.

---

## 4. Banco 9: FX / espera

| Tipo | Pri | Callback | Notas |
|------|-----|----------|-------|
| `00`–`05`, `09`–`0A`, `0F`–`10` | `C0`/`20` | `taskKill` o NULL | Sin uso |
| `06` | `80` | `capControlTask` | Controlador CAP persistente: inicializa, reubica/actualiza y sale |
| `07` | `20` | `evsInterpreterTask` | Intérprete de scripts de eventos; toma prestado el flujo de comandos de spawnArg2 y una retención de display |
| `08` | `80` | `capHudSlideTask` | Deslizamiento de HP/MP en escenas demo CAP; `spawnArg1.value` es -1 para ocultar, +1 para volver; handle vivo `_gCapHudSlideTask` |
| `0B` | `80` | `capActionPromptExitTask` | Toma prestado `CapActionRequest*` en `spawnArg2`, inicia el aviso de objeto/guardado, pide salir del modo de escenario y se destruye cuando `done` es distinto de cero |
| `0C` | `20` | `evsScreenShakeTask` | Sacudida vertical; `spawnArg2.value` empaquetado: amplitud con signo sobre el bit 7 y semiduración (1..255) en el byte bajo |
| `0D` | `20` | `evsMusicVolumeFadeTask` | `spawnArg2` es `_EvsMusicVolumeFade*` (nivel objetivo + duración del volumen de música) |
| `0E` | `20` | `evsSoundAttenuationFadeTask` | `spawnArg2` es `_EvsSoundAttenuationFade*` (atenuación de un sonido: objetivo + duración) |
| `11` | `20` | `objectTaskRoomTask` | Selecciona la tarea de sala/área actual; queda inactiva como receptora de mensajes de sala si ningún descriptor coincide |
| `12` | `20` | NULL, `flags = 0xFFFF` | Centinela |

`CapActionRequest` se comparte con la reproducción CAP y está en `src/gameplay/cap.h`. Las demás estructuras de carga viven con su único consumidor: `_EvsMusicVolumeFade` / `_EvsSoundAttenuationFade` en `src/gameplay/evs_scripts.c`.

---

## 5. Otros bancos

### Banco 2: subtítulos, pad, scripts (alias 11–13)

| Tipo | Callback | Notas |
|------|----------|-------|
| `07` | `capPlaybackTask` | **Subtítulos / diálogo.** El arranque en el sitio guarda `taskSpawn(2, 7, …)` en `gCapPlaybackTask`; el arranque en cola guarda NULL desde `displayQueueModeTask(taskGetDesc(2, 7), …)` |
| `0B` | `padScriptBinaryMotorHoldTask` | `_padScriptSpawnBinaryMotorHold`: vibración binaria del puerto 0, fotogramas restantes del script en `spawnArg1.value` |
| `0C` | `padScriptVariableMotorRampTask` | `padScriptSpawnVariableMotorRamp`: rampa de intensidad Q8 del motor variable del puerto 0, bloque de trabajo propio en `work` |
| `0D` | `padScriptTask` | Intérprete de vibración de dos carriles; arreglos de comandos y segmentos prestados dentro del trabajo propio |
| `06`, `10` | `effectBurstModelPartTask` | Parte de modelo suelta; `06` no tiene cuerpo/modelo del descriptor, `10` pide un TMD |
| `04` | `0x807257A0` | Overlay de escenario |
| `08`–`0A`, `0E`–`0F` | `0x8017xxxx` / `0x8018xxxx` | Overlay de sala |

### Banco 1: enemigos + overlay

Con nombre: `enemyTeardownDelayTask` (`0xB`), `worldCoordUpdateRoomLightsTask` (`0xF`, luces de sala), `worldCoordPlayerLightingTask` (`0x10`, luces de jugador/compañero), `tmdReleaseAttachedBuffersTask` (`0x21`), `tmdRestoreAttachedBuffersTask` (`0x22`), `fadeDisplayTransitionTask` (`0x27`). El resto es `taskKill`, `func_*` o `0x807xxxxx` (muchos de tipo 1 con `data.model = 0x8075BED4`).

`tmdReleaseAttachedBuffersTask` ejecuta un estado por despacho: oculta los modelos anexos del dibujo activo (0), libera sus buffers de primitivas (1) y destruye la tarea sin cuerpo (2). Los dos primeros avanzan una vez y recorren por separado la lista actual de modelos anexos. Modelos y coordenadas siguen anexos; los usuarios de los buffers, incluida la GPU, deben terminar antes del estado 1.

`_enemySpawn(bank, selector, spawnArg, parent)` es `taskSpawn` más una asignación `Enemy` en el heap primario en `spawnArg2.pointer` (`_enemyAllocateWork`). `enemyTaskExit` la libera antes del cierre por defecto.

### Banco 6: 667 descriptores de efectos y tareas de overlay

`gEffectTaskDescriptors` (residente en jugabilidad) combina callbacks de efectos residentes con entradas de overlays de sala, actor, arma y PE. Cada slot elige cuerpo, prioridad, callback y fuente de modelo opcional. Entradas residentes de efectos de pantalla con nombre: `_effectStatusScreenTintTaskF` (0xF) y `_effectDarknessScreenDimTaskE8` (0xE8). Los callbacks de overlay exigen que su paquete siga cargado mientras vivan la tarea y sus recursos prestados; la dirección de carga por sí sola no determina qué paquete es el dueño.

### Banco 7: anexos TMD equipados

~80 stubs `taskKill`; el resto son de tipo 1, prioridad `0x50`/`0x52`, callback normalmente `modelObjectChildTask` (residente en jugabilidad) y `data.model` un `TmdSource*` en RAM de overlays de arma/actor (`0x8011xxxx`, `0x8016xxxx`, `0x8018xxxx`). `src/gameplay/player_actor.c` los crea con `taskSpawn(7, type, …)` al equipar un actor y luego reescribe `parent` y los enlaces de coordenadas TMD.

### Bancos 3, 4, 5, 8, 10, 14

Slots de relleno más algunos callbacks de overlay o TMD compartido. El tipo `1` del banco 5 es `taskDebugLaunchCallback` (`taskutil.c`): con `gDisplayState.debugMode` distinto de cero pide el descriptor 0 mediante una vista `TaskDesc*` de la dirección de depuración externa `0x80725C54`, con ambos words de carga en cero. Luego destruye su propia tarea, también si el spawn falla o la depuración está desactivada. La imagen de depuración y el contenido del descriptor no están probados.

---

## 6. Tablas fuera de los bancos

También son actores reales, pero no pasan por `gTaskDescBanks`.

| Tabla | Callback / función |
|-------|--------------------|
| `gTitleStartupTaskDescriptors[0]` | `_titleStartupTask` |
| `gTitleStartupTaskDescriptors[1]` | `_titleIntroMovieTask` (`displaySpawnTaskFromTable`) |
| `_gStageModeControllerTaskDesc` | `_stageModeControllerTask`: entrada de modo en cola en 6 fases, peticiones de transición, recarga de recursos y reanudación de película; un fundido gris sigue a cada despacho |
| `gStageMusicTaskDesc` | `_stageMusicTask`: cargador de música residente de cuatro estados, con modos de petición ordinario/entrada de área/cuenta atrás/solo carga |
| `_gDisplayMenuTaskDesc` | `menuRootTask`: raíz del menú de jugabilidad encolada por peticiones de modo de display residentes |
| `_gStageTransitionState->taskDesc` | Tabla de descriptores por escenario; `_stageSpawnModeTask` crea el índice 0 |
| `D_80725C54` | Vista de descriptor en la dirección de depuración externa, desde `taskDebugLaunchCallback`; almacenamiento sin probar |
| `gLoadingRestartPresentationTaskDesc`, `gCapPlaybackTaskDescriptors`, `D_80115D9C`, `D_80119218`, `gEndingCreditsTaskDescriptors`, `gEffectPlayerBodyHitTaskDescriptors`, `D_80183824`, … | Tablas de jugabilidad / slots de guardado / enemigos (`sceneStartRoomTasks` elige las tareas de inicio de sala según el escenario/área de la partida viva) |
| `TaskDesc` en pila | `uiSpawnObject` copia `UiObjectDesc.taskFlags`, `taskPriority` y `taskDataValue`; el callback de la tarea despacha el panel, que conserva `contentCallback` |

`taskGetDesc(bank, index)` presta `gTaskDescBanks[bank][index]` sin copiar el descriptor ni crear tarea. El banco (sin signo) debe estar en 0..14 y el índice (sin signo) debe caer en la tabla; no se comprueba ninguno. Los bancos 11..13 comparten la tabla del 2, así que sus punteros se solapan. Quien lo llama mantiene la tabla cargada y excluye los terminadores al crear tareas. `displayQueueModeTask` lo usa para encolar una entrada de banco sin crearla en la lista de ejecución seleccionada.

---

## 7. Estado asociado a una tarea

El `Task` es el actor; cada sistema guarda su estado en los slots libres (ver [`include/main/task.h`](../../decomp/include/main/task.h)):

| Slot | Contenido típico |
|------|------------------|
| `extra` | `TmdObject*` (tipo 1) o cuerpo de coordenadas (tipo 2) |
| `spawnArg2` | `Enemy*`, `UiObject*`, `_EvsMusicVolumeFade*`, `_EvsSoundAttenuationFade*`, `CapActionRequest*`, registro de vista, … |
| `work` | `void*` opaco al trabajo del callback; el cierre por defecto libera el almacenamiento no NULL del heap primario |
| `msgTable` | `const void*` prestado a registros id/handler; los callbacks tienen firmas propias de cada receptor |
| `state` | Índice del despachador (`TaskFuncTable3`–`8` copiadas a la pila) |
| `status` | Byte propio de la tarea: id de aviso, de curso o valor del padre copiado hacia abajo. `0xFF` es la petición de parada |
| `killCountdown` | Temporizador de fotogramas propio; retardo de cierre mientras se libera |
| `extraState` | Carga que lleva la tarea; `taskPollKill` la devuelve con la petición de parada |

Las tablas de mensajes usan un word de id seguido de la dirección del handler, pero la cantidad de parámetros, tipos de carga y de retorno varían. `taskMessageDispatch` lee mediante una vista const `TaskMessageEntry` y pasa cuatro words de ABI. Quien llama debe usar un id soportado por el receptor o una tabla con el terminador `TASK_MESSAGE_TABLE_END` (`0x7FFFFFFF`); algunas tablas instaladas no lo tienen. Ese id reservado nunca debe despacharse. La tarea toma prestada la tabla y nunca la libera.

`gameSetTaskSlot` / `gameGetTaskSlot` (`GameSession::ptrSlots`) dan 16 registros de tareas prestadas, independientes de las listas de ejecución. Los índices del getter son elementos 0..15 sin comprobar; un registro vacío devuelve `NULL`. El registro no mantiene viva la tarea ni se limpia al salir. Los spawns de jugador y compañero se registran de inmediato, antes de que su primer tick los publique en `gPlayerActorTasks`. `gameClearTaskSlots` limpia los 16 sin despachar handlers ni liberar tareas; el reinicio de sesión lo hace antes de descartar la lista y el heap.
