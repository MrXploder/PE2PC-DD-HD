> Rutas relativas a `src/decomp/`.

# Formatos de stream de CD (audio y película)

Entradas de la **lista de streaming** y sus datos en disco: audio **MTS** (CD -> SPU) y video **STR** (MDEC). No son chunks normales de etapa (`.pe2pkg`, `.bs`, `.spk`, …): el programa guarda solo una tabla pequeña de descriptores en RAM (`gStreamSlots` / `gFsStage0StreamSlots`) y **posiciona el CD** para alimentar el hardware (SPU o MDEC) en tiempo real.

| Área | Código / herramientas |
|------|-----------------------|
| Estructura del descriptor | `include/main/stream_types.h` (`StreamSlot`), `tools/peassets/format.py` |
| Carga de descriptores | `src/main/fs.c` (`fsBuildFolderTables`, `_fsStage0HeaderReadyCallback`) |
| Reproducción de película | `src/main/stream.c` (`Stream_*`, `Mdec_*`), `cdcmd.c` (cmd `0x61`) |
| Reproducción de audio | `src/main/cdaudio.c`, `cdstream.c` (`CdStream_*`, `_MtsHeader`) |
| Códec MTS / extracción | `mts_codec.py`, `extract.py`, `extract_streams.py` |
| Códec STR / extracción | `str_codec.py`, `extract.py`, `extract_movies.py` |
| Decodificación de cuadros BS/MDEC | `bs_codec.py` (v2 + v3 DC) |
| Códec XA | `xa_codec.py` |

Los chunks de etapa están en [`ASSET_FORMATS.md`](ASSET_FORMATS.md); los bancos SPK (§9.1 allí) son aparte de los streams MTS.

---

## 1. Lista de streaming (común)

### 1.1 Dónde vive

| Contenedor | Ubicación | Capacidad |
|------------|-----------|-----------|
| **STAGE0.HED** | Bytes `0x00`…: primeras entradas del HED | **3** entradas (`0x3 × 0x28`) |
| **Carpeta STAGE1–5** | Base de la carpeta + **`0x514`** (tras `0xA2` slots de archivo + padding) | **18** entradas (`0x12 × 0x28`) |

Cada entrada mide **`0x28` bytes** (`StreamSlot` / `STREAMING_LIST_ENTRY_SIZE` de peassets). Los slots vacíos son ceros. El HED de STAGE0 mezcla streams con la tabla de archivos usando el bit alto del primer word al recorrerlo como lista plana de sectores (`_fsStage0HeaderReadyCallback`: tras el test del terminador `0xFFFFFFFF`, `(s32)fileId < 0` -> stream).

### 1.2 Tipo de entrada

| `u16` @ `0x00` | Significado |
|----------------|-------------|
| `1` | **Película** (`STREAM_KIND_MOVIE`) |
| `2` | **Escena/audio** (`STREAM_KIND_SCENE_AUDIO`) |

Las uniones `control`, `source` y `data` de `StreamSlot` distinguen la presentación de película de los datos de recurso y tiempos de escena/audio.

### 1.3 Cabecera común

| Off | Tamaño | C / peassets | Notas |
|-----|--------|--------------|-------|
| `0x00` | `s16` | `kind` / `stream_type` | `1` película, `2` escena/audio; `0` en entradas vacías |
| `0x02` | `u16` | `control.headerBits` / `unknown1` | En STAGE0 el bit 15 (`0x8000`) marca un stream en el recorrido mixto del HED; otros bits de película sin probar. En escena/audio se divide en dos bytes |
| `0x04` | `s32` | `startSector` / campos de offset | Offset de sector de CD en disco, sector absoluto en un slot vivo; `0` marca un sector sin cargar |
| `0x0C` | `u16` | `key.parts.group` | Selector de sala de película (`0` comodín); grupo exacto en escena/audio |
| `0x0E` | `u16` | `key.parts.id` / `stream_id` | ID de stream principal; la búsqueda de película compara el byte de ubicación/vista |
| `0x10` | `u16` | `subId` / mitad baja de `stream_sub_id` | Primer calificador de selección exacta |

