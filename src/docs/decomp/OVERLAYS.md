> Rutas relativas a `src/decomp/`.

# Overlays (`.pe2pkg`)

Qué son los 448 paquetes únicos: slots de RAM, codificación de ids de archivo de la etapa 0, sala vs actor vs arma vs menú, y dónde viven mallas y clips. Derivado de `stages.json` USA, los `pe2pkg/` / `pe2img/` inflados y el código (`fs.c`, `loadui.c`, `stage.c`, `tmd.c`, `scene_runtime.c` de gameplay).

Relacionados: empaquetado de chunks en disco en [`ASSET_FORMATS.md`](ASSET_FORMATS.md); flujo de modelos en [`TMD_FORMAT.md`](TMD_FORMAT.md); reproductor de animación en `src/gameplay/scene_runtime.c` / `include/gameplay/animation.h`; lista cooperativa de actores en [`TASKS.md`](TASKS.md) (los callbacks del banco 6 viven en el slot del overlay de sala).

| Área | Código / datos |
|------|-------------|
| Direcciones de carga | `assets/USA/stages.json` (`type: room_pkg`, `load_addr`) |
| Árbol de archivos / ids | `tools/peassets/asset_data.py` (`TREE`) |
| Búsqueda de archivos en CD | `src/main/fs.c` (`fsLoadFile`, `_fsStage0HeaderReadyCallback`) |
| Entrada a sala | `src/main/stage.c` (`_stageBeginModeExitLoad`), `src/main/loadui.c` (`cdCmdEnqueueDisplayResource`) |
| Cuerpos inflados | `assets/USA/pe2pkg/` (decodificados con LZSS); en disco, `raw/pe2pkg/` |
| Flujo de modelo | `_tmdResolveSourceDrawHandlers` / `tmdBuildBufferHalf` |
| Reproductor de animación | `AnimationContext` / `AnimationSlot` / `AnimationSet` (`scene_runtime.c`) |

No hay tipo de chunk propio para modelos ni animaciones: ambos viven dentro del mismo `.pe2pkg`, como código o *en lugar* de código. Las texturas son `.pe2img` / `.pe2clut` hermanos en el mismo archivo de la etapa 0.

---

## 1. Dos mundos: etapa 0 vs etapas 1-5

| Contenedor | Qué es un "archivo" | Rol del overlay |
|-----------|------------------|--------------|
| **STAGE0** | Biblioteca plana, ids codificados como dígitos en base 100 | Cambios globales: gameplay/título, personaje, armas, actores, mapas, menús |
| **STAGE1-5** | **Carpetas** (una sala cada una) | Overlay de script por sala en una sola dirección |

En la etapa cero, un `CdCmdEntry` de `include/main/fs_types.h` identifica un archivo como `fileGroup * 10000 + args.file.fileIdHundreds * 100 + fileIndex`. Los otros tres bytes de `args.file` guardan el modo de carga y los offsets de imagen con signo. `fsLoadFile` hace switch sobre `fileKey->fileGroup` (las decenas de millar, lugar / categoría). Las categorías `0`-`5` y `90` tienen tablas dedicadas; las demás con ids completos de al menos 100000 (`10`, `20`, `30`, `40`, `80`, ...) pasan por `_gFsStage0FullIdFiles` con `fileId = fileKey->fileGroup*10000 + fileKey->fileIdHundreds*100 + fileKey->fileIndex`.

`_gFsLoadBank = fileKey->fileGroup / 10` es el dígito alto de "banco" usado al buscar esos ids mayores.

---

## 2. Mapa de RAM (residente de gameplay)

Los slots se empaquetan seguidos en RAM alta. Título y gameplay comparten `0x80093800` (gana el cargado). Los demás pueden coexistir:

