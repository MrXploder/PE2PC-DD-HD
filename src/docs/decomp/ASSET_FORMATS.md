> Rutas relativas a `src/decomp/`.

# Formatos de assets y de stages

Datos de stage del disco (`STAGE0.HED` / `STAGE*.CDF`): tipos de chunk, empaquetado en sectores, compresión y carga de imágenes. Todos los enteros son little-endian; los colores de VRAM son ABGR1555 (bits 0-4 R, 5-9 G, 10-14 B, bit 15 STP/semitransparencia).

| Área | Código |
|---|---|
| Constantes de layout | `tools/peassets/format.py` |
| Extraer / empaquetar | `tools/peassets/extract.py`, `pack.py` |
| Decodificación común | `tools/peassets/asset_decode.py` |
| LZSS | `tools/peassets/lzss.py`, `src/main/hasm/fsDecompressStream.s`; codificador en [`LZSS_ENCODER.md`](LZSS_ENCODER.md) |
| Imágenes / CLUT | `tools/peassets/image_codec.py`, `src/main/fs.c` |
| Base de assets | `tools/peassets/asset_db.py`, `asset_data.py` |
| Cargador de archivos | `src/main/fs.c`, `include/main/fs.h` |
| Streams de CD (MTS, STR) | [`STREAM_FORMATS.md`](STREAM_FORMATS.md) |
| Overlays | [`OVERLAYS.md`](OVERLAYS.md) |
| Modelos (TMD) | [`TMD_FORMAT.md`](TMD_FORMAT.md), `tools/peassets/model/tmd.py`, `src/main/tmd.c` |
| Bundles de recursos | [`BUNDLE_FORMAT.md`](BUNDLE_FORMAT.md), `tools/peassets/bundle.py` |
| Diálogos (CAP) | [`CAP_FORMAT.md`](CAP_FORMAT.md), `src/gameplay/cap_reloc.c`, `src/gameplay/captions.c` |
| Animación en paquetes | `tools/peassets/pkg_anim.py`, `src/gameplay/scene_runtime.c` |
| Assets en los ejecutables | `tools/peassets/exe_assets.py` |

---

## 1. Discos y contenedores de stage

El programa usa dos discos. El contenido de los stages está en archivos ISO:

| Archivo | Contenido |
|---|---|
| `STAGE0.HED` | Tabla de archivos del stage 0 y lista de streaming (tamaño fijo `0x1B80`) |
| `STAGE0.CDF` | Datos del stage 0 (lista plana de archivos) |
| `STAGE1.CDF` … `STAGE5.CDF` | **Carpetas** por stage (salas/áreas), cada una con su tabla de archivos |

Árbol tras extraer (`assets/USA/`):

```text
raw/pe2pkg/ pe2img/ …   payloads del disco sin duplicados, uno por contenido
                         nombre = id de ASSETS que lo contiene (sha1), si no {type}_{n}
pe2pkg/ pe2img/ …        formas expandidas editables, una por nombre de asset
                         pe2pkg = LZSS decodificado; pe2img/pe2clut/bs = PNG
weapons/m4a1/ …          formas expandidas de los assets con `group` = `weapons/m4a1`,
                         en lugar de su directorio de tipo (§13)
raw/audio/ audio/        streams MTS (no son chunks)
raw/movie/ movie/        películas STR de INTER*.STR / STAGE*.CDF
stage0/ stageN/          solo sidecars de empaquetado (trailer.bin, layout.json, …)
stages.json              manifiesto de empaquetado (rutas de las formas expandidas)
```

Los payloads duplicados se guardan una vez bajo `raw/{type}/`; la expansión recorre solo los raw únicos. El modo de empaquetado `matching` usa `raw/{type}/` para los tipos LZSS; en `hybrid`/`decoded` se editan los directorios expandidos.

## 2. STAGE0 y STAGE1-5

**STAGE0** (`STAGE0.HED` + `STAGE0.CDF`):

- Lista plana de archivos en orden del HED (`file_id`, `file_offset` alineado a sector).
- Lista de streaming (películas/audio): primeros `3 × 0x28` bytes del HED ([`STREAM_FORMATS.md`](STREAM_FORMATS.md)).
- `INTER0.STR` / `INTER1.STR` están en la ISO (no en el CDF).
- Los sidecars van en `stage0/<fileName>/` (por defecto `file{id}`, o un nombre de `TREE`).

**STAGE1-5** (`STAGEn.CDF`):

- Tabla inicial de carpetas: hasta `0x100` entradas `(folder_id, folder_size)`.
- Cada carpeta es un bloque alineado a sector: lista de archivos (`0xA2` ranuras), **lista de streaming** en carpeta + `0x514` (`18 × 0x28`) y después los payloads (a menudo con datos de stream tras el último archivo).
- Los sidecars van en `stageN/<folderName>/file…/`.

Las claves de carpeta y archivo en `stages.json` usan el nombre de `TREE` si existe; si no, `file12` / id decimal. El orden es siempre el del disco.

---

## 3. Chunks

Cada **archivo** de stage es una secuencia de **chunks**; cada chunk se convierte en un asset (`.pe2pkg`, `.pe2img`, `.bs`, …). Código: `tools/peassets/format.py` (`FileChunkHeader`, `unpack_chunk_payload`, `pack_chunk_payload`).

```text
STAGE*.CDF / tabla de archivos del stage 0
  └── archivo  (offset alineado a sector)
        └── chunk 0   [cabecera en sector 0][sectores de payload…]
        └── chunk 1   …
        └── chunk N   (end_flag = 0xFF)
```

El tamaño en disco de un chunk es siempre múltiplo de `0x800`; al empaquetar se infiere del payload limpio y `sector_len`.

### 3.1 Cabecera (`0x10` bytes)

Solo en el primer sector del chunk:

| Offset | Tamaño | Campo | Notas |
|---|---|---|---|
| `0x0` | `u8` | `type` | Tipo de chunk (§3.4) |
| `0x1` | `u8` | `end_flag` | `0x01` = sigue otro chunk; `0xFF` = último |
| `0x2` | `u16` | `sector_len` | Fin exclusivo de los datos **válidos** de cada sector |
| `0x4` | `u32` | `sector_count` | Longitud en sectores, incluido el de cabecera |
| `0x8` | `u32` | `load_addr` | Dirección de carga en RAM (paquetes de sala y bundles); si no, `0` |
| `0xC` | `u32` | sin uso | No lo lee el cargador; cero en las cabeceras originales |

`FileChunkHeader.chunk_size` guarda la misma longitud en bytes (`sector_count × 0x800`) y no es campo de `stages.json`. El cargador suma el conteo al sector de cabecera (`_gFsPayloadEndSector = gFsNextReadSector - 1 + sectorCount`). El empaquetador fija `end_flag`: último chunk End, el resto Continue.

### 3.2 `sector_len` y payload limpio

El cargador copia cada sector a `gFsSectorBuffers.sector` y solo trata como payload los bytes por debajo de `sector_len`. Rango válido `(0x10, 0x800]` (`format.parse_sector_len` / `validate_sector_len`); por defecto `0x800` (la extracción solo escribe el campo si difiere).

```text
Sector 0:     [0x00 .. 0x10)         cabecera
              [0x10 .. sector_len)   payload (first_cap)
              [sector_len .. 0x800)  padding (ignorado)
Sector 1, 2…: [0x00 .. sector_len)   payload (cont_cap)
              [sector_len .. 0x800)  padding
```

| `sector_len` | `first_cap` (`sector_len - 0x10`) | `cont_cap` (`sector_len`) |
|---|---|---|
| `0x800` (la mayoría) | `0x7F0` | `0x800` |
| `0x600` | `0x5F0` | `0x600` |
| `0x500` | `0x4F0` | `0x500` |

El **payload limpio** es la concatenación de los rangos válidos sin cabecera:

```text
clean_len = first_cap + (n_sectors - 1) * cont_cap

empaquetar:
  n_sectors = 1                                          si len(payload) <= first_cap
  n_sectors = 1 + ceil((len(payload) - first_cap) / cont_cap)   si no
  chunk_size = n_sectors * 0x800
```

Si la recodificación crece, el empaquetado usa más sectores que el original. Runtime: `gFsLzssInputEnd = gFsSectorBuffers.sector.bytes + sector_len` marca el límite de entrada del descompresor (`src/main/fs.c`). Una extracción antigua guardaba `sec0[0x10:0x800] + sec1[0:0x800] + …` (con padding incluido si `sector_len < 0x800`): volver a extraer, o usar `format.ensure_clean_payload` / `strip_naive_payload_padding`. `python3 tools/peassets/lzss_roundtrip_report.py --log layout_diff.log` compara sectores recodificados con los originales.

### 3.3 Operaciones

| Dirección | Función | Efecto |
|---|---|---|
| Extraer | `unpack_chunk_payload` | Lee el blob multisector, quita cabecera y padding, expande y guarda en el directorio del tipo |
| Empaquetar | `pack_chunk_payload` | Payload limpio + `sector_len` → sectores con padding y `chunk_size` |

### 3.4 Tipos de chunk

| `type` | Nombre | Extensión | Cargador (main) | Notas |
|---|---|---|---|---|
| `0x0` | Paquete de sala | `.pe2pkg` | `fsDecompressStream` | Cuerpo LZSS; los overlays cargan en `load_addr` |
| `0x1` | Imagen | `.pe2img` | `fsBeginImageColumns` + `fsUploadImageStrips` | Tiras LZSS secuenciales → VRAM |
| `0x2` | Tabla de colores | `.pe2clut` | `fsUploadImageChunk` + `fsDecompressImagePayload` | Cabecera de 16 bytes + LZSS → ABGR1555 |
| `0x4` | Bundle de recursos | `.pe2bundle` | (como paquete) | Tiene dirección de carga |
| `0x5` | Fondo de sala | `.bs` | MDEC | BS v2 → PNG (320×240) |
| `0x6` | Música | `.spk` | SndLoad / SPU | Banco `hSPK` → WAV |
| `0x7` | Ascii | `.txt` | | |

No existe el tipo `0x3`. Payload limpio por tipo: paquete = un stream LZSS; imagen = tabla de columnas + tiras LZSS independientes; CLUT = cabecera de 16 bytes + un stream LZSS; el resto, bytes opacos tal cual.

---

## 4. Compresión LZSS

Se usa en `.pe2pkg` (todo el cuerpo), `.pe2img` (cada tira es un stream) y `.pe2clut` (datos tras la cabecera de 16 bytes).

- Diccionario circular de 256 bytes.
- Bit de flag: `1` = literal, `0` = referencia.
- Referencia: offset de 8 bits, longitud de 4 bits; copia `longitud + 2` bytes. Offset `0` = fin de stream.
- El decodificador offline empieza el cursor de escritura en 0 y resta 1 a los offsets; el runtime empieza en 1 y usa índices absolutos.

Offline: `tools/peassets/lzss.py`. Runtime: `fsDecompressStream.s` (reanudable; paquetes y tiras de imagen) y `fsDecompressImagePayload.s` (no reanudable, en memoria). Mismo bitstream.