Al cargar, el runtime **absolutiza** `startSector`:

- STAGE0: `+= gFsStageCdfBaseSectors[0]`
- Carpeta: `+= folder.sectorOffset + stage_cdf_base`

En una carpeta, los offsets de película y de escena/audio son relativos a su base. Los campos de offset de peassets están en **bytes**; el descriptor en C guarda **sectores de 2048 bytes**. Un `key.word` completo en cero termina la secuencia serializada de la carpeta. El cargador supone que esa secuencia cabe en la tabla viva de quince entradas; la capacidad serializada de dieciocho no la amplía.

### 1.4 Tabla de runtime

`fsBuildFolderTables` copia las entradas no vacías a **`gStreamSlots[15]`** (BSS). El título puede copiar en bloque `gFsStage0StreamSlots` -> `gStreamSlots`. Búsqueda:

- `streamFindMovieSlot` elige una película cargada usando el byte de vista de la clave de ubicación como ID de stream, su byte de sala (o grupo 0 del descriptor como comodín) y un sub-ID de 16 bits. Su filtro opcional de stream de vista se detiene ante una coincidencia específica de sala rechazada, pero continúa tras un comodín rechazado.
- `streamFindViewMovieSlot` elige la primera película habilitada para vista con las mismas reglas de ID/sala, sin comprobar sub-ID ni sector cargado.

Ambas devuelven un índice de slot 0..14 o `STREAM_SLOT_NOT_FOUND`. La reproducción usa la cola de comandos de CD / CdAudio.

---

## 2. Streams de audio (MTS)

### 2.1 Descriptor (tipo = 2)

Estas entradas pueden cargar imágenes/recursos de escena y un prefijo de tiempos de cuadro junto al audio de CD. `streamSelectScene` compara su clave común sin comodín; el grupo cero elige la tabla de la etapa cero y un grupo distinto de cero elige la de la carpeta. `data.scene` ocupa los mismos bytes que `data.movie`.

| Off | Tamaño | C | peassets | Función |
|-----|--------|---|----------|---------|
| `0x00` | `s16` | `kind` | `stream_type` | **`2`** (`STREAM_KIND_SCENE_AUDIO`) |
| `0x02` | `u8` | `control.scene.volumeIndex` | byte bajo de `unknown1` | Índice de la tabla de volumen de audio de CD |
| `0x03` | `u8` | `control.scene.timingBufferKind` | byte alto de `unknown1` | `0` ninguno, `1` asignación auxiliar, `2/3/4` buffers de actor `0/1/2`; la marca del HED se limpia antes de usarlo |
| `0x04` | `s32` | `startSector` | `offset_stage` | Sector inicial absoluto tras la carga |
| `0x08` | `s32` | `source.decodeBufferBytes` | `unknown2` | Tamaño inicial en bytes de la asignación auxiliar del buffer de decodificación |
| `0x0C` | `u16` | `key.parts.group` | `stage_number` | Grupo exacto de selección; el nombre del esquema externo no implica un índice de etapa |
| `0x0E` | `u16` | `key.parts.id` | `stream_id` | ID de stream exacto |
| `0x10` | `u16` | `subId` | mitad baja de `stream_sub_id` | Primer calificador exacto |
| `0x12` | `u16` | `data.scene.subId2` | mitad alta de `stream_sub_id` | Segundo calificador exacto |
| `0x14` | `u16` | `data.scene.resumeSectorOffset` | `unknown3` | Reanuda el audio de CD en `startSector + resumeSectorOffset`; `0` omite ese posicionamiento |
| `0x16` | `u16` | `data.scene.soundBankMask` | `unknown4` | Máscara de selección de banco de sonido aplicada durante la escena (normalmente `0x20`) |
| `0x18` | `u16` | `data.scene.vlcTableMode` | mitad baja de `unknown5` | `0` reserva/construye una tabla VLC, `1` la construye en el buffer de imagen durante la decodificación; otros modos sin probar |
| `0x1A` | `u16` | `data.scene.vlcBufferKind` | mitad alta de `unknown5` | Tabla VLC reservada: `0` asigna, `1/2/3` buffers de actor `0/1/2` |
| `0x1C` | `u16` | `data.scene.timingBytes` | mitad baja de `unknown6` | Bytes del prefijo de tiempos, redondeados a sectores antes de iniciar el audio |
| `0x1E` | `u16` | `data.scene.timingBufferBytes` | mitad alta de `unknown6` | Tamaño de asignación/reserva del buffer de tiempos en bytes |
| `0x20` | 8 | `data.scene.unknown_20` | `unknown7` | Rol sin probar; siempre cero en el disco |