| Dirección | Ocupante | Tamaño inflado típico | Notas |
|---------|----------|----------------------:|-------|
| `0x80093800` | **gameplay** *o* **título** | 520 KiB / 5.2 KiB | Gameplay termina en `0x80115769` |
| `0x80115770` | Vestuario del personaje (`10200`-`10600`); también bonus de repetición `21000` | ~30 KiB | Empieza donde termina gameplay |
| `0x8011D1C0` | Arma equipada (`10301`-`10332`) | ~50-70 KiB | |
| `0x8012EF30` | Ayudante de imagen de mapa **o** efecto PE | 0.5-12 KiB | Mutuamente excluyentes |
| `0x80131E20` | Slot de actor 1 (`1xxxxx`) | ~50-90 KiB | Stride `0x18000` al siguiente slot |
| `0x80149E20` | Slot de actor 2 (`2xxxxx`) | igual | `slot1 + 0x18000` |
| `0x80161E20` | Slot de actor 3 (`3xxxxx`) | igual | `slot2 + 0x18000` |
| `0x80167A70` | Personaje principal (`800101`-`800105`) | ~55 KiB | |
| `0x80179950` | UI de mapa de área / nombres de sala (`900000`-`900005`) | ~10-15 KiB | Termina en `0x8017D5BC` |
| `0x8017D5C0` | **Overlay de sala** (etapas 1-5) | ~12-40 KiB típico | |
| justo tras esa sala | `.pe2bundle` de la sala (paletas y diálogo) | por sala | p. ej. el overlay de `stage1/101` mide `0xB35C` bytes, bundle en `0x80188920` |
| `0x801D4000` | Opciones (`20100`) | ~8 KiB | Solo con el menú abierto |
| `0x801D6000` | Tabla de nombres (`20600`, §5.9) | ~1.4 KiB | |

El dígito inicial de un paquete no es su slot: todo actor `4xxxxx`, `5xxxxx` y `6xxxxx` se enlaza para el **slot 1** (`0x80131E20`), y `800100`-`800300` para el **slot 3**. Los slots de actor vacíos son stubs de 4 bytes para que el id siga resolviendo.

---

## 3. Layout de un paquete (sin cabecera PS-X EXE)

Título / gameplay y los paquetes de sala/actor comparten el mismo orden plano:

```text
[cabecera / rodata]   tablas de punteros a función, jtbls, cadenas
[.text]               primer prólogo real ... último jr $ra + delay
[datos finales]       scripts, flujos TMD, tablas de clips, restos
```

Algunos paquetes son **solo datos** (vestuarios del personaje, tres del personaje principal, la mayoría de armas): sin `addiu $sp` / `jr $ra`. La cabecera es entonces un esqueleto / tabla, no una lista de funciones de tarea.

La palabra 0 es un id, no un conteo de punteros:

| Familia | Palabra 0 |
|--------|--------|
| Título | `5` (luego 5 punteros a tablas de fase) |
| Gameplay | `4` |
| Vestuario del personaje | cantidad de huesos (`46`, `44`, `41`, `7`) |
| Arma `10301`-`10332` | `8` ... `0x27` |
| Actor `100300` | `0x58` (la copia reubicada `200300` usa `0xB1`) |
| Sala `stage1/101` ... `2101` | `0x11D` ... `0x131` (monótono por sala) |
| UI de mapa `900000`-`900005` | `0x118` ... `0x11C` |
| Efectos PE `501xx` | `0x30`-`0x3E`, un valor por hechizo / objeto |

---

## 4. Etapas 1-5: overlays de sala

### 4.1 Carpeta = sala

Cada carpeta STAGE1-5 es una sala. **`file0` es el bundle de la sala**, no solo el overlay:

| Chunk | Rol |
|-------|------|
| `*.spk` (a menudo dos) | Banco de música / efectos |
| `*.pe2img` / `*.pe2clut` | Texturas extra de la sala |
| **`.pe2pkg` @ `0x8017D5C0`** | Script / estado local de la sala |
| **`.pe2bundle`** | Bundle de recursos (paletas de vista, diálogo), pegado al final del overlay |

`file1`, `file2`, ... son sobre todo **fondos `.bs` por ángulo de cámara** (320x240) más alguna imagen extra. Las salas suelen tener 4-12 archivos; unas pocas pasan de 40. Los 168 overlays de sala cargan en **`0x8017D5C0`**, uno por carpeta, todos con binarios únicos.