`fsDecompressImagePayload` decodifica a RAM sin tocar los cursores globales de bytes. No limpia su anillo de 256 bytes en el scratchpad, y sus lecturas de ocho bits pueden leer un byte pasado el token final. El llamador debe dar lookahead legible, historial válido para ranuras del anillo sin escribir y espacio de salida suficiente; el decodificador solo comprueba la holgura de la pila de scratch.

## 5. Paquetes de sala (`.pe2pkg`)

- Chunk `0x0`; cuerpo = un stream LZSS (tras quitar `sector_len`).
- `load_addr` es la dirección de carga en RAM si no es cero (p. ej. overlays de título y gameplay en `0x80093800`).
- Los cuerpos expandidos únicos están en `pe2pkg/` (nombre de `ASSETS` o `pe2pkg_N`); el build usa esos archivos (p. ej. `pe2pkg/title.pe2pkg`).
- Solo los stages 1-5 los usan como overlays **por sala** (`0x8017D5C0`); el stage 0 usa el mismo tipo para gameplay, título, personaje del jugador, armas, actores, mapas y menús ([`OVERLAYS.md`](OVERLAYS.md)).

| Nombre | Id canónico | Función |
|---|---|---|
| `gameplay` | `stage0/file0/1.pe2pkg` | Overlay residente |
| `title` | `stage0/file1/5.pe2pkg` | Overlay de título / demo / menú |

---

## 6. Imágenes (`.pe2img`, tipo 1)

### 6.1 Estructura

```text
Tabla de columnas (`FsImageColumn`, 8 bytes c/u), hasta x == 0xFFFF:
  u16 x          X en VRAM (origen de columna, en halfwords)
  u16 y          Y en VRAM
  u32 offset     solo el de la primera entrada se usa como inicio del stream;
                 los demás no son seeks en la ruta de carga

Terminador:
  u16 0xFFFF
  u16 term_y     puede reemplazar la altura de columna si es la segunda ranura
  u32 0

Después: tiras LZSS secuenciales
```

### 6.2 Ruta de carga (`fs.c`)

1. `fsBeginImageColumns` copia la tabla (con terminador) a `_gFsImageColumns`.
2. Prepara un rectángulo de tira de 64 halfwords por 32 filas desde la primera columna. Las columnas en VRAM alta o el modo 2 aplican el desplazamiento de página X; el modo 2 suma 128 filas solo a la primera columna.
3. `_gFsImageColumnRowsRemaining = 0x100` (salvo terminador de columna única: `0x40`, o `term_y & 0x7FFF` si `term_y & 0x8000`).
4. El cursor de descompresión apunta a `table + entry0.dataOffset` en bytes.
5. Bucle de `fsUploadImageStrips`: descomprime una tira a `_gFsImageUploadBuffer` (capacidad 4480 bytes); `LoadImage2` de 4096 bytes a VRAM conservando el resto; `y += 0x20`, `_gFsImageColumnRowsRemaining -= 0x20`; marca `_gFsStripDecodeResetPending` (el historial del scratchpad no se limpia). Al terminar una columna pasa a la siguiente (nuevo `x`/`y`) **sin** seek: el stream comprimido continúa.

Las columnas son secuenciales en el stream, no blobs independientes en cada `offset`.

### 6.3 Geometría

| Magnitud | Valor |
|---|---|
| Ancho de tira | `0x40` halfwords |
| Alto de tira | `0x20` líneas |
| Payload de tira | `0x1000` bytes |
| Alto de columna por defecto | `0x100` líneas (8 tiras) |
| Ancho en píxeles de una columna | halfwords × (16 / bpp) |

### 6.4 BPP

La transferencia a VRAM es por halfwords; la profundidad de textura es aparte:

| BPP | Píxeles por halfword | Uso |
|---|---|---|
| 16 | 1 (ABGR1555) | Color directo |
| 8 | 2 (índices) | Texturas / UI con CLUT de 256 colores |
| 4 | 4 (índices) | Fuentes / UI pequeña con CLUT de 16 colores |

El bpp **no** está en el disco. La extracción y el visor usan `guess_bpp()` (croma de halfwords + conteo de únicos). Se fija en el blob único de `ASSETS` (una profundidad, o una por columna): `ASSETS["pe2img_455"]["bpp"] = [4, 8]`. Una recodificación toma el bpp de ahí, y la tabla de columnas, altura y tamaño del chunk guardado `raw/pe2img/<stem>.pe2img` (`image_codec.pe2img_info`). Forma decodificada: solo `pe2img/<stem>.png`.

Si hay un `.pe2clut` vecino (`N±1` por índice de chunk), el exportador PNG lo aplica a 4/8 bpp (§7.4).

---

## 7. Tablas de colores (`.pe2clut`, tipo 2)

### 7.1 Estructura

```text
FsImageChunk (0x10 bytes), include/main/fs_types.h:
  u16 x, y      destino en VRAM (x en halfwords, y en filas)
  u16 h, w      alto en filas, luego ancho en halfwords
  u8  unused[8] no lo lee el cargador; cero en todo CLUT y bundle original

Después: datos de color ABGR1555 comprimidos con LZSS
  tamaño subido = w * h * 2 bytes
```

`w=256, h=6` son seis paletas de 256 colores (texturas de 8 bpp); `w=16` y alturas pequeñas son paletas de 4 bpp. Los bytes tras la cabecera no son colores crudos: llevan LZSS.

### 7.2 Ruta de carga

`fsUploadImageChunk`:

1. Construye el `RECT` con `x, y, w, h`. Las filas 245 a 255 reciben el desplazamiento Y activo y el modo 2 suma una fila.
2. `fsDecompressImagePayload` desde los bytes tras la cabecera.
3. `LoadImage2` de la paleta a VRAM.

El token final determina los bytes decodificados; el cargador no los compara con el rectángulo ni limpia su buffer de 4480 bytes. Los streams CLUT originales producen el conteo subido o dos bytes de más; algunas paletas de bundles y escenas terminan un byte corto, de modo que el último byte subido conserva el contenido anterior del buffer. La transferencia GPU redondea a palabras de 32 bits. El stream completo con su lookahead, los bytes decodificados y la subida redondeada deben caber en su almacenamiento.

### 7.3 Uso en el dibujado

Imagen y CLUT son chunks **independientes**: el disco no enlaza textura y paleta. El runtime carga la textura en una región de VRAM y el CLUT en otra (`FsImageChunk.x/y`, a menudo `(0, 255)` en UI). Al construir una primitiva (`SPRT`, `POLY_FT4`, …) fija `tpage` (página de textura) y `clut` mediante `getClut(x, y)` / `GetClut(x, y)` (`libgpu.h`):

```c
#define getClut(x, y)  (((y)<<6)|(((x)>>4)&0x3f))
```

Eso codifica el inicio de **una fila** de CLUT. Para un CLUT multifila cargado en `(cx, cy)` con alto `h`: fila 0 → `getClut(cx, cy)`, fila `h-1` → `getClut(cx, cy + h - 1)`. Distintos sitios de dibujo pueden elegir filas distintas del mismo bloque. Ejemplo: `_loadUiDrawDiskSwapMessage` selecciona `(0, 255)` con `GetClut`, donde cargan varios CLUT del stage 0.

### 7.4 Coloreado offline de PNG

El exportador no sabe qué Y de `getClut` usará la textura. Heurística: preferir un `.pe2clut` vecino (`N±1` en el mismo archivo); si tiene varias filas (`h > 1`), puntuar cada una y elegir la más **variada** (evita filas monocromas). Ejemplo, `stage0/file30500`: `0.pe2clut` en `(0, 255)`, `w=256`, `h=6`; `1.pe2img` de 8 bpp (dos columnas en x=896 y 960). La fila 0 tiene ~27 verdes únicos (mapa monocromo); la fila 1 tiene 255 colores variados (correcta); las filas 2-5 están vacías o dispersas.

### 7.5 Ocupación del título (STAGE0)

Orden de archivos en el HED (nombres de `TREE`): **gameplay** (archivo 0), **title** (1), **title_screen** (2, fondo + chrome) y **ui** (20162, las dos texturas de UI). El arranque carga el overlay de título del archivo 1; `_titleInitializeScreenTask` encola el recurso de pantalla de categoría 2 `20100` con `cdCmdEnqueueDisplayResource(1, 0, CD_COMMAND_DISPLAY_LOAD_MENU)` y llama a `textUploadPalettes`.

| Chunk | Asset | VRAM (halfwords) | Declarado como |
|---|---|---|---|
| `title/sounds` | `sounds/common/bank` | SPU | `sound_bank` |
| `title/font_image` | `ui/font/image` | `(960, 256)` 64×256 | `ui/font/texture`, 4 bpp; sus paletas son `ui/font/glyph_palettes` de main (`palettes_from`) |
| `title/dialogue_palette` | `dialogue/palette` | `(256, 243)` 64×6 | crudo: colores de glifo y placa del diálogo, para la página de fuente de diálogo en `(384, 0)`; sin declarar |
| `title/sheet_image` | `ui/sheet/image` | `(896, 256)` 64×256 | atlas de 51 sprites, `ui/sheet/atlas` |
| `title/sheet_palette` | `ui/sheet/palette` | `(0, 240)` 256×3 | filas 240 y 242: paletas de los sprites; fila 241: la del retrato |
| `title/package` | `title/package` | RAM `0x80093800` | overlay de título |
| `title_screen/background` | `title/background` | banda de dibujo 320×240 | `bs` |
| `title_screen/chrome_palette` | `title/chrome_palette` | `(0, 255)` 256×6 | sube seis filas, rellena la fila 0 |
| `title_screen/chrome_image` | `title/chrome_image` | `(768, 256)` 128×256 | `title/chrome_left`, `chrome_right`, 8 bpp |

La fuente de UI nunca se dibuja desde el bloque guardado tras ella: sus glifos usan el relleno y los dos contornos que `textUploadPalettes` escribe en `(976, 511)`. `textUploadPalettes` también escribe la fila 243 del bloque de diálogo (`text_clut0`), que nada dibuja; la fila 247 tampoco se dibuja (§7.6).

El CLUT del chrome `(0, 255)` `h=6` ocupa la última línea de la banda de dibujo y la franja de CLUT de 32 líneas (`y=240…271`): no marcar `isbg` un env de 256 de alto en `y=240`.

**El chrome es un atlas de sprites**, no cadenas C. `_titleDrawChromeRow` dibuja un `SPRT` con `x0=-0x80`, `w=0x100`, `h=0x10`, `u0=0`, `v0=atlasV`, código `0x66` (con sombreado y semitransparente), clut `0x3FC0` = `GetClut(0, 255)` y tpage `0xE10002BC` (8 bpp, ABR 1, **dtd=1**, origen de página `(768, 256)`). `brightness` da el mismo byte a R, G y B: 0 no aporta nada con mezcla aditiva y 0x80 da el color sin escalar. El paquete de modo de dibujo se antepone tras el sprite para que se ejecute antes.

| `atlasV` | Fila |
|---|---|
| `0x00` | Indicación de pulsar inicio |
| `0x10` | Aviso de copyright |
| `0x20` | Resaltado de cursor |
| `0x30` | Nueva partida |
| `0x40` | Continuar |
| `0x50` | Opciones |