El buffer de tiempos contiene las entradas `u32` que marcan el ritmo de los cuadros de escena. Si comparte un buffer de actor con la tabla VLC reservada, empieza después de los `STREAM_VLC_TABLE_BYTES` (`0x11000`) bytes de la tabla; los datos de escena en ese mismo buffer empiezan tras la extensión reservada del buffer de tiempos. Los bytes de asignación de origen y del prefijo de tiempos tienen funciones distintas y no son direcciones de sector.

### 2.2 Datos: flujo de sectores MTS

Es una serie contigua de sectores ISO de **2048 bytes** en el CDF de la etapa (cola de la carpeta tras los chunks de archivo, o offset absoluto de etapa). No es XA Form 2.

Cada **period** sectores aparece un **sector de cabecera MTS**:

```text
0x00  s32   chunkIndex    número de chunk, compartido por todos los canales del chunk
0x04  s32   chunkCount    total de chunks del stream (se lee de la primera cabecera)
0x08  u32   magic         LE 0x4D5453cc -> bytes: cc 'S' 'T' 'M'
                          cc = cantidad de canales (los streams del disco tienen 2)
0x0C  s8    channelIndex  canal al que pertenece el audio de esta cabecera (0, 1)
0x0D  u8    period        sectores hasta la siguiente cabecera (5 o 10)
0x0E  u8    gapSectors    sectores de disco omitidos tras este chunk
0x0F  s8    flags         bit7 aplica gapSectors; bit6 se detiene a mitad del
                          último chunk; bit5 se detiene en el último chunk.
                          Gana el bit6 si ambos están activos. Sin ninguno, se
                          reproduce completo. Las cabeceras del disco son 0xC0 o
                          0xA0 (bit7 más bit6 o bit5)
0x10  …     SPU-ADPCM (tamaños de escritura en §2.3)
```

Los sectores intermedios son continuación ADPCM (sin magic MTS).

**Patrón estéreo** (2 canales, period *P*):

```text
sec 0:       MTS ch0 + ADPCM
sec 1..P-1:  ADPCM ch0
sec P:       MTS ch1 + ADPCM
sec P+1..:   ADPCM ch1
sec 2P:      MTS ch0 del siguiente chunk
…
```

Las cabeceras **no** siempre forman una cuadrícula perfecta: `gapSectors` en la cabecera del canal 0 es la cantidad de sectores de disco entre el fin de ese chunk y la primera cabecera del siguiente; las cabeceras de canal dentro del chunk siguen separadas por `period`. El demux debe **buscar** los magic MTS, no suponer paso = period. Algunos streams tienen un breve **preámbulo** (tabla tipo TOC) antes de la primera cabecera: saltar hasta el magic.

Longitud nominal del cuerpo: `chunk_count × channels × period` sectores (de la primera cabecera). `data.scene.resumeSectorOffset` da un posicionamiento posterior del audio; la longitud del cuerpo se deriva de las cabeceras MTS.

### 2.3 Tamaños de escritura de `_cdStreamSectorReadyCallback` (críticos para decodificar)