**Nombres de sala.** Los overlays de UI de mapa llevan un pool empaquetado de nombres, indexado **posicionalmente contra las carpetas de la etapa en orden**: el nombre *i* es la *i*-ésima carpeta, no la carpeta `<i>01`. Dos etapas contienen más de un área y el cambio de área cae justo donde corresponde (etapa 1: carpetas `101`-`1701` y luego `1801`+; etapa 5: `101`-`601` y luego `701`+).

La alineación puede tener **huecos interiores**: una sala sin celda de mapa consume una carpeta pero ningún nombre, y desplaza todos los siguientes. Nada en un paquete marca esa sala, así que no se detecta con una sola etapa (la etapa 1 tiene uno en `1801`). Las etapas 2 y 3 son la misma zona de día y de noche: las salas de la 3 son las de la 2 **menos la sala 4**, y el pool diurno es una **subsecuencia** exacta del nocturno; la combinación fija la alineación de ambas. En la etapa 4 los 35 nombres corresponden uno a uno a sus primeras 35 salas; las salas 36-49 quedan fuera del pool y su nombre viene de otra etapa o de ningún mapa.

Una sala se nombra por **lo que es**, no por si un mapa la rotula. Los paquetes se nombran `<area>_<sala>` (`acropolis_cafeteria`, `dryfield_night_motel_loft`, `neo_ark_island`), con el piso intercalado cuando un área tiene varios (`shelter_b2_main_corridor`). **156 de 168** tienen nombre. Cada entrada del manifiesto cuyo nombre viene de fuera de su propia etapa lleva un `note` con el origen; las salas diurnas sin rótulo llevan `day_unlabelled = true`. Las 12 restantes son salas de escena o únicas que ningún mapa nombra: conservan `<area>_r<nn>` y lo dicen en un `note`.

La ruta de transición de pantalla llama a `cdCmdEnqueueDisplayResource(0, 0, CD_COMMAND_DISPLAY_LOAD_SEEK_CURRENT_VIEW)` (`stage.c` / gameplay). Con un seek de vista pendiente, pide buscar la vista mapeada del área/etapa activa en la carpeta de la variante de sprites; no lee ningún payload de sala y un comando de audio de escena en la cabeza del anillo puede suprimirlo.

### 4.2 Tamaño (inflado = payload en RAM)

168 salas, USA: media 28.21 KiB inflado (16.30 KiB LZSS en disco), mediana 25.49 KiB, mínimo 0.47 KiB (`stage1/2101`), máximo 114.38 KiB (`stage1/501`), total 4.63 MiB (2.67 MiB en disco). Las cifras de sectores en disco se redondean a 2 KiB y no son el overlay decodificado.

### 4.3 Código vs datos

El tramo MIPS va del primer prólogo fuerte (`addiu $sp,$sp,-N` / `jr $ra` / `jal`) al último `jr $ra` + delay. Los bytes siguientes son registros de eventos (`0x13EE` / puntero / `0x13F1` / ... / `TASK_MESSAGE_TABLE_END` = `0x7FFFFFFF`).

En las 168 salas: `.text` 43.9% (media 12.4 KiB), rodata inicial 0.5%, datos finales (scripts / tablas) 55.5% (media 15.7 KiB). Título es ~94% código y gameplay ~91%; las salas son lo opuesto. Las salas **no** son escenas 3D: una minoría (36/168) tiene un par de chunks de primitivas tipo TMD diminutos (props o recogibles).

---

## 5. Etapa 0: biblioteca global

### 5.1 Gameplay y título

| Archivo | Carga | Inflado | Rol |
|------|------|--------:|------|
| `stage0/file0` (`gameplay`) | `0x80093800` | 532,329 B | Overlay residente: actores, combate, campo, inventario, **reproductor de animación**, tablas de clips del personaje |
| `stage0/file1` (`title`) | `0x80093800` | 5,290 B | Título / demo / menú principal |

Misma dirección; se intercambian.

### 5.2 Vestuarios del personaje: `10200`-`10600` @ `0x80115770`

