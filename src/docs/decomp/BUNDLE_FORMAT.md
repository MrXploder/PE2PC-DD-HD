> Rutas relativas a `src/decomp/`.

# Bundle de recursos (`pe2bundle`)

| | |
|---|---|
| Disco | Chunk CDF, opcode 4 (`FILE_SYSTEM_CHUNK_BUNDLE`) |
| Tipo de asset | `pe2bundle`, `raw/pe2bundle/<name>.pe2bundle`; sin forma decodificada |
| Cargador | `src/main/fs.c` (`_FsCdfResourceEntry`, `gFsResourceSlots`) |
| Herramienta | `tools/peassets/bundle.py` |
| Contenido | hasta 50 recursos numerados; cada uno se extrae como asset propio |

## 1. Archivo

| Offset | Tamaño | |
|---|---|---|
| `0x000` | `0x320` | directorio: 50 entradas, una por slot 0..49 |
| `0x320` | `0x4D0` | ceros |
| `0x7F0` | | recursos, en orden de slot |

Los offsets se miden desde el final de la cabecera de 16 bytes del chunk CDF, que el extractor quita. La dirección de carga de esa cabecera es donde se transmite todo lo posterior al primer sector.

## 2. Entrada de directorio (`_FsCdfResourceEntry`, 16 bytes)

| Offset | Tipo | Campo | |
|---|---|---|---|
| `0x0` | `u8` | `kind` | 0 vacío, 2 imagen, 3 datos |
| `0x1` | `u8` | `pad` | 0 |
| `0x2` | `u16` | `sectorsBeforeRedirect` | 0 en el disco |
| `0x4` | `u32` | `byteSize` | longitud del recurso; el cargador no la lee |
| `0x8` | `u32` | `destination` | dirección RAM del recurso |
| `0xC` | `u32` | `redirectDestination` | 0 en el disco (el flujo sigue contiguo) |

## 3. Reglas de disposición

Se cumplen en los 172 bundles del disco; con ellas todo campo del directorio es derivable.

- El `destination` del primer slot usado es la dirección de carga del chunk.
- Cada recurso empieza donde termina el anterior redondeado a 16 bytes, en RAM y en el archivo.
- Los bytes de relleno hasta el límite de 16: `0xFF`.
- Tras el último recurso: ceros hasta el límite de sector, menos la cabecera de 16 bytes del chunk.
- Excepciones: `shelter_b1_pod_service_gantry_bundle` y `shelter_b6_nursery_bundle` llevan un sector de ceros más.

## 4. Recursos

| Kind | Se identifica por | Tipo de asset | Nombre al encontrarlo | Lo lee |
|---|---|---|---|---|
| 2 | — | `pe2clut` | `<room>_view<slot+1>` (paleta de vista), si no `<room>_slot<slot>` | cambio de vista: slot *vista mapeada − 1* (`view_image.c`, `cd_loading.c`); `actor_560800`: slots 35, 36 |
| 3 | `"CAP2"` | `cap` ([`CAP_FORMAT.md`](CAP_FORMAT.md)) | `<room>_dialogue_<i>`, *i* = ordinal entre los slots kind 3 | `capSelectLoadedFile` (*i*-ésimo slot kind 3) |
| 3 | `"STF1"` | `stf` | `<bundle>_credits` | `_endingSelectCreditsResource` (*i*-ésimo slot kind 3) |
| 3 | `u16` `0x3800` en `+2` | `bs` | `<bundle>_picture_<slot>` | `ending.c`, por slot |
| 3 | único recurso, cargado en `0x80161E20` | `demo` | nombre del bundle sin `_bundle` | `titleRestoreAttractDemoState` |

Los recursos se deduplican por bytes: uno que ya es un asset conserva el nombre de ese asset. El cargador publica `kind` y `destination` de cada entrada en `gFsResourceSlots[50]`; `fsStartFolderDirectoryRead` los limpia.

### 4.1 Recurso de imagen (`FsImageChunk`)

| Offset | Tipo | |
|---|---|---|
| `0x0` | `u16 x, y, h, w` | rectángulo VRAM; alto antes que ancho |
| `0x8` | 8 bytes | sin leer; 0 |
| `0x10` | LZSS | `h` filas de `w` colores |

Idéntico byte a byte a un chunk `.pe2clut`. Las filas 245..255 se desplazan `gFsImageHeaderYShiftRows` al subirlas.

| Forma | Cantidad | |
|---|---|---|
| 256 × 6 en (0, 255) | 932 | seis paletas de 256 colores de una vista |
| 256 × 2 en (0, 245) | 2 | slots 35, 36 de `shelter_b1_pod_service_gantry_bundle`; los sube `actor_560800` con desplazamiento de fila 5 y 8 |

### 4.2 Recursos de datos

| Tipo de asset | Formato |
|---|---|
| `cap` | [`CAP_FORMAT.md`](CAP_FORMAT.md) |
| `stf` | `EndingStfFile` (`src/aya/ending/ending_private.h`): magic, `field_4`, offsets de parámetros, glifos, tabla de líneas y sprites; se reubica en sitio |
| `bs` | Bitstream MDEC BS v2; tamaño y posición VRAM vienen del registro de imagen del overlay |
| `demo` | Estado de `0xD4C` bytes (partida viva, estado del jugador, cinco bancos de escenario, banco de nibbles de flags), luego la entrada de pad como pares `u16` (botones, duración) |

## 5. Registro del asset

| Campo | |
|---|---|
| `resources` | asset por slot, `None` si está vacío; termina en el último slot usado |
| `extra_sectors` | sectores de ceros después del fin de la §3; solo donde es distinto de cero |

Para reconstruir hacen falta el registro, los bytes almacenados de los recursos y la dirección de carga (`stages.json`). `bundle.py --check` reconstruye todos los bundles y compara.

## 6. Disco

| Bundles | Dónde | Recursos |
|---|---|---|
| 168, `<room>_bundle` | carpetas de sala | 934 paletas (872 distintas), 213 diálogos (166 distintos) |
| `ending_bundle` | archivo de disco 21000 | créditos (slot 0), 18 imágenes (slots 1..19; 15 vacíos) |
| `attract_demo_1_bundle`..`3` | archivos de la etapa cero 801000, 801100, 801200 | una demo cada uno |