Por ventana de period (`sectorsLeft % mtsPeriod`):

| Sector en la ventana | Qué envía a la SPU |
|----------------------|--------------------|
| Cabecera (`rem % P == 0`) | `SpuWrite(sec+0x10, 0x800)`, pero el anillo avanza **`0x7F0`**: usar `sec[0x10:0x800]` |
| Intermedio | **`0x800`** completos |
| Último (`rem % P == 1`) | **solo `0x780`** (cálculo de `ringHalf`). Los **`0x80`** finales son padding/ceros |

Incluir el padding del último sector como ADPCM causa un **clic periódico** (~10 ms de cero digital por period). El demux offline debe descartarlo.

### 2.4 Flag de fin y silencio de relleno

Las ventanas de period impares suelen terminar con un cuadro ADPCM con el **flag de fin** (`flags & 1`, p. ej. `0x03`). El hardware lo toma y repite/detiene; los cuadros cero finales **no** se oyen. La decodificación offline debe:

1. Conservar las muestras hasta el cuadro con flag de fin.
2. Descartar los cuadros de 16 bytes todo-cero finales.
3. Descartar los cuadros cero iniciales de las ventanas posteriores (opcional en la primera).

### 2.5 Frecuencia y disposición de extracción

Frecuencia nativa de la SPU ≈ **22050 Hz** (igual que las muestras SPK). El WAV estéreo se obtiene demultiplexando L/R, decodificando cada ADPCM por separado e intercalando.

```text
raw/audio/{stem}.mts      payload de sectores en disco
audio/{stem}.wav          PCM estéreo decodificado
audio/{stem}.json         geometría + descriptor
audio/streams.json        catálogo
```

```bash
# incluido en una corrida completa de extract.py / --iso_extract
python3 tools/peassets/extract.py ... -o assets/USA
# solo audio
python3 tools/peassets/extract_streams.py --rom rom/USA --out assets/USA
```

### 2.6 Estructura `_MtsHeader` y pendientes

`gapSectors` se aplica con el bit 7 de `flags`; los bits 7, 6 y 5 de `flags` (habilitar gap y punto final) son los únicos usados, el resto no se lee. El rol de `data.scene.unknown_20` y los modos de `vlcTableMode` distintos de `0`/`1` siguen sin probar. El XA entrelazado de las películas STR es aparte: la ruta MTS es solo SPU-ADPCM. No hay empaquetado ni recodificación de MTS (se prefiere el raw).

---

## 3. Streams de película (STR / MDEC)

### 3.1 Discos, etapas y archivos INTER (USA)

| Disco | CDF de etapa presentes | Archivo INTER | Tamaño (aprox.) |
|-------|------------------------|---------------|-----------------|
| **Disk1** | 0, 1, 2, **3** | `INTER0.STR` | ~252 MB / 107 950 × 2336 B |
| **Disk2** | 0, **3**, 4, 5 | `INTER1.STR` | ~301 MB / 128 780 × 2336 B |

`INTER0` e `INTER1` son **archivos distintos** (otro tamaño y hash). Coinciden en un prefijo largo (el título en el sector 0 es el mismo) y luego divergen; no hay un INTER compartido por ambos discos.

Al reproducir películas **INTER** (`data.movie.volumeTableIndex != 0`):

| Etapa | Está en | INTER usado |
|-------|---------|-------------|
| 0 (título, …) | Ambos discos | El INTER de ese disco (el título del sector 0 coincide) |
| 1, 2 | Solo Disk1 | **solo INTER0** |
| 3 | **Ambos** discos | **INTER0 o INTER1** según el disco insertado |
| 4, 5 | Solo Disk2 | **solo INTER1** |

El programa **no** mapea número de etapa a índice de INTER: siempre posiciona en el **último `.STR` en el orden del directorio raíz del disco insertado** (`gStreamInterFile`, del escaneo de la raíz ISO). Las etapas presentes en ese disco determinan el contenido alcanzable. Algunas películas con `data.movie.volumeTableIndex == 0` viven en la carpeta **STAGE*.CDF** (no en INTER); la tabla es solo para payloads INTER.