Cuatro cuerpos únicos (10500/10600 comparten uno). **Solo datos**: cantidad de huesos + `MATRIX` identidad (`0x1000` = `ONE` de PS1 en la diagonal) + flujos tipo TMD (~60% del paquete) + TIM hermano de cara/cuerpo.

| Archivo | Huesos | Notas |
|------|------:|-------|
| `10200` | 46 | Vestuario por defecto (`pe2img_4`) |
| `10300` | 7 | Conjunto reducido (manos / primera persona / similar) |
| `10400` | 44 | Vestuario alterno (`pe2img_31`) |
| `10500` | 41 | Otro vestuario completo |

Los clips compartidos de caminar / apuntar / golpe viven en el **`.data` de gameplay** (`gPlayerActorWeaponAnimationBankBases`, `gCompanionAnimationBankBases`, `gPlayerActorWeaponAnimationBanks[animationBankIndex]`, ...). El paquete de vestuario solo reemplaza esqueleto + malla + textura.

En esta dirección también están `21000` (bonus por completar: textos de bonus y aviso de pérdida de datos) y el stub `20900`.

### 5.3 Armas: `10301`-`10332` @ `0x8011D1C0`

32 paquetes, cada uno con un TIM de arma y a menudo un `.spk`. Palabra de cabecera `8`...`0x27`. La malla es pequeña (unos chunks `0x38`/`0x78`, a menudo &lt; 1 KiB). El resto de los ~55 KiB son tablas de clips (punteros hacia el mismo overlay, p. ej. `10301` en `+0x774`) y medias palabras tipo fotograma clave. Disparo / recarga / inspección son por arma. Hay 124 símbolos de código en los 32 paquetes; el ~98% restante es modelo y animación.

**Qué paquete es qué arma.** `itemMenuEnqueuePreviewLoad` (`src/gameplay/menu_armor.c`) usa un índice de arma base uno para su recurso de vista previa; ese índice identifica también el overlay del arma:

```c
if ((u32)(itemId - EQUIPMENT_WEAPON_ITEM_FIRST) < ITEM_MENU_PREVIEW_EQUIPMENT_ITEM_COUNT) {
    fileIdHundreds = ITEM_MENU_PREVIEW_FILE_WEAPON;
    fileIndex = itemId - (EQUIPMENT_WEAPON_ITEM_FIRST - 1);
}
```

La vista previa carga el archivo `20100 + fileIndex`; los overlays de arma usan `10300 + fileIndex`. Así, **el objeto `0x80 + n` es el paquete `10301 + n`**, y el nombre sale de `gItemDescriptors[id].textFields`. Tres hechos independientes lo confirman: los grupos de variantes coinciden (`10316`/`10320`/`10321` comparten un bloque de animación, igual `10330`-`10332`, y `10301` con `10304`); seis descriptores de `0x80`-`0x9F` están **totalmente a cero** (slots sin uso: `0x85`-`0x87`, `0x89`, `0x91`, `0x97`); y cinco paquetes tienen exactamente el mismo tamaño (53 332) y un único bloque de animación de relleno (`10307`, `10308`, `10310`, `10318`, `10324`), cinco de esos seis slots, sin una sola función.

Los overlays se nombran por arma en `configs/USA/overlays.toml`:

| Pkg | Item | Overlay | | Pkg | Item | Overlay |
|---|---|---|---|---|---|---|
| 10301 | `0x80` | `p08_snail` | | 10317 | `0x90` | `m249` |
| 10302 | `0x81` | `m93r` | | 10318 | `0x91` | `unused_91` |
| 10303 | `0x82` | `m950` | | 10319 | `0x92` | `tonfa_baton` |
| 10304 | `0x83` | `p08` | | 10320 | `0x93` | `m4a1_p1` |
| 10305 | `0x84` | `p229` | | 10321 | `0x94` | `m4a1_p2` |
| 10306 | `0x85` | `unused_85` | | 10322 | `0x95` | `hypervelocity` |
| 10307 | `0x86` | `unused_86` | | 10323 | `0x96` | `gunblade` |
| 10308 | `0x87` | `unused_87` | | 10324 | `0x97` | `unused_97` |
| 10309 | `0x88` | `mongoose` | | 10325 | `0x98` | `m4a1_hammer` |
| 10310 | `0x89` | `unused_89` | | 10326 | `0x99` | `m4a1_bayonet` |
| 10311 | `0x8A` | `grenade_pistol` | | 10327 | `0x9A` | `m4a1_grenade` |
| 10312 | `0x8B` | `mm1` | | 10328 | `0x9B` | `m4a1_pyke` |
| 10313 | `0x8C` | `pa3` | | 10329 | `0x9C` | `m4a1_javelin` |
| 10314 | `0x8D` | `sp12` | | 10330 | `0x9D` | `mp5a5` |
| 10315 | `0x8E` | `as12` | | 10331 | `0x9E` | `mp5a5_p1` |
| 10316 | `0x8F` | `m4a1` | | 10332 | `0x9F` | `mp5a5_p2` |

### 5.4 Actores / enemigos: `1xxxxx` / `2xxxxx` / `3xxxxx`

Tres **copias reubicadas** del mismo personaje para poder tener tres NPC/enemigos residentes a la vez:

| Prefijo | Dirección | Delta desde el slot 1 |
|--------|---------|-------------------|
| `1` (`100300`, `100400`, ...) | `0x80131E20` | 0 |
| `2` (`200300`, ...) | `0x80149E20` | `+0x18000` |
| `3` (`300300`, ...) | `0x80161E20` | `+0x30000` |

`100300` y `200300`: mismo tamaño (91,066 bytes), 40 prólogos de pila, casi todas las palabras iguales; las diferencias restantes son punteros KSEG0 desplazados exactamente `0x18000`. Los slots sin uso son stubs de 4 bytes. El `.pe2img` hermano es la piel de la criatura.

De 196 binarios de actor únicos: 141 son código + TMD, 15 solo código, 2 solo datos, 38 stubs. Un paquete típico de 50-90 KiB es ~20-30% flujo TMD y el resto código + tablas de clips / IA. `4xxxxx`-`6xxxxx` y `800100`-`800300` son más de esta familia, enlazados para el slot 1 y el slot 3 respectivamente.

### 5.5 Personaje principal: `800101`-`800105` @ `0x80167A70`

Un personaje, no cuatro. Mismo lenguaje de mallas que los actores, con un TIM de cara/ropa compartido (`pe2img_249`). Los cuatro paquetes llevan el cuerpo de 300 vértices *idéntico byte a byte*, las mismas cuatro mallas pequeñas (dos de 27 y dos de 23 vértices) y el mismo esqueleto de 20 huesos. Cada uno añade una malla propia (22, 52, 36 y 78 vértices), su propio bloque de animación y su segundo par CLUT/imagen; solo `kyle_800102` contiene código. El id `800105` es un quinto id sobre el paquete de `kyle_800103`, con las mismas texturas y sin SPK; por eso hay cinco ids y cuatro paquetes. Es el mismo esquema que los vestuarios: una familia por personaje, con sus paquetes como variantes.

### 5.6 Mapas de área: dos slots cooperantes

| Archivos | Dirección | Contenido |
|-------|---------|----------|
| `30100`-`30504` | `0x8012EF30` | *Imágenes* de mapa + un paquete de metadatos de 0.5-4 KiB |
| `900000`-`900005` | `0x80179950` | UI de mapa + tablas de nombres de sala; un paquete por área |

`900000`/`900001` comparten cuerpo; `900002`/`900003` son variantes.

### 5.7 `50100`-`50152` @ `0x8012EF30`: efectos PE

Efectos de las habilidades PE. Misma dirección que las imágenes de mapa, así que **las reemplazan**. Banco de sonido + 0.8-12 KiB de código, sin TMD ni textura: código de efecto puro.