### 7.6 Fuente de UI (EXE principal) y `textUploadPalettes`

Las métricas de glifos no son un chunk del CDF: están en `SLUS_010.42`.

| Tabla | VA | Cantidad | `glyphTable` | `vBias` (`textDrawString`) |
|---|---|---|---|---|
| `_gFontGlyphsMedium` | `0x8005EFB0` | 224 (`0x20`…`0xFF`) | 0 (`TEXT_GLYPH_TABLE_MEDIUM`) | 38 (`TEXT_GLYPH_V_BIAS_MEDIUM`) |
| `_gFontGlyphsLarge` | `0x8005FA30` | 224 (`0x20`…`0xFF`) | cualquier valor distinto de `TEXT_GLYPH_TABLE_MEDIUM` (0) y `TEXT_GLYPH_TABLE_SMALL` (5) | `-128` (byte `0x80`) |
| `_gFontGlyphsSmall` | `0x800604B0` | 91 (`0x20`…`0x7A`) | 5 (`TEXT_GLYPH_TABLE_SMALL`) | 0 (`TEXT_GLYPH_V_BIAS_SMALL`) |

- `_uiDrawUnderlinedLabel` fija `glyphTable` a `TEXT_GLYPH_TABLE_SMALL`.
- Cara mediana: suma 38 texels a la V de cada glifo antes de guardarla en el byte sin signo del sprite; los orígenes V 0..112 pasan a filas 38..150 de la página.
- Cara grande: `-128` equivale a sumar 128 módulo 256; los orígenes V 0..116 pasan a filas 128..244.
- Cara pequeña: 0 texels; orígenes V 0..114 sin cambio.
- Los comandos en línea `\sM`, `\sL`, `\sS` (mayúscula o minúscula) seleccionan el mismo sesgo sin cambiar `glyphTable`.
- `u`/`v` de `_FontGlyph` son **texels locales a la página** 4 bpp en `(960, 256)`, con `vBias` sumado a `v`. `w`/`h` del SPRT son `widthMinusOne+1` / `heightMinusOne+1`. El kerning por pares acorta el avance 2 píxeles (1 si `glyphTable` es `TEXT_GLYPH_TABLE_SMALL`). `xOffset` / `yOffset` son offsets en píxeles con signo.

`textUploadPalettes` (`src/main/textutil.c`):

| Origen | Tamaño | Destino de `LoadImage` | clut GPU |
|---|---|---|---|
| `_gTextFontPaletteWords` | 32 palabras de 32 bits / 64 colores (4×16) | `(0x100, 0xF3)` = `(256, 243)`, `w=0x40`, `h=1` | `0x3CD0` / `0x3CD1` / `0x3CD2` / `0x3CD3` |
| `_gTextGlyphPaletteWords` | 24 palabras de 32 bits / 48 colores (3×16) | `(0x3D0, 0x1FF)`, `w=0x30`, `h=1` | relleno `0x7FFD` / contorno de texto translúcido `0x7FFE` / contorno normal `0x7FFF` |

Ambas transferencias cubren sus arrays residentes completos; los anchos cuentan colores de 16 bits, no elementos `u_long`. El cargador encola las copias sin esperar a la GPU. Las listas sin uso `_gTextFontPaletteUploadList` y `_gTextGlyphPaletteUploadList` tienen cada una un registro de copia y un terminador; la de glifos nombra `(256,240)` en lugar del destino real `(976,511)` (propósito original sin determinar).

Los rellenos opacos de glifo (`_textDrawGlyphImmediate` / `_textDrawGlyphFill`) usan **solo `0x7FFD`**: los índices 0-10 son transparentes y 11-15 la letra. El doble SPRT (`0x7FFD` + `0x7FFF`) es una segunda capa (`0x64` + `0x67`). El índice 5 de la página 4 bpp es padding de celda: el clut `(256, 243)` lo mapea a gris medio; `0x7FFD` lo omite.

---

### 7.7 Assets embebidos en los ejecutables

Algunos datos están dentro de `SLUS_010.42` y no en chunks del CDF. Se catalogan por **dirección** en `asset_db.EMBEDDED_ASSETS` (binario, VA de carga, tamaño exacto, extensión) y pasan por el almacén normal:

```text
raw/mcsave/mc_save_header.mcsave        512 bytes, idéntico al corte de main.exe
mcsave/mc_save_header/meta.json         forma expandida
                     /clut.png
                     /icon0.png … icon2.png
```

`extract.py` los corta justo después de copiar `main.exe`, en todos los modos; la forma decodificada la produce `materialize_inflated` (con `--raw-only` solo se guardan los bytes). `--skip-embedded` lo desactiva; sin Pillow, solo avisa. `exe_assets.py` contiene el corte y el decodificador. Aparte, el build obtiene los mismos bytes con un segmento splat `databin` hacia `asm/USA/incbin/`, regenerado en cada split.

#### Cabecera de guardado de memory card (`main.exe` `0x0516FC`, VA `0x80060EFC`)

Una cabecera de 512 bytes, mutable, escrita al crear el archivo de guardado. `_gMcFileHeader` es el objeto completo y `_gMcSaveSections[0]` apunta a él. El título inicial de datos corruptos se reemplaza antes de los guardados normales; los checksums cubren toda la cabecera (paleta e iconos incluidos). La etiqueta `Mc_SaveHeaderBody` marca el título en el byte 4.

| Off | Tamaño | Campo |
|---|---|---|
| 0x00 | 2 | magia `"SC"` |
| 0x02 | 1 | flag de icono `0x11`-`0x13`; el nibble bajo es el número de frames (3) |
| 0x03 | 1 | número de bloques (1) |
| 0x04 | 0x40 | título Shift-JIS terminado en NUL |
| 0x44 | 0x1C | bytes retenidos entre título y CLUT; función sin determinar |
| 0x60 | 0x20 | CLUT de 16 entradas 5-5-5; entrada 0 transparente |
| 0x80 | 0x80 x3 | frames de icono, 16x16 4 bpp, nibble bajo = píxel izquierdo |

El constructor del título no comprueba límites: un título actual puede ocupar 66 bytes, invadiendo los bytes retenidos sin llegar al CLUT.

#### Assets en paquetes overlay

Los paquetes overlay llevan assets como registros cuyo `source` es el paquete y cuyo `include` hace que el build genere el inicializador que incluye la declaración C (`build/include/assets/<id>.inc`). El id es `<package>_<kind>_<offset>`; el contenido repetido en varios paquetes tiene un solo registro, en el primer paquete por nombre, y los demás incluyen ese id.

| `ext` | `type` | Contenido |
|---|---|---|
| `.img` | `image` | palabras de textura empaquetadas, subidas por una lista `GpuImageUpload` |
| `.clut` | `clut` | una fila de paleta: subida, o mezclada con la fila que se sube |
| `.morph` | `morph_deltas`, `morph_normals` | deltas por vértice y normales destino de un `ModelMorph` |
| `.path` | `movie_path`, `camera_path` | una posición (o transformación de cámara) por frame de película o escena |
| `.motion` | `motion_curve` | movimiento por frame de un objeto o figura: posiciones, ángulos |
| `.motion` | `sprite_schedule` | qué sprites muestra un objeto en cada frame de un estado (`actor_341700`: cuatro ranuras por frame, que indexan su tabla de offsets, que sigue en C) |

Una pista puede llevar un flag por paso en el bit libre de una coordenada (`dryfield_night_gas_station_motion_0AFC0`: 100 `SVECTOR` cuyo `vx` bit 0 es la visibilidad de los sprites parpadeantes de la sala en ese paso).

`include` es el ancho de elemento del inicializador (`'u8'`, `'u16'` o `'u32'`); la lista es plana, así que la elisión de llaves llena cualquier array o struct de ese ancho. Un registro con miembros de anchos distintos usa `"include": 'layout'` y un `layout`: formato `struct` de Python para **un** registro, limitado a `b B h H i I` y padding `x`. `tools/buildsteps/gen_asset_inc.py` escribe una línea de valores por registro, sin llaves (`ViewCamera x[400][2]` es `'9h 2x 3i I'`: un `MATRIX` y un `u32`). El padding compila a cero y el generador rechaza registros con padding no nulo. El layout llega al generador en la línea de comandos de la regla `asset-inc`, así que cambiarlo reconstruye el include. Un asset con forma e `include = true` genera el `c_source` de su codec como `assets/<name>.inc` (`tools/buildsteps/gen_shape_inc.py`), que un fuente incluye completo fuera de cualquier definición.

#### Assets con forma (`shaped`)

Los datos estructurados se declaran por su **forma**: `tools/peassets/shape/<family>.toml` lista los campos de cada forma (tipo, valor por defecto, doc), la forma que extiende (`base`) y los lugares guardados donde se escribe (`outputs`); `shape/<family>.py` es el codec (decodifica una instancia desde esos lugares y la recodifica exacta). Un asset de tipo `shaped` nombra su `shape` y, por salida, el asset guardado:

```toml
[item]
type = "shaped"
shape = "effect_item"
outputs = { catalog = "catalog", info = "text" }
```

Una salida nombra el asset de su propio grupo por nombre local, y el de otro grupo o uno sin grupo por ruta: `{ asset = "items/battery/catalog" }`.

La instancia, `<group>/<local name>.toml`, es la forma decodificada y editable: declara primero su `shape` (debe ser la del asset) y luego solo los campos distintos de su valor por defecto. El extractor la escribe desde las salidas y falla si no recodifica a ellas; `python3 tools/peassets/shape check` compara cada instancia con el disco. Una salida que guarda un objeto C se construye desde la instancia.

La familia de ítems (`shape/item.toml`) tiene `item` (nombre, descripción, forma sin identificar, precio y restricciones) y seis formas que lo extienden, una por tipo de panel: `effect_item` (ids 0x01..0x5F), `parasite_energy` (0x0F..0x32; salida extra `menu`), `armor` (0x60..0x7F), `weapon` (0x80..0x9F), `ammunition` (0xA0..0xBF) y `key_item`. Cada una escribe tres salidas:

- `catalog`: sus campos de nombre y descripción en gameplay, un `txt` embebido localizado por dirección.
- `info`: el texto informativo de su archivo de vista previa, si lo tiene (los ids de ítem clave 0x12F y 0x130 no).
- `descriptor`: su fila en la tabla de descriptores de gameplay (`ItemDesc`); la clasificación es el `category` de la forma (0, 2, 3 o 4) sobre un nibble propio (`caliber`, `medicine`, `weapon_class`). Un id sin uso que conserva archivo de vista previa declara `blank_row`.

Los desplazamientos de línea de las hojas (`\U`/`\D`) no se guardan: todas siguen cuatro avances fijos que aplica el codec (`shape/item.py`). Cada grupo de ítem posee todo lo que contiene bajo nombres locales, aunque los bytes coincidan con los de otro; solo el almacén raw se comparte.