### 3.2 Descriptor (tipo = 1)

Misma disposición de `StreamSlot` (`0x28` bytes). Peassets conserva sus nombres serializados externos; la interpretación en C es `data.movie`.

| Off | Tamaño | C | peassets | Función |
|-----|--------|---|----------|---------|
| `0x00` | `s16` | `kind` | `stream_type` | **`1`** = película |
| `0x02` | `u16` | `control.headerBits` | `unknown1` | Marca de stream del HED de STAGE0, bit15 (`0x8000`); otros bits sin probar |
| `0x04` | `s32` | `startSector` | `offset_folder` | **Sector** inicial, absolutizado al cargar la tabla; base de posicionamiento si `volumeTableIndex == 0` |
| `0x08` | `s32` | `source.interSectorOffset` | `offset_inter` | Offset de sector **dentro** de `INTER*.STR`; base de posicionamiento si `volumeTableIndex != 0` |
| `0x0C` | `u16` | `key.parts.group` | `unknown2` | Selector de sala: `0` comodín, si no coincide con el byte 1 de la clave. Casi siempre `0` |
| `0x0E` | `u16` | `key.parts.id` | `stream_id` | ID principal de búsqueda, comparado con el byte 0 de la clave |
| `0x10` | `u16` | `subId` | `stream_sub_id` | Calificador exacto (a menudo `0`; subíndices pequeños de sala) |
| `0x12` | `u16` | `data.movie.width` | `picture_width` | Ancho decodificado en píxeles (p. ej. 320) -> `gStreamMovieWidthPixels` |
| `0x14` | `u16` | `data.movie.height` | `picture_height` | Alto decodificado en filas (p. ej. 240, 192) -> `gStreamMovieHeightRows` |
| `0x16` | `u16` | `data.movie.vramX` | `unknown3` | Origen X de subida en words de VRAM -> `_gStreamMovieVramX` |
| `0x18` | `u16` | `data.movie.vramY` | `unknown4` | Origen Y de subida en filas de VRAM -> `_gStreamMovieVramY`; a menudo **24** (`0x18`) |
| `0x1A` | `u16` | `data.movie.frameLimit` | `unknown5` | Cuadro de parada de la reproducción (base uno) -> `_gStreamMovieFrameLimit`; puede ser anterior al fin físico del STR |
| `0x1C` | `u16` | `data.movie.loopMode` | mitad baja de `unknown6` | `1` reinicia la reproducción tras pausar al terminar; otros valores se detienen |
| `0x1E` | `u16` | `data.movie.viewStream` | mitad media de `unknown6` | Distinto de cero permite la selección para reproducción de stream de vista |
| `0x20` | 2 | `data.movie.unknown_20` | mitad alta de `unknown6` | Rol sin probar; sin consumidor a nivel de campo |
| `0x22` | `u16` | `data.movie.displayMode` | `unknown7` | `0` stream de textura, `1` pantalla completa RGB24, `2` pantalla completa RGB16 -> `_gStreamMovieDisplayMode` |
| `0x24` | `u16` | `data.movie.volumeTableIndex` | `movie_number` | El byte bajo elige el volumen de CD; cualquier valor distinto de cero elige posicionamiento INTER y activa el audio en streaming -> `gStreamMovieVolumeTableIndex` |
| `0x26` | `u16` | `data.movie.uploadMode` | `unknown8` | `1` usa coordenadas VRAM fijas; otros valores suman el offset Y del buffer de dibujo actual -> `_gStreamMovieUploadMode` |

Conexión en `_streamLoadMovieSlotState` (campo del slot -> BSS):