Los 40 ids son solo **15 paquetes**, cabeceras `0x30`-`0x3E`. Cada paquete lo cargan tres ids consecutivos que difieren solo en el SPK con que se emparejan: el código es compartido y el sonido es por id. `gItemDescriptors` los identifica: los doce hechizos PE están en los objetos 15-50, cada uno como tres entradas consecutivas (los tres niveles), y esos doce son, en orden, los doce paquetes de la serie contigua. `50100` es un id extra sobre el mismo paquete y banco que `50101`.

| Ids | Paquete | | Ids | Paquete |
|---|---|---|---|---|
| `50101`-`50103` | `pyrokinesis` | | `50119`-`50121` | `metabolism` |
| `50104`-`50106` | `combustion` | | `50122`-`50124` | `healing` |
| `50107`-`50109` | `inferno` | | `50125`-`50127` | `lifedrain` |
| `50110`-`50112` | `necrosis` | | `50128`-`50130` | `antibody` |
| `50113`-`50115` | `plasma` | | `50131`-`50133` | `energyshot` |
| `50116`-`50118` | `apobiosis` | | `50134`-`50136` | `energyball` |

Los hechizos ofensivos llaman a `effectSpawn` y `taskReparent`; los de apoyo (`metabolism`, `healing`, `antibody`) dibujan anillos y arcos alrededor del personaje y son los paquetes más pequeños.

`50146` / `50149` / `50152` mantienen el espaciado de 3 en los slots 15, 16 y 17, los índices de adjunto de los objetos de combate. `item_use.c` convierte el objeto 0x3A en el adjunto 15, el 0x3B en el 16 y el 0x41 en el 17: los paquetes son `flare`, `pepper_spray` y `combat_light`. El objeto 0x39 es un amuleto pasivo y no tiene paquete de efecto.

### 5.8 Menús sobre la pila

| Archivo | Dirección | Contenido |
|------|---------|----------|
| `20100` | `0x801D4000` | Menú de opciones y configuración de teclas |
| `20200` | `0x801D4000` | Stub de 4 bytes en ese slot |
| `20600` | `0x801D6000` | Tabla de nombres (§5.9) |

### 5.9 `20600` @ `0x801D6000`: tabla de nombres de enemigos

1471 bytes, sin código, con una **tabla de 63 punteros en `+0x484`** hacia cadenas Shift-JIS. El índice 0 es la cadena vacía; 1-62 son el elenco de enemigos, en japonés en el build USA. Al ser una lista indexada, es la clave natural para nombrar los overlays de actor; la correspondencia entre id de archivo de actor e índice no está establecida.

### 5.10 Código compartido entre overlays

Los overlays de una familia son enlaces separados que comparten mucho código. Medido en las salas divididas: **56% de las 4146 funciones son copias** de las de otra sala, y 58% de las instrucciones; 23 cuerpos aparecen en 20 o más salas.

La igualdad se decide sobre el **texto de desensamblado** de splat, no sobre las palabras de instrucción (limpiar los campos dependientes del enlace limpiaría también todo inmediato tipo I y haría iguales campos de struct distintos). La forma canónica descarta solo lo que nombra la posición de la copia: la columna `/* offset vram encoding */`, las etiquetas locales (`.L<overlay>_<vram>`) y la *identidad* de un símbolo local al overlay. De ahí salen dos hashes: **text** (mismo cuerpo, enlace donde sea: 52% de las funciones) y **raw** (mismos bytes: 24%; todas las salas cargan en `0x8017D5C0`). Byte-idéntico implica text-idéntico, y la herramienta lo afirma.

**Cómo se comparte un cuerpo.** `src_path` es la raíz de la familia, así que un subsegmento puede llamarse `lib/<unidad>`; varios overlays nombran la misma ruta, splat pone el mismo objeto en cada script de enlace y un objeto se reubica en todos. El manifiesto registra el tramo por overlay:

```toml
acropolis_cafeteria = { shared = [{ start = "0x395C", end = "0x431C", unit = "room_draw_billboard" }] }
```

Requisitos:

* **Un nombre de símbolo compartido.** El mapa de símbolos de cada overlay nombra la dirección (`Room_DrawBillboard = 0x...`); si no, cada sala lo llama `func_<sala>_<vram>` y el enlace falla.
* **Una regla por objeto.** `ninja_config.py` emite la regla de build la primera vez y luego solo registra la dependencia (ninja rechaza dos reglas para una salida).
* **Sin alias absolutos.** splat emite un `alabel` por cada símbolo conocido dentro del cuerpo; nombrado por la sala de origen, choca en las demás. Se evita dejando esa dirección fuera del archivo de imports de la familia.

**Un cuerpo que aparece dos veces en un overlay no se puede compartir**: `ld` incluye un objeto de entrada una vez. `room_draw_billboard` aparece 55 veces en 44 salas y 11 lo contienen dos veces, así que 33 salas lo comparten y las otras 11 conservan sus copias. La unidad compartida es un subsegmento **`c`**, no `hasm`; `asm_path` es la raíz de la familia, igual que `src_path`, para que el desensamblado compartido esté en una ruta independiente del overlay.

---

## 6. Modelos y animaciones

### 6.1 Qué *no* es un overlay de modelo

- `file1+` de sala: placas `.bs` de 320x240.
- `.pe2pkg` de sala: tablas de eventos + código de script.
- `.pe2bundle` de sala: paletas de vista y diálogo.
- `301xx` / `900xxx`: arte de mapa + nombres.
- `501xx`: efectos PE, solo código.
- `20100` / título: menús.
- Gameplay: motor + *tablas* de clips del personaje, casi sin malla (~0.8 KiB de primitivas sobrantes).

Lo que camina o dispara tiene su malla en un overlay de la etapa 0 en `0x80115770` / `0x8011D1C0` / `0x80131E20+`.

### 6.2 Flujo tipo TMD propio (no el `ID_TMD` estándar)

La magia estándar `0x00000041` no es el contenedor. El programa recorre su propio flujo (`_tmdResolveSourceDrawHandlers`):

```text
opcode, handler-slot, dims, palabras de payload...
0xFFFFFFFE          corte de objeto
...
0xFFFFFFFF          fin (TMD_STREAM_END)
```

Formato completo de `dims` y opcodes en [`TMD_FORMAT.md`](TMD_FORMAT.md). Algunos opcodes (`0x8038`, `0x10038`, `0x20038`, ...) hacen `jal` a **handlers que viven en el overlay de actor** (`D_80136224`, `D_8013700C`, ... en `0x80136xxx`), por lo que esos paquetes mezclan código y malla. `TmdSource` (`tmd.h`) apunta a este flujo mediante `stream`. El `TaskDesc.data.model` de tipo 1 es un `TmdSource*` (`_taskSpawnFromDesc`).

### 6.3 División de la animación

La reproducción es un solo sistema en gameplay (`animationBindModelContext` ... `_animationSelectCurrentPoseRecord`, `AnimationContext` / `AnimationSlot` / `AnimationSet`). A qué apunta depende de quién se mueve:

| Quién | Datos de clip |
|-----|-----------|
| **Personaje** | `.data` de gameplay. `GameActor.animationSets` <- `gPlayerActorWeaponAnimationBanks[animationBankIndex]` / `gCompanionAnimationBanks[...]`. El overlay de vestuario solo cambia esqueleto + malla + TIM. |
| **Armas** | Tablas de punteros dentro del overlay del **arma** (justo tras la malla). |
| **Enemigos / NPC** | Malla, clips e IA en el **mismo** binario de actor reubicado. |

No existe un tipo de chunk de animación en `STAGE*.CDF`: lo que no esté en ese `.pe2pkg` (o en el `.data` de gameplay para el personaje) no existe en disco como asset propio.

---

## 7. Cómo es la entrada a una sala

1. Gameplay sigue en `0x80093800`.
2. `_stageBeginModeExitLoad` -> `cdCmdEnqueueDisplayResource(0, 0, CD_COMMAND_DISPLAY_LOAD_SEEK_CURRENT_VIEW)` busca de vuelta la vista mapeada actual según la etapa/área activa y la variante de sprites, si procede. No carga el `file0` de la sala.
3. El overlay de sala en `0x8017D5C0` (y su bundle) siempre se intercambian.
4. Personaje / arma / los tres slots de actor se mantienen salvo que la sala pida otros ids de la etapa 0.