El catálogo `inventory/catalog` (forma `item_catalog`) lista los ítems por id y escribe ambas tablas de descriptores, `gItemDescriptors` (0x00..0xBF) y `gItemKeyDescriptors` (0x100..0x17F), cada una un `item_descriptor_table` embebido en el grupo `inventory`, más el texto de catálogo vacío al que apuntan las filas sin ítem (`empty`). Con `include = true` lo escribe todo como C en `assets/inventory/catalog.inc`, que `src/gameplay/item_catalog.c` incluye completo: textos por orden de dirección y luego las dos tablas. El `.rodata` original termina en un byte sobrante (`junk`; valor distinto por región: 0x97 US, 0xDF Europa, 0xA6 Japón); se escribe como escalar `u8` porque el link alinea las secciones de cada objeto a palabra (`SUBALIGN(4)`). Los textos siguen como arrays con nombre del mapa de símbolos de gameplay, no como literales: GCC fusionaría literales idénticos, los colocaría tras la tabla en orden inverso y añadiría un terminador que algún objeto no tiene.

Su instancia lista los ids por tipo (`items` 0x01..0x0E y 0x33..0x5F, `parasite_energy` 0x0F..0x32, `armor`, `weapons`, `ammunition`, `key_items`); el codec coloca cada id en su tabla y rechaza ids fuera de su sección. Un id no listado es la fila vacía (una fila en línea `{ price, classification, flags, text }` aún se lee, para un id cuyo ítem no tiene grupo). Un codec puede leer otras instancias mediante `shape.Context`: las tablas del catálogo se arman desde los ítems, así que su instancia se decodifica después y cada include de forma depende de todas las instancias.

Un registro nuevo requiere volver a extraer (`python3 ninja_config.py -iso_min`) antes de que el build lea su archivo `raw/`. Agregar otro asset embebido: una entrada en `EMBEDDED_ASSETS` y, si es un formato nuevo, una extensión en `TYPE_DIR_BY_EXT` y una rama en el despacho de materialización. `exe_assets.scan_for_save_headers` es el escaneo por firma que encontró el bloque y sirve si una versión lo mueve; la extracción usa el catálogo.

---

## 8. Fondos de sala (`.bs`)

- Chunk `0x5`; bitstream MDEC PSX **BS v2** (mismo formato de frame demultiplexado que STR v2):

  | Offset | Tamaño | Campo |
  |--------|--------|--------|
  | 0 | u16 | `mdec_code_count_div2` |
  | 2 | u16 | magia `0x3800` |
  | 4 | u16 | escala de cuantización del frame |
  | 6 | u16 | versión (`2`) |
  | 8 | … | bitstream VLC (palabras LE de 16 bits, MSB primero tras intercambio de bytes) |

- Macrobloques de 16×16 en orden **por columnas** (arriba→abajo, luego la columna siguiente); cada MB es Cr, Cb, Y1, Y2, Y3, Y4 (bloques de 8×8). Los fondos son de **320×240** (20×15 MB).
- Extracción: `raw/bs/*.bs` → `bs/*.png` con `tools/peassets/bs_codec.py` / `asset_decode.materialize_bs_asset`. Una recodificación toma el cuantizador de la cabecera del chunk guardado.
- `matching` usa `raw/bs/` (identidad de bits). `hybrid`/`decoded` (o `matching` sin raw) recodifican PNG→BS v2 con `encode_bs_v2` (DCT con pérdida; usa `quant_scale` del meta si existe).
- Suelen ir con un CLUT y/o una imagen superpuesta en el mismo archivo de stage.

---

## 9. Modelos y animación

No hay tipo de chunk de modelo ni de animación: ambos viven dentro de los paquetes overlay `.pe2pkg`, junto al código de sala o actor que los usa ([`OVERLAYS.md`](OVERLAYS.md)).

### 9.1 Dónde están

El índice está en un binario y el contenido en otro. `gPlayerActorWeaponAnimationBanks` y `gCompanionAnimationBanks` están en el `.data` del overlay **gameplay**, pero sus direcciones apuntan a *otras* ranuras de RAM (los paquetes que se cargan encima):

| Tabla | VA | Entradas | Destinos | Ranura |
|---|---|---|---|---|
| `gPlayerActorWeaponAnimationBanks` | `0x80112D6C` | 34 | `0x8012A0D8`–`0x8012EDD0` | armas, `0x8011D1C0` |
| `gCompanionAnimationBanks` | `0x80113368` | 8 | `0x8016CB98`–`0x801772E8` | compañero, `0x80167A70` |

`gPlayerActorWeaponAnimationBanks` se indexa con `GameActor.animationBankIndex` (`gPlayerActorWeaponAnimationBankBases[...] + gPlayerStatus.weapon`): una entrada solo tiene sentido mientras está cargado el paquete de *esa* arma. La misma VA significa cosas distintas según el paquete residente, y una entrada cuyos punteros caen todos dentro de un paquete es de ese paquete (así `pkg_anim.py` atribuye bloques).

### 9.2 Bloques de animación

Layout, según `animationBindModelContext` / `animationResetSlot` / `animationResetRemappedSlot` en `src/gameplay/scene_runtime.c`:

```text
entrada de tabla ─→ AnimationSet*[]        ranura 0 sin uso; NULL = hueco

AnimationSet (tipos en include/gameplay/animation.h):
  0x00  const AnimationRecord* records            registros de 4 bytes compartidos (keyframe/control)
  0x04  const u16*             trackStartIndices  primer índice de registro absoluto por pista de parte de modelo
  0x08  const void*            poseBanks[8]       bancos indexados por la codificación de la pista (1 o 4)

AnimationRecord (4 bytes):
  0x00  u16 wordOffset     offset en palabras del banco de poses, o índice de registro absoluto en un salto;
                           ignorado por un registro de fin
  0x02  u8  durationFrames frames para interpolar hasta el keyframe;
                           ignorado por registros de control
  0x03  u8  flags          nibble bajo elige el banco de poses, 0x30 los bits de cue;
                           0x80 marca control, valores 0xC0..0xFF terminan la pista
```

Formatos de banco de poses, despachados por `animationTickSlotPose` según `AnimationSlot.poseEncoding`:

| `flags & 0xF` | Tipo de banco | Layout |
|---|---|---|
| 1 | `AnimationPackedPose` | seis halfwords con signo: traslación local XYZ y ángulos de Euler XYZ |
| 4 | `AnimationPackedRotation` | `s32 rx:11, ry:10, rz:11` |

**Recorrido de clip.** La entrada *n* de la tabla de índices da el primer registro de la pista de la parte *n*; los registros siguen hasta uno con `flags >= 0xC0`. La tabla de índices no tiene terminador explícito y parar en el primer valor no ascendente no basta (más allá del final sigue habiendo `u16` ascendentes plausibles). El límite es el array de registros: va de `records` a `trackStartIndices`, y ningún índice puede alcanzar la distancia en bytes entre ambos dividida por cuatro. Ejemplo: registros en `0x8011D980`, índices en `0x8011DAB0` → 0x130 = 304 bytes = 76 registros; la tabla `0 4 8 … 72, 0` da 19 clips de 4 registros y el último empieza en 72 (72 + 4 = 76). Esa propiedad se cumple en los 1767 sets de todos los paquetes y se emite como `walk_consistent` en la salida de la herramienta.

### 9.3 Streams de modelo (TMD)

Contenedor (`TmdSource`), stream de paquetes, layouts de elementos y referencia por opcode: [`TMD_FORMAT.md`](TMD_FORMAT.md). Los arrays de un modelo empaquetado son `[skeleton][part vertex counts][vertices][normals][face stream][TmdSource]`, y el registro apunta a cada uno. El esqueleto tiene un `TmdBone` por parte (matriz local inicial e índice de padre). El stream son paquetes `[id][handler slot][dims][payload]` terminados en `TMD_STREAM_END` (`0xFFFFFFFF`).

Los streams se cortan a `raw/tmd/*.tmd` (tipo `tmd`), solo crudos. Un modelo que un grupo declara completo, con sus ranuras de textura, es de tipo `model`: sus bytes desde el primer array hasta el fin del registro son `raw/model/<name>.model`, y `tools/peassets/model` lo escribe como USD.

### 9.3.1 Las pistas se enlazan una a una con las partes del modelo