```text
startSector                -> _gStreamMovieSeekSector   (sector de posicionamiento; puede reescribirse)
data.movie.frameLimit      -> _gStreamMovieFrameLimit
data.movie.width           -> gStreamMovieWidthPixels
data.movie.height          -> gStreamMovieHeightRows
data.movie.vramX           -> _gStreamMovieVramX
data.movie.vramY           -> _gStreamMovieVramY
data.movie.loopMode        -> _gStreamMovieLoopMode
data.movie.displayMode     -> _gStreamMovieDisplayMode
data.movie.volumeTableIndex-> gStreamMovieVolumeTableIndex
data.movie.uploadMode      -> _gStreamMovieUploadMode
```

`startSector` se absolutiza al cargar aunque `volumeTableIndex != 0`, pero la reproducción INTER reemplaza esa base por el LBA del STR raíz más `source.interSectorOffset`. Por eso `movie_number` del esquema extraído elige una entrada de volumen de audio y la reproducción INTER, y no identifica una película concreta.

### 3.3 Cómo se elige el descriptor

El programa **no** busca un cuadro válido dentro del INTER. Siempre:

```text
el llamador da el ID de stream (+ claves opcionales)
    -> streamFindMovieSlot (coincidencia exacta de key.parts.id / subId / reglas de key.parts.group)
    -> _streamLoadMovieSlotState(slot)
    -> si data.movie.volumeTableIndex != 0: posiciona en INTER_LBA + source.interSectorOffset
       si no:                              posiciona en el offset absolutizado (CDF de etapa)
    -> CdCmd 0x61 play
```

#### Título

El escaneo de la raíz ISO fija el número de disco (`gGameMainPersistentState.discNumber`): etapas 1/2 presentes -> `1`; etapas 4/5 presentes -> `2`.

```c
// title.c
key = gGameSession->location;
if (gGameMainPersistentState.discNumber == GAME_MAIN_DISC_2)
    key.loc.view = 0x65;  // 101
else
    key.loc.view = 0x64;  // 100
slotParam[0] = streamFindMovieSlot(&key.loc, 0, 0);
cdCmdEnqueue(CD_COMMAND_PLAY_STREAM, 0, slotParam);
```

Ambas filas del título comparten `source.interSectorOffset = 0` (mismo video); el disco solo determina el ID de la clave. `data.movie.displayMode == STREAM_MOVIE_DISPLAY_RGB24`: MDEC de 24 bits (`displayConfigureFramebuffers` con `DISPLAY_SETUP_DEFAULT | DISPLAY_SETUP_RGB24 | DISPLAY_SETUP_NO_CLEAR | DISPLAY_SETUP_KEEP_VIEW`, valor empaquetado 0xF010). 320×240.

#### Dentro del programa

Misma ruta `streamFindMovieSlot`. El ID viene de las claves de sesión/etapa (p. ej. el bloque de campos de `gGameSession` llenado desde datos de sala/evento como `_gStageTransitionState->pendingView`). No se han decompilado todas las rutas de script que eligen el ID 100 o 101 en las etapas duales 3; el motor solo hace **ID -> slot**.

### 3.4 Descriptores duales (etapa 3): no son válidos en ambos

La etapa 3 aparece en **ambos** discos. Su lista de streaming suele tener **dos filas para la misma escena** (misma longitud y mismo par `data.movie.volumeTableIndex`, distinto `stream_id` y `source.interSectorOffset`):

```text
Misma escena
  ├─ id A + mayor source.interSectorOffset -> inicio real del clip en INTER0 (disk1)
  └─ id B + menor source.interSectorOffset -> inicio real del clip en INTER1 (disk2)
```

Ambas filas están en STAGE3 de **ambos** discos. Solo una es un inicio real de cuadro 1 en el INTER insertado; la otra cae a mitad del stream o en datos no STR de ese archivo. Los hashes de contenido coinciden entre discos en los offsets emparejados (mismo video, distinto empaquetado). No es "un descriptor válido en ambos INTER" ni video en otro idioma: es el **empaquetado por INTER de cada disco** expuesto como dos filas.