---

## 8. Censo (`.pe2pkg` únicos USA)

448 cuerpos inflados únicos por *contenido*: el extractor deduplica por SHA-1, así que un paquete cargado con varios ids se extrae una vez y ambos ids resuelven al mismo archivo. Los conteos de abajo son **instancias** en `stages.json` y por eso superan el número de paquetes distintos (32 ids de arma son 32 paquetes, pero los 7 de vestuario son 6, los 5 del personaje principal son 4, los 6 de UI de mapa son 5 y los 24 de imágenes de mapa son 17).

Los paquetes identificados se **nombran** en el extractor (`tools/peassets/asset_data.py`): se extraen como `m93r.pe2pkg`, `akropolis_stage.pe2pkg`, `nmc_names.pe2pkg` y no como `pe2pkg_2.pe2pkg`. Ese nombre es la unidad de todo lo demás (manifiesto del decomp, configuración de división, prefijo de símbolos). Los **contenedores** también se nombran: cada carpeta STAGE1-5 toma el nombre de su sala (`stage1/akropolis_square/` en vez de `stage1/101/`) y un archivo de la etapa 0 el del overlay que contiene (`stage0/m93r/`, `stage0/nmc_names/`).

`TREE` indexa esos contenedores por **nombre** y lleva el id de disco como atributo `id`:

```python
1: {"folders": {
    'akropolis_square': {"id": 101, "files": {
        'file0': {"id": 0, "chunks": {3: 'akropolis_square', …}},
    }},
}},
```

Las claves de dict son únicas, así que un nombre no puede chocar, y `reverse_folder_id` / `reverse_file_id` son una búsqueda directa. La clave sirve además de nombre de directorio en disco y de clave de `stages.json`, con `<id>` / `file<id>` como respaldo para lo aún sin nombre. Nueve paquetes de la etapa 0 son alcanzables por más de un id (`10500` y `10600` cargan `aya_10500`); solo un archivo puede llevar el nombre del paquete, así que los ids extra conservan su clave por defecto `file<id>`.

| Carga | Cantidad | Familia |
|------|------:|--------|
| `0x80093800` | 2 | gameplay, título |
| `0x80115770` | 7 | vestuarios + bonus de repetición + stubs |
| `0x8011D1C0` | 32 | armas |
| `0x8012EF30` | 64 | imágenes de mapa + efectos PE |
| `0x80131E20` | 102 | actor slot 1 (+ `4xxxxx`) |
| `0x80149E20` | 40 | actor slot 2 |
| `0x80161E20` | 54 | actor slot 3 (+ algunos `8xxxxx`) |
| `0x80167A70` | 5 | personaje principal |
| `0x80179950` | 6 | UI de mapa |
| `0x8017D5C0` | 168 | salas |
| `0x801D4000` | 2 | opciones |
| `0x801D6000` | 1 | tabla de nombres |

---

## 9. Pendiente por conocer

- Para qué sirven en ejecución `20900` y los stubs de actor de 4 bytes (presencia del id vs payload real).
- Stride completo de `TmdSource` / matrices de hueso para el vestuario (la primera `MATRIX` es identidad; los huesos siguientes no son un arreglo simple de `MATRIX` de `0x20`).
- Si los pequeños TMD de las salas son props del mundo, recogibles o ruido.
- Nombres de los sufijos de actor (`300`, `400`, `700`, ...), sin vincular aún a los ids de personaje dentro del programa; `20600` (§5.9) aporta el elenco contra el que compararlos.
- Qué son los paquetes del personaje principal más allá de lo descrito en §5.5: `800101`/`800103`/`800104` coinciden ~42% a igual offset, mientras `800102` no comparte nada a offset fijo porque su código desplaza lo que sigue. Las mallas distintivas son objetos pequeños de una sola parte que parecen props sostenidos; `python3 tools/peassets/model preview kyle` las escribe como USD.