La tabla de índices de un set tiene exactamente una entrada por **parte de modelo** ([`TMD_FORMAT.md` §2.1](TMD_FORMAT.md#21-0xfffffffe-termina-un-grupo-de-comandos)); lo que `pkg_anim.py` llama "clips" son pistas por hueso:

| Paquete | Partes | Pistas por set | Sets |
|---|---:|---:|---:|
| `actor_800200`, `actor_800300` | 19 | 19 | 34 |
| `kyle_800101`–`kyle_800104` | 20 | 20 | 34 |
| cada arma | 1 | 19 | 44 |

Un arma es una sola parte, sus bloques salen de `gPlayerActorWeaponAnimationBanks` y 19 es el número de partes del personaje del jugador: el paquete del arma lleva la animación del *jugador* para esa arma, que mueve el esqueleto del jugador. La pose de reposo no sale de aquí sino del `TmdSource`; la animación reemplaza la matriz local de cada hueso y reutiliza los mismos enlaces de padre.

### 9.3.2 Reproducción de un clip

Un set tiene una pista por hueso; una pista es una serie de registros de 4 bytes:

| Campo | Significado |
|---|---|
| `wordOffset` | offset del banco de poses en palabras de cuatro bytes, o índice de registro absoluto en un salto; ignorado por un registro de fin |
| `durationFrames` | duración positiva del segmento en frames, para interpolar hacia este keyframe; ignorado por registros de control |
| `flags` | `0x80` marca una entrada de control; los valores sin signo `0xC0..0xFF` terminan la pista (control y stop activos) |

**Dos de los registros son de control, no keyframes.** Leerlos como poses convierte un clip de 63 ticks en uno de 320 frames: el par final `0x80`/`0xC0` guarda 129 + 128 en `durationFrames`, que nunca se lee en una entrada de control (continúa en `wordOffset` o termina la pista).

**La codificación de pose pertenece a la pista, no al registro.** `animationInitDirectSlot` la toma una vez (`slot->poseEncoding = recordFlags & ANIMATION_RECORD_POSE_ENCODING_MASK`) y `animationTickSlotPose` lee `poseEncoding = slot->poseEncoding` en todos los registros siguientes; los registros de control llevan 0 en esos bits.

- Codificación **1** (`AnimationPackedPose`): seis `s16`, traslación local XYZ y ángulos de Euler XYZ, 4096 unidades por vuelta. Una pose ocupa tres palabras y el offset del registro debe señalar el inicio de los 12 bytes. La reproducción usa vistas en bytes para esos offsets.
- Codificación **4** (`AnimationPackedRotation`): una palabra dividida 11/10/11, cada componente desplazado `<< 3`; sin traslación (el hueso conserva su offset de reposo). La raíz usa la 1 y las extremidades la 4.
- La máscara conserva los cuatro bits (0-15) y no valida el índice de banco. La reproducción indexa la tabla de ocho bancos antes de despachar el decodificador, así que la codificación debe ser menor que `ANIMATION_POSE_BANK_COUNT` aunque su decodificador no esté soportado.

**La reproducción interpola.** `_animationBlendTranslationRotation` / `_animationBlendPackedRotation` decodifican la pose actual y la siguiente y pasan sus ángulos a `_animationBlendRotation`. Entre dos keyframes de banco mezcla los componentes de Euler con un par GTE `GPF`/`GPL`, con `timeLeft / timeSpan` como peso de la pose actual. Cuando un extremo es la pose en buffer del contexto, calcula siguiente * inversa(actual) como ángulos de Euler al entrar en esa transición, los escala por el peso de la siguiente pose y compone la rotación resultante con la actual. Se actualiza la rotación de la coordenada local y se marca obsoleta su composición, o se devuelve una pose sin empaquetar; los decodificadores escriben aparte la pose codificada pedida. Una pista más corta que su set mantiene su última pose; el set se repite completo.

Un frame es: muestrear la pista de cada hueso, construir una matriz local y componer con los padres como la pose de reposo. Los ángulos usan `4096` por vuelta y el orden de rotación es el de `RotMatrix` de PsyQ (Z, luego Y, luego X: `M = Rx·Ry·Rz`).

### 9.4 Abierto

- **Opcodes de modelo.** Aridad y layout de elementos resueltos para dos de las 23 familias de dibujo; el resto en [`TMD_FORMAT.md` §5](TMD_FORMAT.md#5-referencia-de-opcodes) y [§6](TMD_FORMAT.md#6-pendiente-por-conocer).
- **Bits de cue de `flags`.** `0x10` y `0x20` aparecen en algunos keyframes y no están decodificados; un handler de frame los lee del registro que le da `animationGetCurrentRecord`.
- **Bancos de poses.** El número de huesos por modelo es el de partes delimitadas por `0xFFFFFFFE` en el stream; el bloque por parte que consume `tmdDrawModelStream` es un `GfxCoord` (0x50 bytes, `workm` en `+0x24`) cuyos padres (`.parent`) se construyen en runtime. `0xC8` resultó ser un pase de transformación de vértices ([`TMD_FORMAT.md` §3.4](TMD_FORMAT.md#34-pase-de-transformación-previo-0xc0--0xc4--0xc8)), no datos de hueso.
- **Importar.** Volver de OBJ a stream requiere recodificar byte a byte las palabras finales; primero exportar.

### 9.5 Almacenamiento

| Tipo | Almacén | Motivo |
|---|---|---|
| Streams de modelo | `raw/tmd/{pkg}_model_{off}.tmd` | rangos contiguos, cada uno un asset autocontenido; la entrada del mapa lleva los arrays de vértices/normales de `TmdSource` si se encuentra |
| Bloques de animación | *no se guardan* | no son contiguos |

`.tmd` está en `RAW_ONLY_EXTS`: localizado pero no decodificado. Quitar la extensión de ese conjunto cuando exista una rama de materialización.

**Los modelos se nombran por contenido, en `asset_data.MODELS`.** Un stream se deduplica por SHA-1; sin catálogo lo nombraría el primer paquete escaneado (orden alfabético, no significado). `MODELS` mapea el SHA-1 del stream a un nombre, que sigue a la malla en cada paquete que la comparte y también se muestra en el árbol de overlays del visor. Se escribe a mano y se conserva al regenerar con `dump_asset_db.py`, igual que los campos extra de `ASSETS`.

Los inicializadores generados que incluye una unidad C para un modelo propio (`build/include/assets/<name>_{skeleton,partVerts,verts,normals,stream}.inc`) usan ese nombre (`desert_chaser_body_stream.inc`) y todos los paquetes que llevan la malla comparten un mismo conjunto de archivos. Un modelo ausente del manifiesto detiene el build hasta que `dump_asset_db.py` lo añada.

Un modelo común a varios tipos de enemigo lleva un nombre grueso de la familia (`stalker_burst_torso`, `golem_beam_sword`, `stinger_body`). Unos pocos streams son compartidos por mallas con vértices distintos: no son duplicados, así que los includes de cada versión toman el nombre de su tipo (`gray_stalker_burst_arm_left`), y una segunda versión dentro de un paquete suma su offset de registro (`tools/buildsteps/gen_model_inc.py`, `include_names`).

Hay 572 streams localizados en 212 paquetes; la deduplicación SHA-1 los reduce a **298 únicos** (274 son mallas compartidas). Ver [`TMD_FORMAT.md` §2.2](TMD_FORMAT.md#22-rechazo-de-flujos-falsos).

**Los bloques de animación no se pueden cortar igual:** sus piezas están repartidas por el paquete (la tabla `AnimationSet*[]` casi al final; los sets y sus registros casi al inicio). Los tramos medidos cubren 91-99 % del paquete (`pe2pkg_11`: piezas de `0x00004` a `0x0CF18` de 53 332 bytes), así que un rango "de animación" sería casi una copia del paquete. No hay blob que guardar hasta poder delimitar cada banco de poses, lo que requiere el número de huesos del stream del modelo.

| Herramienta | Función |
|---|---|
| `tools/peassets/model/tmd.py` | localiza streams y los corta a `raw/tmd/` |
| `tools/peassets/pkg_anim.py` | recorre la estructura de clips; informa, no guarda |
| `tools/peassets/pkg_overlay.py` | familia → overlay → asset embebido, para el árbol Overlays del visor |
| `tools/peassets/mesh_view.py` | visor de mallas por software (canvas Tk) |

Las dos primeras corren desde `extract.py`, necesitan el conjunto completo de paquetes y no hacen nada tras una extracción mínima (que solo materializa los dos overlays que divide el build).

### 9.6 Visor

La pestaña **Overlays** de `tools/peassets/viewer.py` es un segundo árbol junto al del CDF: familia → overlay → asset embebido, leído del paquete. Un nodo de modelo dibuja la malla en la pestaña **Model** (arrastrar rota, rueda hace zoom, arrastre derecho desplaza; sólido/alambre/puntos; backface culling activado) y escribe los arrays de `TmdSource`, los opcodes sin decodificar y la característica de Euler `V - E + F` como comprobación del decode de caras; un nodo `anim` lista sets y clips. Los modelos de un paquete son los que declara el manifiesto de overlays (o `configs/USA/resident.toml` para las imágenes residentes), leídos de su registro `TmdSource` (`model.tmd.declared_records` / `read_source`); los bloques de animación se localizan al expandir el nodo y se cachean por paquete.

La malla sale del codec `tools/peassets/model/mesh.py`, el mismo que usa `model preview` para escribir USD. Solo se dibujan caras, sin texturas ni UVs. Los personajes se posan con su esqueleto de reposo: el stream se divide por `0xFFFFFFFE` en partes (una por hueso, vértices en el marco local del hueso) y el esqueleto está en el `TmdSource` ([`TMD_FORMAT.md` §2.1](TMD_FORMAT.md#21-0xfffffffe-termina-un-grupo-de-comandos)). El selector **Part** aísla la geometría de un hueso; la última parte contiene primitivas ya transformadas y no se sostiene sola.

Visibilidad y sombreado vienen de lugares distintos, como en el hardware ([`TMD_FORMAT.md` §7](TMD_FORMAT.md)): el backface culling es `NCLIP` sobre los puntos proyectados (como `tmdDrawStreamGt3`); las normales guardadas alimentan `NCCT` (solo iluminación) y culling con ellas elimina superficie real. La profundidad se ordena descendente, porque `SZ3` crece con la distancia.

---

## 10. Música (`.spk`) y otros tipos

### 10.1 Bancos de sonido (`.spk`)

- Chunk `0x6`, magia **`hSPK`**. Se pasa a `SndLoad_*` y luego a `SpuWritePartly`.
- Payload limpio (`tools/peassets/spk_codec.py`):

  | Offset | Campo |
  |--------|--------|
  | 0 | `u32` `tag`, el FourCC `hSPK` `0x4B505368`; el cargador lo copia y no lo valida |
  | 4 | `u16` `bankId` (nibble alto = tipo de banco para `sndBankAllocTables`) |
  | 6 | `u8` `imageKind` (`SOUND_BANK_IMAGE_SEQUENCE` 0, `SOUND_BANK_IMAGE_SCRIPT` 2) |
  | 7 | `u8` `groupCount` |
  | 8 | `u8` `layerCount` (registros de capa de muestra; se copia a `SndBank::layerCount`) |
  | 9 | `u8` `unknown_9` (sin lector en el cargador) |
  | 0xA | `u16` `waveBlockOffset` (inicio de subida de muestras, en bloques de 64 bytes, sumado a la base SPU) |
  | 0xC | `u8` `transferSectors` (sectores a los que termina de esperar una carga fallida) |
  | 0xD | `u8` `unknown_D` (sin lector en el cargador) |
  | 0xE | `u16` `imageBytes` (bytes de la imagen de programa; el cargador redondea la copia a 4) |
  | 0x10 | `s32` `waveBytes` (tamaño del pool SPU-ADPCM) |
  | 0x14 | tabla de grupos (`4 × groupCount`) + tabla de capas (`0x14 × layerCount`) |
  | 0x800 | programa: cabecera `hONE`, su tabla de offsets de entradas, y el script de cada entrada (`oneC` + `oneV` … + `endC`) |
  | `align16(0x800+align4(imageBytes))` | pool de muestras SPU-ADPCM |

- Cada `SndBankLayer.waveAddr` serializado es un offset en bytes dentro del pool (frames ADPCM de 16 bytes, ~22050 Hz mono); el programa lo rebasa a dirección SPU absoluta tras subir el pool.
- **Un banco es un contenedor; una muestra es un asset.** Las tiradas distintas del pool, una por `waveAddr` en orden de dirección, son las ranuras de muestra del banco. Una muestra se identifica por el SHA-1 de sus bytes ADPCM guardados, y el mismo sonido está en muchos bancos (2932 ranuras en 472 bancos contienen 2289 muestras distintas). `asset_data.ASSETS` tiene una entrada `sample` por sonido distinto y el campo `samples` del banco nombra la muestra de cada ranura en orden. Los nombres sobreviven a la regeneración por SHA-1; una muestra nueva se llama `<bank>_sample_<slot>` por el primer banco que la tiene. Lo que añade una ranura (nota raíz, envolvente, volumen, pan) es del banco, en sus registros de capa.
- Extracción: `raw/spk/*.spk` → `spk/{stem}/meta.json` (su lista `samples` nombra las ranuras) y cada muestra una vez como `sample/{name}.wav`. Banco y muestra son assets separados, cada uno archivado por su `group` (§13): el `file` de una ranura es la ruta desde el directorio del banco al archivo de la muestra (`../../sample/{name}.wav` sin grupos).
- El empaquetado usa `raw/spk/` para un banco crudo; un banco declarado (§10.1.1) se construye desde sus archivos.

#### 10.1.1 Bancos declarados (`sound_bank`, `sound`)

Un banco que un grupo declara completo es un `sound_bank` en lugar de su registro `spk` (mismo nombre y sha1), y cada muestra de su pool es un `sound` (`tools/peassets/sound/`):

```toml
[sounds]
type = "sound_bank"
samples = ["weapons/m93r/click", "weapons/m93r/reload_load", "weapons/m93r/reload_start", "weapons/m93r/shot"]
sha1 = "92ff39f0b183a60d2c4b2e60461e251c8ac790ae"

[shot]
type = "sound"
mode = "high"
sha1 = "6307ddb049b24f1f320226769d5a19a662fd376b"
```

- `samples` nombra el sonido de cada posición del pool en orden (muestras sin referencia incluidas; `None` donde el pool tiene bytes que no son una muestra: solo `spk_217`). Un sonido declara el sha1 de su cuerpo guardado, y `mode` donde el modo normal no lo reproduce. El `sounds` del registro nombra las ranuras del banco, los ids que reproduce el programa (`{ shot = 4 }`): una muestra es una grabación y una ranura un sonido hecho de ella, así que una muestra puede estar bajo varias ranuras con distinto tono. El `.sfx` muestra cada nombre en su línea de ranura (`slot 0x04 = 3 shot`).
- Decodificado (`decode_declared`) a `<dir>/<name>.sfz` (programas como `<group>` SFZ, capas como `<region>`, con los valores exactos como opcodes `psx_*`), `<dir>/<name>.sfx` (id de banco, scripts de efecto como texto indentado con `entry`, `voice`, `loop`, `wait`, `end`, `adsr`, `envelope`, `slot`, y bytes de pool crudos) y cada sonido como `<dir>/<name>.wav` (16 bits mono, su bucle como bucle `smpl`, a la frecuencia a la que lo reproduce el programa). Un banco no guarda frecuencia de grabación (la SPU reproduce a 44 100 Hz en la nota raíz de la capa), así que el decodificador elige la octava de 44 100 Hz más cercana al tono mediano al que lo reproducen los scripts (`sound/pitch.py`: 22 050 Hz en 987 de las 1244 muestras reproducidas por scripts, 11 025 Hz en 192, 44 100 Hz en 46). `pitch_keycenter` de la región se desplaza las mismas octavas; la nota raíz guardada es `psx_root_key` y una región sin ella toma la nota raíz de `pitch_keycenter` y la frecuencia de su WAV.
- El codificador ADPCM de referencia (`EncVag`, `sound/adpcm.py`) convierte cada WAV en el cuerpo guardado en su modo. La decodificación busca una entrada válida: con Y = entrada saturada + error de cuantización, la aritmética del codificador da la recursión del decodificador, así que cada entrada está en un intervalo fijado por los códigos y la saturación de cada código 7, y solo la selección de filtro y shift de cada frame los acopla. Una búsqueda por frame (dos valores por defecto, reparación local, solución poligonal exacta sobre hasta tres frames, annealing, retroceso) lo cumple en todas las muestras del disco y el resultado se recodifica para comprobarlo. Se ejecuta en el modo más restrictivo cuyos filtros cubren los del cuerpo y luego en modo normal desde esa entrada; un sonido necesita modo solo donde falla la segunda. Los filtros por sí solos no delatan el modo: la mayoría de muestras sin filtro 2 o 4 son conversiones normales, mientras que un sonido `high` recorre cientos de frames en los que normal elegiría el filtro 2 o 3. El decodificador comprueba también la declaración: el sha1 de cada sonido y su modo.
- El empaquetado construye el banco desde esos archivos; `sound/codec.py` devuelve las partes de todos los bancos byte a byte (los 2155 bancos de los discos japonés, USA y europeo).

#### Estado

| Pieza | Estado |
|--------|--------|
| Cabecera `hSPK` + tablas de grupo/capa | Parseada (`spk_codec.parse_spk`) |
| Pool SPU-ADPCM → WAV | Funciona (~22 050 Hz mono) |
| Materialización y visor | Funciona |
| Identidad de bits al empaquetar | Solo vía `raw/spk/` |

#### Falta (secuencia / audio completo)

Todas las regiones de programa SPK usan **SndScript `hONE`**, no SMF MIDI (`MThd` no aparece en los blobs). `_midiStartSequence` espera SMF; la reproducción SPK pasa por **`_sndScriptExecCommand`** (opcodes `one*`).

| Falta | Notas |
|---|---|
| Cabecera `hONE` | Layout conocido por el cargador: magia de 4 bytes, `u16` id de banco, `u16` número de entradas y esa cantidad de `u16` con offsets de bloques de entrada relativos a la cabecera |
| Stream de script con tags | `oneC` / `oneV` / `oneE` / `oneA` / `endC` / `Loop` / `Wait` / `endL`; las estructuras de comando están tipadas junto al intérprete en `src/main/sndscript.c` (`oneC` en `src/main/sound_types.h`); falta un recorredor de stream |
| `_sndScriptExecCommand` | Decompilado en `src/main/sndscript.c`; intérprete autoritativo de tiempos y opcodes |
| Lista de eventos temporizados | Necesita pila Wait/Loop y base de tiempo (ticks de script vs frame rate) |
| Mezcla de audio | Necesita eventos temporizados, tono (root/fine/`oneV`, envolvente `oneE`), vol/pan, ADSR (`oneA`) y polifonía |
| Codificador WAV → SPK | No previsto |

### 10.2 Otros tipos

- **`.pe2bundle`**: bundle de recursos (opcode de chunk 4): un directorio de cincuenta recursos numerados y luego sus bytes. Los bundles de sala llevan las paletas de las vistas y el diálogo CAP de la sala; el de bonus de repetición lleva créditos STF e imágenes fijas MDEC; tres llevan las demos. Layout y tipos de recurso en [`BUNDLE_FORMAT.md`](BUNDLE_FORMAT.md); el extractor guarda cada recurso como asset propio; el formato de diálogo es [`CAP_FORMAT.md`](CAP_FORMAT.md). Puede llevar dirección de carga en `load_addr`.
- **`.txt`**: ASCII (tipo `0x7`). El payload limpio es texto CRLF (normalmente terminado en `\Z` o `\Z\r\n`) rellenado con ceros hasta la capacidad del chunk. El `txt/` expandido es solo el texto (sin NUL final ni relleno).

### 10.3 Streams de CD (audio MTS y película STR)

No son chunks: son descriptores de la **lista de streaming** (`STAGE0.HED` o carpeta `+0x514`) más payloads de CD. Tablas de campos, disposición en disco (`INTER0` vs `INTER1`, descriptores duales del stage 3), ruta de seek/reproducción y trampas de extracción: [`STREAM_FORMATS.md`](STREAM_FORMATS.md). `extract.py` completo los escribe tras los chunks de stage; `--raw-only` conserva `raw/audio` + `raw/movie` sin WAV/MP4; `--minimal-inflate` omite los streams.

```text
raw/audio/*.mts   audio/*.wav
raw/movie/*.str   movie/{stem}.mp4  movie/{stem}.json   # H.264 4:4:4 sin pérdida + ALAC
```

---

## 11. Base de assets (`asset_db.py` / `asset_data.py`)

- **`ASSETS`**: blobs raw únicos. Clave = id estable (nombre en el almacén por tipo). Valor: `sha1` del payload del disco, `type` y las propiedades que el código necesita; `tools/peassets/asset_schema.py` define cuáles tiene cada tipo: posición en VRAM de una imagen o CLUT (`x`, `y`, `w`, `h`, leídos del payload), `bpp`, los assets que requiere (`deps`) y sus usos (`variants`). Un modelo lista los pares `[texture page, CLUT]` que nombran sus caras (`textures`), tal como están guardados: los handlers de dibujo suman el desplazamiento del objeto, así que un modelo con texturas reubicadas al cargar nombra una ranura, no un lugar.
- **`EMBEDDED_ASSETS`**: assets dentro de un paquete o del ejecutable, localizados por dirección. Una imagen o CLUT lleva el rectángulo del registro de subida que apunta a ella (siempre el tamaño; la posición solo si el registro la fija). Un banco de animación (`type: animation`, uno por objeto `animation` de `configs/USA/overlays.toml`) lleva su número de clips (`clips`).
- **`TREE`**: árbol de archivos de STAGE*.CDF. Los stages se identifican por número; carpetas y archivos por nombre, cada uno con su `id` de disco. El `chunks` de un archivo mapea el nombre con que se emite cada chunk al asset colocado ahí, y el índice del chunk es su posición. La clave nombra la colocación, no el asset (un asset está en varios archivos): dentro de su carpeta y archivo basta el nombre corto. Por defecto es el nombre del asset sin lo que ya dicen carpeta y archivo; uno escrito a mano se conserva.

```text
ASSETS["gameplay"] = {sha1, type: pe2pkg, required: True}
ASSETS["pe2img_455"] = {sha1, type: pe2img, bpp: [4, 8], x: [...], y: ..., w: 64, h: 256}

TREE[0]["files"]["gameplay"] = {id: 0, chunks: {"sounds": "sounds/common/bank", "package": "gameplay"}}
TREE[2]["folders"]["dryfield_garage"]["files"]["file0"]["chunks"]["package"] = "dryfield_garage"
```

Regenerar hashes y colocación tras extraer (conserva campos extra y nombres, emparejados por sha1):

```bash
python3 tools/peassets/dump_asset_db.py
```

- Las claves canónicas del mapa de extracción usan ids numéricos (`stage0/file0/1.pe2pkg`).
- Las claves de archivo/carpeta de `stages.json` usan el `name` de `TREE` si existe (si no, `file0` / `101`). Las claves de chunk siguen el índice del disco salvo que el id del asset sea un nombre propio (no `type_N`). El orden de los diccionarios es el del disco.
- Los nombres del almacén por tipo son ids de asset: búsqueda por sha1 en `ASSETS`, si no `{type}_{n}`. Los duplicados comparten ruta en `stages.json`.
- `bpp` de pe2img vive en el blob único (`ASSETS[id]["bpp"]`): un entero o una lista de 4/8/16, una por columna (página de VRAM); no en la ranura del CDF.

---

## 12. Esquema de `stages.json`

Manifiesto de empaquetado en la raíz de assets. `format.validate_stages_manifest` lo valida al empaquetar: en cada nivel **solo se admiten claves conocidas** (p. ej. `chunk_size` y `end_flag` fallan).

```text
{
  "stage0": { "files": { "<file_key>": { "<chunk_key>": { …contenido… } } } },
  "stage1": { "folders": { "<folder_key>": { "<file_key>": { "<chunk_key>": { …contenido… } } } } },
  …
}
```

- Claves de primer nivel: solo `"stageN"`. El cuerpo de un stage tiene exactamente uno de `"files"` o `"folders"`, no vacío.
- `file_key`: `names.stages_file_key` (nombre o `file{id}`). `chunk_key`: `names.stages_chunk_key` (nombre + extensión o `{idx}{ext}`). `folder_key`: nombre o id decimal. El orden de objetos es el del disco.

### Objeto de contenido de chunk

| Clave | Obligatoria | Permitida en | Notas |
|-----|----------|------------|--------|
| `path` | sí | todos | Relativa a la raíz de assets: el archivo expandido, bajo su directorio de tipo o su grupo (§13) |
| `type` | sí | todos | Ver tabla siguiente |
| `sector_len` | no | todos | Omitir si es `0x800`. Rango `(0x10, 0x800]` |
| `load_addr` | sí (distinto de cero) | solo **`room_pkg`, `bundle`** | Dirección de carga en RAM; el original nunca usa `0` |

`end_flag` (último chunk → End `0xFF`, anteriores → Continue `0x01`) y `chunk_size` (`n_sectors × 0x800`) nunca están en `stages.json`.

| `type` | Extensión | Claves |
|--------|-----------|------|
| `room_pkg` | `.pe2pkg` | `path`, `type`, **`load_addr`**, `sector_len?` |
| `image` | `.pe2img` / `.png` | `path`, `type`, `sector_len?` |
| `clut` | `.pe2clut` / `.png` | `path`, `type`, `sector_len?` |
| `bundle` | `.pe2bundle` | `path`, `type`, **`load_addr`**, `sector_len?` |
| `room_background` | `.bs` / `.png` | `path`, `type`, `sector_len?` |
| `music` | `.spk` | `path`, `type`, `sector_len?` |
| `ascii` | `.txt` | `path`, `type`, `sector_len?` |
| `raw` | `raw.bin` | solo `path`, `type` (archivo sin chunks) |

```json
{
  "stage0": {
    "files": {
      "gameplay": {
        "sounds.spk": { "path": "sounds/common/bank.sfz", "type": "music" },
        "gameplay.pe2pkg": { "path": "pe2pkg/gameplay.pe2pkg", "type": "room_pkg", "load_addr": "0x80093800" }
      }
    }
  },
  "stage1": {
    "folders": {
      "101": {
        "file0": {
          "0.bs": { "path": "bs/bs_0.png", "type": "room_background", "sector_len": "0x500" }
        }
      }
    }
  }
}
```

---

## 13. Almacén por tipo y grupos

### Directorios de tipo

Cada tipo de chunk tiene directorios bajo `raw/` (disco) y en la raíz de assets (expandido). La deduplicación es por SHA-1 del payload limpio **raw**, y solo ahí. Un nombre pertenece a un lugar (ranura de chunk de un archivo, o dirección de un objeto embebido), así que varios assets pueden tener el mismo contenido (cada uno con su registro y forma decodificada); sus bytes se guardan una vez bajo el nombre canónico (`asset_schema.canonical_names`: el asset fuera de los grupos si lo hay, como máximo uno; si no, el primer nombre en orden) y `asset_schema.raw_rel` da ese archivo para cualquiera. `dump_asset_db.py` conserva todos los nombres de un contenido.

| Tipo | `raw/{type}/` | expandido `{type}/` |
|---|---|---|
| pe2pkg | stream LZSS recortado (`trim_lzss`) | paquete decodificado LZSS |
| pe2img / pe2clut / bs | blob limpio del disco | PNG; una recodificación lee posición y tamaño del blob |
| audio | payload de sectores MTS (`.mts`) | WAV estéreo + JSON (§10.3) |
| movie | blob STR de sectores de 2048 bytes (`.str`) | fotogramas PNG + WebP + meta |
| otros | payload limpio del disco | hardlink/copia del raw |

El empaquetado ve estos archivos por las entradas de `stages.json` (cada una con la ruta decodificada de su nombre) y lee los bytes raw por el nombre guardado. Un texto que escribe un asset con forma no tiene archivo decodificado: se codifica desde la instancia.

### Grupos

Un asset de `asset_data.py` (`ASSETS` o `EMBEDDED_ASSETS`) puede tener un `group`, ruta de nombres en minúscula como `'weapons/m4a1'`. Su forma expandida se escribe entonces bajo ese subárbol de la extracción en lugar de su directorio de tipo; sin grupo se usa el directorio de tipo.

Un asset agrupado de `ASSETS` no está en `asset_data.py`: cada grupo es un archivo TOML `tools/peassets/groups/<group>.toml`, una tabla por asset con clave su **nombre local**. El nombre del asset es la ruta del grupo sin su primera parte, más el nombre local: `[view3_background]` en `groups/rooms/akropolis/square.toml` es `rooms/akropolis/square/view3_background`. Una tabla lista el tipo del asset, sus demás campos por nombre y su `sha1` al final. TOML no tiene null ni claves no string: una ranura vacía de `resources` es `""` y las celdas de `glyphs` se escriben como claves. `asset_data.py` lee los archivos de grupo al importarse y los fusiona en `ASSETS` (cada registro recibe su nombre y `group`); un nombre en ambos lugares falla. `apply_groups.py` y `dump_asset_db.py` escriben los archivos de grupo; el generador se detiene ante un asset agrupado cuyo nombre no empieza por el prefijo de su grupo. El nombre corto de una colocación en `TREE` sale de los mismos nombres (`view3_background` en la carpeta `akropolis_square`).

Un paquete archivado en el grupo de una sala es `<room>_package`, nombre local `package`. Su `package_name` es el nombre del overlay (`akropolis_square`), que conservan su copia decodificada en `pe2pkg/`, el manifiesto de overlays, las configs, los mapas de símbolos y el `source` de un asset embebido; `asset_schema.package_name` y `package_asset` traducen, y el esquema rechaza dos paquetes con el mismo nombre de overlay. Un paquete sin `package_name` se llama como su overlay.

Un paquete es un contenedor: su `embedded` dice qué hay dentro (modelos, bancos de animación, rejillas de colisión, …). Tiene dos formas mientras la tabla migra a los archivos de grupo:

- **En un archivo de grupo, colocaciones.** El paquete dice dónde está cada asset: `embedded = [{ name = "collision", offset = 0x06784, size = 0x1458 }]` (nombre local; offset en el paquete decodificado). El asset es una tabla ordinaria del grupo (`[collision]`, su tipo y `sha1`). La colocación pertenece al contenedor (la misma malla está en distintos offsets en distintos paquetes) y lo que el asset es pertenece al asset. Una colocación de un tipo al que el código llega por su dirección en memoria (modelo, imagen, CLUT) declara también `address`; el esquema lo exige y que todas las direcciones de un paquete menos sus offsets coincidan. `asset_groups.py` convierte cada colocación en un registro `EMBEDDED_ASSETS` con su fuente, `offset`, tamaño y `address`; la extensión sale de su tipo (`asset_schema.EXT_BY_TYPE`). Las herramientas leen dónde empieza un asset embebido con `asset_schema.embedded_offset` (el `vram` de un registro antiguo menos la dirección de carga) y la dirección con `embedded_address` (`address`, o el `vram` de un registro antiguo).
- **En otro lugar, nombres.** Los registros embebidos llevan `source` y `vram`, y el `embedded` del paquete lista sus nombres por dirección; `dump_asset_db.py` deriva la lista y el esquema comprueba que coincidan.

Un asset que llevan varios paquetes (las animaciones del personaje del jugador, que contiene cada paquete de arma; o un modelo que un arma comparte con su variante) lo coloca cada uno, desde otro grupo por ruta: `{ asset = "characters/aya/idle", offset = …, size = …, address = … }`. Su registro `EMBEDDED_ASSETS` es su primera colocación en el orden de los grupos (por ruta); las demás contienen el mismo asset, lo que `animation check` compara en cada paquete y confirma el checksum del build. El build lee las colocaciones de cada paquete: las palabras de un banco son las direcciones de sus clips en su propio paquete, y el símbolo de un asset declarado está en el mapa de símbolos generado de todo paquete que lo coloca. Paquetes de una misma fuente construidos con distintos parámetros pueden compartir grupo (un arma y su variante): los registros de la variante son `<variant>_package`, `<variant>_file` y `<variant>_sounds`, y sus clips se generan en `<group>/<variant>_clips.inc`.

Un archivo nombra sus chunks por nombre local, o los de otro grupo por ruta (`asset = "weapons/m4a1/palette"` en lugar de `chunk`). En la extracción un chunk se emite bajo el nombre que le da `TREE` en su archivo (`asset_db.chunk_stem`), único ahí: el archivo 1 contiene el `image` de la fuente de UI y de la hoja de UI como `font_image` y `sheet_image`. Un chunk presente en varios archivos lo declara cada uno donde sube para la textura propia de ese archivo, y las declaraciones coinciden; un archivo que solo lleva chunks de otro grupo los lista como entradas simples. Cada textura de la que un archivo sube páginas tiene sus paletas subidas con ella, por el propio archivo o por la declaración de un chunk que nombra.

Una región puede estar `within` otra, como parte de ella: su `at` es relativo a la esquina de la otra, debe caber dentro, y solo las regiones del mismo padre no deben solaparse, salvo que una `shares` la otra (la misma VRAM usada en otros momentos: `engine/vram/screen_palettes`, las seis filas que sube un archivo de pantalla completa, comparte la fila que usan las paletas de vista previa de ítems). Un chunk de imagen guarda las filas de la región más externa de su página, desde la página hacia abajo; la textura es la parte que ocupa, el resto cero, como los texels a la derecha de su ancho (`declaration.stored_rows`). Las vistas previas de ítems suben 128 filas (`engine/vram/preview_sheet`), de las que el menú dibuja las 96 superiores (`preview_picture`, `itemMenuDrawPreview`): sus páginas se colocan en `preview_picture`, así que sus texturas son 128×96. Una página cuyo chunk sube menos que su región más externa nombra la región que sí sube, `upload`: las imágenes del menú de energías guardan solo las 96 filas de `preview_picture` y son de 80×64 dentro de ellas (`energy_picture`; el modo pequeño de los paneles muestrea las 60 filas superiores). Una entrada de paleta también puede nombrar su `upload`: el chunk guarda entonces el rectángulo completo de esa región, con cero donde no hay paleta (la paleta del chrome del título borra seis filas y rellena una).

Una página contiene una textura o un `atlas`: el layout de una página con varias texturas. Su registro lista `sprites`, cada uno una textura en un texel `at` de su propia profundidad, dentro de una página y sin solapar otro.

```toml
# groups/ui/sheet.toml
[atlas]
type = "atlas"
sprites = [{ texture = "cursor", at = [0xE8, 0x30] }, { texture = "portrait", at = [0, 0x80] }, ...]

# groups/ui.toml: el archivo lo sube y coloca las paletas de los sprites
pages = [{ atlas = "ui/sheet/atlas", region = "engine/vram/ui_sheet" }]
```

Las `cells` de una textura nombran las partes que el código muestrea una a una (frames del cursor, iconos, esquinas del marco, …): un `grid` de [w, h] leído por filas, con `names` o numerado, o rectángulos `[x, y, w, h]` con nombre en texels de la textura. Son solo layout; los bytes y los PNG no cambian.

Una fuente es un registro `font`: una cara de una textura y la tabla de glifos en un ejecutable que la dispone. Nombra la `texture`, la `table` embebida, su `layout` de registro (`font_glyph`, el `_FontGlyph` de 12 bytes, o `glyph_cell`, el `TextGlyphCell` de 4 bytes), el código de su primer registro (`first`), las filas que desplaza la cara en la página (`v`, los `TEXT_GLYPH_V_BIAS_*` del código), los píxeles que acorta el kerning por par (`kerning`, 1 en la cara pequeña), su `encoding` de texto y la `family` y `style` con que se nombra. La fuente de UI son las caras `ui/font/small`, `medium` y `large`; la de los subtítulos de la pantalla de carga es `ui/caption_font/face`. Las celdas de la textura salen de sus fuentes: cada registro es la celda `<face>_<code>`.

Una fuente se decodifica a UFO 3 (`ui/font/medium.ufo`), que recodifica a los bytes exactos de la tabla y de la que se genera el include del build (`tools/buildsteps/gen_font_inc.py`). Cada registro es un glifo con el nombre de su carácter en la codificación de la fuente (`text_encoding.py`: Windows-1252 con los botones del mando en 0x7B-0x7E para la fuente de UI; un índice por glifo para la fuente de subtítulos), con su código y celda en el lib del glifo. Lo que UFO expresa de forma nativa es la fuente del resto: el ancho de avance es el avance del cursor (`xOffset + widthMinusOne + advanceExtraX`), el offset de la imagen `(xOffset, -yOffset)` coloca el glifo donde lo dibuja el código y los grupos de kerning son las clases (`public.kern1.*` por clase derecha, `public.kern2.*` por izquierda), con `kerning.plist` los pares que acortan. Las imágenes son las celdas de los glifos recortadas de la primera variante de la textura, solo para mostrar la cara en un editor de fuentes; nunca se leen de vuelta (los píxeles son los PNG de la textura). `python3 tools/peassets/font decode|check` escribe los UFO y compara sus bytes con las tablas.

La cara pequeña dibuja las minúsculas como versalitas: sus registros `a`-`z` apuntan a las mayúsculas. Diecisiete registros apuntan a fragmentos de otros glifos o a espacio vacío (pequeña `" # ' + - : ; < > @ _`, mediana `$ * ; < > @`), restos de caracteres que ningún texto usa; sus glifos los conservan. Todas las regiones tienen la misma cara pequeña y tabla de subtítulos, y Europa las mismas mediana y grande; las de Japón son 91 registros (0x20-0x7A), y las occidentales añaden después 133 registros de acentos y símbolos, glifos reales para `#` y `%` (sobrantes en Japón) y alias de paréntesis para `[` y `]`. La comprobación de texturas verifica que cada celda cae dentro de su textura. La extracción escribe las celdas de una textura fuera de cualquier atlas en `<texture>.cells.toml` donde se declaran a mano; una textura de fuente no tiene, sus celdas están en los glifos del UFO.

La fuente de diálogo no tiene página: cada diálogo empaqueta los glifos que usa en un atlas propio (`font_atlas`, `CAP_FORMAT.md` §9), así que sus dos registros `font` declaran `layout = "images"` y sus UFO (`dialogue/font.ufo`, `dialogue/speakers.ufo`) son también los píxeles, que lee de vuelta el codificador CAP.

La página sigue siendo la fuente de píxeles porque es una hoja dibujada sobre la que se midieron las celdas, no glifos empaquetados por una herramienta: alrededor de ellas es el índice 5 (padding transparente), salvo filas cero entre las caras (33-37, 126-127), y 63 texels de trazos llegan hasta dos píxeles más allá de una celda, sin que el programa los dibuje. Un glifo cuya celda corta trazos lo indica en la nota de su UFO (`font/declared.py`, `clipped`): grande `3 8 y Œ œ`, mediana `3 8 C G &`, pequeña `?`.

La extracción escribe el layout de cada atlas junto a los PNG de sus sprites (`ui/sheet/atlas.toml`: textura, posición, profundidad, tamaño, variantes y celdas de cada sprite); la tabla de assets es lo que leen las herramientas.

La hoja de UI residente es un atlas de 51 sprites en subgrupos (`ui/sheet/panel`, `buttons`, `menu`, `icons`, `hud`, `radar`, `unused`), cada uno con las paletas que selecciona su código de dibujo. La página de un atlas guarda cero fuera de sus sprites, así que la decodificación falla ante texels que ningún sprite contiene: el arte que nada dibuja es un sprite que declara `no_palette` (escrito con rampa de grises), y los colores con que no se dibuja ninguna textura declarada son una entrada de paleta con `name` y sus `entries` en lugar de una textura, escrita como `<chunk>.<name>.png`: las paletas de texto y placa del diálogo (`dialogue/palette` y la copia translúcida que restauran los archivos de fin de partida y final), las paletas con que gameplay dibuja en (256, 240) y la que solo selecciona código muerto (`ui/sheet/palette.row_inactive`). Una textura cuyas paletas sube un ejecutable nombra esa paleta embebida como `palettes_from`, una variante por paleta en orden: `fill`, `translucent_outline` y `opaque_outline` de la fuente de UI son `ui/font/glyph_palettes` de main, y la comprobación compara la paleta PNG de cada variante con esos bytes.

```text
weapons/m4a1/texture.png                textura declarada (sus chunks de imagen y paleta)
weapons/m4a1/model.usda                 modelo declarado, enlazado a ella (binding.usda)
weapons/m4a1/fire.usda                  clip del grupo
weapons/m4a1/sounds.sfz                 banco de sonido declarado: instrumentos,
weapons/m4a1/sounds.sfx                 scripts,
weapons/m4a1/shot.wav                   y un sonido del grupo
weapons/m4a1/p1_sounds.sfz              banco de una variante del grupo (m4a1_p1)
characters/aya/rifle/walk.usda          clip de la capa de un estilo de porte
pe2img/acropolis_bridge_dialogue_0_atlas.png   imagen sin grupo
pe2pkg/m4a1.pe2pkg                      el paquete: nunca se mueve
raw/pe2img/weapons/m4a1/image.pe2img    bytes guardados: bajo raw/, con la misma ruta
```

Un solo punto decide el directorio: `asset_dir` en `tools/peassets/asset_schema.py`, con `decoded_rel` / `decoded_files` para sus archivos; el extractor, `regroup.py`, el mapa de assets y el visor lo consultan, y nada más escribe `<type>/<name>`. Lo que un grupo **no** mueve:

- Todo bajo `raw/`: el empaquetado, `dump_asset_db.py`, toda herramienta que lee bytes y el build para un asset embebido marcado `include` (§7.7) usan `raw/<type>/<name><ext>`.
- Un paquete expandido, `pe2pkg/<name>.pe2pkg`: las configs de overlay y los inicializadores generados de modelo, colisión y animación se construyen desde esa ruta.
- Un tipo localizado pero no decodificado (modelos, bancos de animación): `raw/` es su única forma.
- Lo que no es asset de la tabla: `main.exe`, los streams de `audio/` y `movie/`, los sidecars de `stage*/`, `stages.json`, los manifiestos de ISO.

Un grupo no puede empezar con un nombre que la extracción usa en su raíz (directorio de tipo, `raw`, `incbin`, `audio`, `movie`, `stage<N>`), y dos assets no pueden resolver al mismo archivo; `asset_schema.py --check` informa de ambos y `asset_schema.py --where KEY` imprime dónde está archivado un asset.

`apply_groups.py` escribe los grupos en la tabla. Una extracción sigue la tabla tal como está escrita; una existente se ajusta sin volver a extraer:

```bash
python3 tools/peassets/regroup.py --dry-run     # qué se movería
python3 tools/peassets/regroup.py               # moverlo
```

`regroup.py` mueve los archivos expandidos de cada asset entre su directorio de tipo y su directorio de grupo, en cualquier dirección o de un grupo a otro, y reescribe los dos registros de esos lugares: el `file` de cada ranura en el `meta.json` de un banco y el `path` de cada chunk en `stages.json`. Es idempotente, elimina el directorio de grupo que vacía y no sobrescribe: un archivo cuyo destino tiene bytes distintos se deja donde está, con sus registros sin cambio, y la ejecución sale con código 1.

### Overlays (almacén pe2pkg)

Los paquetes de sala del build están en `pe2pkg/` y listados en `stages.json` (`type: room_pkg`, `path`, `load_addr`).

- Título y gameplay comparten `0x80093800` (mutuamente excluyentes).
- Los overlays de **sala** de los stages 1-5 cargan en `0x8017D5C0`. Otras direcciones altas (`0x80115770`, `0x8011D1C0`, `0x80131E20`, …) son ranuras de personaje del jugador / arma / actor, no salas ([`OVERLAYS.md`](OVERLAYS.md)).
- Los destinos de splat apuntan al archivo del almacén (p. ej. `target_path: assets/USA/pe2pkg/title.pe2pkg`).

---

## 14. Herramientas

```text
Extraer:
  STAGE*.CDF  →  raw/{type}/ (payloads únicos del disco)
              →  pe2pkg|pe2img|…/ (expande solo raw únicos; un asset con grupo va a <group>/, §13)
              →  raw/audio + audio/  (MTS de STAGE*.CDF)
              →  raw/movie + movie/  (STR de INTER*.STR / CDF)
              →  stage*/ (sidecars) + stages.json
  extract.py --raw-only          →  raw/{type}/ + raw/audio + raw/movie
  extract.py --minimal-inflate   →  raw/ + solo pe2pkg/{title,gameplay} (sin streams)
  extract.py --skip-streams      →  solo chunks de stage (sin MTS/STR)

Empaquetar:
  matching        raw/{type}/ LZSS + no LZSS expandido  →  STAGE*
  raw             solo raw/{type}/                       →  STAGE*
  hybrid/decoded  archivos expandidos, por su ruta de stages.json (recodifica)  →  STAGE*
```

Comandos (desde `src/decomp/`; las rutas del disco, en `extract.py --help`):

```bash
python3 tools/peassets/extract.py ... -o assets/USA
python3 tools/peassets/extract.py ... -o assets/USA --raw-only
python3 tools/peassets/extract.py ... -o assets/USA --minimal-inflate

# visor: por tipo, árbol CDF de stages o árbol de overlays con los assets embebidos
# (audio/película reproducibles, modelos en la pestaña Model)
python3 tools/peassets/viewer.py assets/USA

# solo streams de CD (ya incluidos en una ejecución completa de extract.py)
python3 tools/peassets/extract_streams.py --rom rom/USA --out assets/USA
python3 tools/peassets/extract_movies.py  --rom rom/USA --out assets/USA -j 16

# empaquetar (por defecto: matching; --source hybrid para assets editados)
python3 tools/peassets/pack.py --stages assets/USA/stages.json --assets assets/USA --output <salida>
python3 tools/peassets/pack.py --stages assets/USA/stages.json --assets assets/USA --source hybrid --output <salida>
```

Dependencias: `requirements.txt` (incluye **Pillow** para PNG).

---

## 15. Puntos abiertos

- **bpp exacto**: no está en el chunk de imagen; los exportadores lo **estiman** salvo que `ASSETS[id]["bpp"]` lo indique (el combo BPP del visor previsualiza otras profundidades).
- **Fila de CLUT** de una textura de 8 bpp con `h > 1`: no se conoce offline (el programa elige con `getClut(x,y)`). El exportador puntúa filas y elige la más variada; falla en texturas que usan a propósito una fila monocroma. El chrome del título es `GetClut(0, 255)`; el texto de UI es `0x7FFD` (paletas de contorno del EXE), no el clut TIM de la fuente (§7.5, §7.6).
- **Diálogo (Cap2)**: contenedor, reubicación, registros de evento y los cinco opcodes del intérprete en [`CAP_FORMAT.md`](CAP_FORMAT.md); abiertos allí: la codificación de texto `u16*` y el contrato de mensaje `0x13F0` del opcode 3.
- El camino de imagen en runtime tiene ajustes de Y dependientes del modo (`gFsChunkLoadPolicy`, `gFsImageXPageOffset`/`gFsImageHeaderYShiftRows`) que no afectan a la exportación PNG offline.