Política de extracción (`extract.py` / `extract_movies.py`):

1. Conservar inicios INTER solo si hay magic STR y **cuadro ≤ 1** en el archivo de ese disco.
2. Un dueño por `(disco, INTER, sector)` (la etapa anterior gana los inicios compartidos).
3. Una extracción por stem entre discos.
4. Longitud = distancia al siguiente inicio **validado**, o `unknown5 × 11 + pad` si la distancia es mucho menor que el cuadro esperado (evita límites falsos).

### 3.5 Ubicación de los datos y posicionamiento inicial

Absolutización de `startSector` al cargar la tabla:

- STAGE0: `startSector += gFsStageCdfBaseSectors[0]` (LBA de STAGE0.CDF)
- Carpeta: `startSector += folder.sectorOffset + gFsStageCdfBaseSectors[stage]`

Inicio de reproducción (`_streamLoadMovieSlotState` + `streamPrepareMoviePlayback`):

1. `_gStreamMovieSeekSector = startSector` (LBA absoluto en el espacio del CDF de etapa).
2. Si **`data.movie.volumeTableIndex != 0`**: **sobrescribe** `_gStreamMovieSeekSector = source.interSectorOffset + gStreamInterFile.startSector` (`gStreamInterFile.startSector` = LBA en la raíz ISO del `INTER*.STR` del disco).
3. Posiciona con `CdIntToPos(_gStreamMovieSeekSector)` / `CdRead2`.

| `data.movie.volumeTableIndex` | Contenedor | Forma de sector | Inicio |
|-------------------------------|------------|-----------------|--------|
| **`0`** | carpeta `STAGE*.CDF` | datos de usuario ISO de 2048 B | `startSector` absolutizado |
| **≠ 0** | `INTER0` / `INTER1` del disco actual | Mode 2 Form 1 de 2336 B | **solo `source.interSectorOffset`** (`0` es válido = inicio del archivo). Nunca recurre a `startSector` |

Título en STAGE0: `source.interSectorOffset = 0`, `startSector = 0x41B` serializado (no se usa para posicionar). Reproducir desde `startSector` como índice INTER arranca por error a mitad del clip (~cuadro 106).

Disposición de sector INTER:

```text
0x000  8 B    subcabecera XA
0x008  2048 B datos de usuario (cabecera STR + payload)
0x808  280 B  ECC/EDC
──────── 2336 B en total
```

Los sectores CDF extraídos de la ISO ya son de 2048 B de datos de usuario (sin envoltorio de 2336).

### 3.6 Longitud: `data.movie.frameLimit` / `unknown5` es un límite de cuadros

| Interpretación | Resultado |
|----------------|-----------|
| Como cantidad de **sectores** (incorrecta) | ~1/10 de la duración real |
| Distancia al siguiente inicio de película en el mismo contenedor | Cuadros físicos ≈ `data.movie.frameLimit`; la reproducción puede parar antes |

~**10 sectores de usuario por cuadro** (video + relleno XA). Extracción: distancia al siguiente inicio validado, si no `data.movie.frameLimit × 11 + pad`, y luego se alinean los finales de ventana a cuadro.

### 3.7 Cabecera de sector STR (2048 B de datos de usuario)

STR clásico de PlayStation:

```text
0x00  u32  magic 0x80010160
0x04  u16  índice de chunk (0 .. total-1)
0x06  u16  cantidad de chunks de este cuadro
0x08  u32  número de cuadro (monótono dentro del clip)
0x0C  u32  tamaño del cuadro demultiplexado en bytes (múltiplo de 4)
0x10  u16  ancho
0x12  u16  alto
0x14  u16  cantidad de códigos MDEC (÷2, redondeada)
0x16  u16  0x3800
0x18  u16  escala de cuantización
0x1A  u16  versión (2 o 3)
0x1C  u32  0
0x20  …    2016 bytes de payload del chunk
```

Los sectores sin magic se omiten (audio XA / relleno). Demux: concatenar los chunks `0 .. total-1` y truncar a `frame_size`.

### 3.8 Cuadro demultiplexado = bitstream MDEC BS

Misma disposición que los fondos de sala (`.bs`):

```text
0x00  u16  mdec_code_count_div2
0x02  u16  0x3800
0x04  u16  escala de cuantización
0x06  u16  versión (2 o 3)
0x08  …    bitstream VLC (words LE de 16 bits)
```

- **v2:** DC absoluto con signo de 10 bits por bloque.
- **v3:** DC diferencial Huffman (predictores Cr/Cb separados; luma compartido).

Macrobloques en **orden por columnas**. Decodificación: `bs_codec.decode_bs_frame`. Tamaños típicos: **320×240** (título), **320×192** (muchos dentro del programa) y clips menores.

### 3.9 Audio XA (películas INTER)

Los streams INTER entrelazan sectores **XA-ADPCM Form 2** con el video STR (típicamente **7 de video + 1 de audio**). Subcabecera de la película del título (USA):

```text
file=1  channel=1  submode=0x64  codinginfo=0x01
  -> estéreo, 37800 Hz, ADPCM de 4 bits
```

Tras la subcabecera de 8 bytes, el payload son 18 grupos de sonido de 128 bytes (2304 B) más padding/EDC dentro del sector crudo de 2336. La decodificación sigue `xa_decode` de FFmpeg (cabeceras de filtro en los bytes 4–11, muestras en nibbles por columnas en `16+i+j*4`): `tools/peassets/xa_codec.py`.

Las películas **CDF / ISO** (`data.movie.volumeTableIndex == 0`) se guardan solo como sectores de usuario Form 1 de 2048 bytes en el volcado extraído: **sin pista XA** (video mudo, o el audio viene de un stream MTS de tipo 2 aparte).

La extracción escribe `movie/{stem}.wav` cuando hay sectores XA; el meta recibe un objeto `xa` (cantidad de sectores, frecuencia, duración).

### 3.10 Disposición de extracción

```text
raw/movie/{stem}.str     blob de video STR normalizado a 2048 bytes
movie/{stem}.mp4         H.264 **sin pérdida** (crf0, yuv444p) + ALAC si hay XA
movie/{stem}.json        geometría, descriptor, meta de XA/codificación
movie/movies.json        catálogo
```

La codificación usa ``ffmpeg`` para ser **sin pérdida real** (idéntica bit a bit al RGB y PCM decodificados):

* **Video:** ``libx264 -crf 0 -pix_fmt yuv444p`` (sin submuestreo de croma).
* **Audio:** **ALAC** a la frecuencia XA nativa (normalmente **37800 Hz** estéreo).
* Las películas CDF son MP4 solo de video.

Este MP4 (H.264 4:4:4 y ALAC) no lo abre Windows Media Player: usar VLC, mpv, MPC-HC o ``ffplay``.

```bash
# incluido en una corrida completa de extract.py / --iso_extract
python3 tools/peassets/extract.py ... -o assets/USA
# solo películas
python3 tools/peassets/extract_movies.py --rom rom/USA --out assets/USA -j 16
# --no-audio  -> MP4 solo video para INTER
# --no-mp4    -> omite la codificación (solo json/raw)
```

### 3.11 Pendientes

- La elección en scripts del ID 100 o 101 dentro del programa está clara pero no todos los llamadores están decompilados.
- La longitud sin distancia al siguiente inicio es una estimación (`×11`); la tasa de cuadros de extracción (15 fps) también.
- El rol de `data.movie.unknown_20` sigue sin probar.
- No hay empaquetado ni recodificación de STR / XA.

---

Ver también `src/main/cdstream.c` (`_MtsHeader`, `CdStreamState`), `include/main/stream_types.h` (`StreamSlot`) e `include/main/stream.h` (utilidades MDEC).
