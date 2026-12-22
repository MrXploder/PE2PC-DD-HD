> Rutas relativas a `src/decomp/`.

# Diálogo CAP (`cap`)

| | |
|---|---|
| Magic | `"CAP2"` (los cargadores comparan 3 bytes) |
| Tipo de asset | `cap`, `raw/cap/<room>_dialogue_<i>.cap`; decodificado `cap/<name>.json` |
| Contenedor | recurso de datos de un bundle de sala ([`BUNDLE_FORMAT.md`](BUNDLE_FORMAT.md)) |
| Asset asociado | su atlas de glifos, `font_atlas` (sección 9) |
| Código | `src/gameplay/cap_reloc.c`, `cap_commands.c`, `captions.c`; `include/gameplay/cap.h` |
| Herramientas | `tools/peassets/cap_decode.py`, `cap_dialogue.py`, `cap_text.py`, `cap_font.py` |

Una sala ejecuta el comando *n* (`capRunCommand`); el comando elige una clave y
se reproducen los registros con esa clave: líneas en el cuadro de texto y pasos
de escena alrededor de ellas.

## 1. Archivo

| Orden | Parte | Tamaño |
|---|---|---|
| 1 | cabecera | `0x14` |
| 2 | celdas de glifo | 4 × (mayor celda usada + 1) |
| 3 | flujos de texto | uno por registro, en el orden de los registros; opcionalmente uno más, vacío |
| 4 | tabla de secuencias | 4 + 12 × slots |
| 5 | índice de comandos | 4 + 4 × entradas |

Sin padding entre partes. Los offsets son relativos al archivo hasta la reubicación (sección 8).

## 2. Cabecera (`CapFile`)

| Offset | Tipo | Campo | |
|---|---|---|---|
| `0x00` | `char[4]` | `magic` | `"CAP2"` |
| `0x04` | `s32` | `field_4` | 8; no se lee |
| `0x08` | `u32` | `glyphs` | offset de la sección 3; siempre `0x14` |
| `0x0C` | `u32` | `sequences` | offset de la sección 5 |
| `0x10` | `u32` | `commands` | offset de la sección 8 |

## 3. Celdas de glifo (`TextGlyphCell`, 4 bytes)

| Offset | Tipo | |
|---|---|---|
| `0x0` | `u8 u, v` | posición en el atlas |
| `0x2` | `u8 w, h` | tamaño; el texto avanza `w − 1`, las líneas `h + 2` |

| Celdas | |
|---|---|
| 0..24 | placas de hablante, indexadas por número de hablante (una placa puede valer para varios; solo se rellenan los hablantes mostrados, el resto es 0) |
| 25.. | glifos, numerados por primer uso en los flujos de texto |

Una celda es una imagen, no un carácter: el mismo índice es otro carácter en cada diálogo.

## 4. Flujos de texto

Códigos `u16`, terminados en `0xFFFF`.

| Código | Significado |
|---|---|
| `FFFF` | fin |
| `FFFE` | salto de línea; cierra una opción abierta |
| `FFFD` | espaciador, 3 píxeles |
| `8000 \| v` (máscara `9F00`) | cambio de vista al dibujar: `v` es un archivo de vista, o una vista lógica con `0x2000`; `0x4000` oculta jugador y acompañante al reproducir en el sitio |
| `81xx` / `82xx` / `83xx` | opción: su respuesta fija la clave en `xx`; sonido de confirmación `SOUND_SYSTEM_CONFIRM` / ninguno / `SOUND_SYSTEM_CURSOR` |
| `84xx` | icono en línea `xx` de `gCapInlineIconCells` (4 celdas, tpage `0x1E`, CLUT `0x3C00`) |
| menor que `8000` | glifo: bits 0..9 celda, 10..11 paleta (CLUT `0x3D50` + paleta), 12..14 retardo de aparición |

## 5. Tabla de secuencias (`CapSequenceTable`)

| Offset | Tipo | Campo | |
|---|---|---|---|
| `0x0` | `s16` | `count` | registros, terminadores incluidos |
| `0x2` | `s16` | `slotSize` | 12; no se lee |
| `0x4` | slots | | por comando: su comando (sección 6), sus registros (sección 7), un terminador |

Un terminador es un registro con `textRef` = `-1` y todo lo demás a 0.
Un diálogo vacío tiene `count` 0 y ningún slot.

## 6. Comando (`CapCommand`, 12 bytes)

| Offset | Campo | Decodificado | Lo lee |
|---|---|---|---|
| `0x0` | `opcode` | `opcode` | todos |
| `0x1` | `flags`: `0x01` wrap, `0x02` persist, `0x04` branch | `wraps`, `persists`, `branches` | counter (los tres), tally (branch) |
| `0x2` | `counterLimit` | `limit` | counter |
| `0x3` | `flagIndexLo` | `game_flag` (bajo) | counter con persist, flag |
| `0x4` | `counter` | `counter` | counter sin persist; 0 en el disco |
| `0x5` | `bitFlagIndex` | `tally_first` | tally |
| `0x6` | `bitFlagCount` | `tally_count` | tally |
| `0x7` | `flagIndexHi` | `game_flag` (alto) | como `0x3` |
| `0x8` | `nextIndex` | `next` | counter, tally, con branch |
| `0x9` | 3 bytes | `tail_0`..`tail_2` | ninguno; 0 en el disco |

| Opcode | Clave inicial | Después |
|---|---|---|
| 0 plain | 0 | reproducir |
| 1 counter | el contador: el nibble del flag con persist, si no `counter` | con branch y valor > limit: ejecutar `next` en su lugar. Si no, reproducir y luego valor + 1 mientras esté bajo el límite o con branch; en el límite, 0 con wrap, si no sin cambio |
| 2 flag | el nibble del flag | reproducir |
| 3 room | — | enviar `ROOM_MESSAGE_COMMAND` (`0x13F0`) a la sala con el número del comando; no se reproduce nada |
| 4 tally | cuántos de los `tally_count` objetos de escenario desde `tally_first` tienen estado 0, 1 o 3 | con branch y 0: ejecutar `next` en su lugar. Si no, reproducir |

Un trigger con acción `WORLD_COLLISION_TRIGGER_ACTION_CAP` ejecuta el comando
`parameter0`, o el comando de sala `parameter0` cuando `parameter1` es
`WORLD_COLLISION_TRIGGER_CAP_ROOM_MESSAGE` (`0xFF`).

## 7. Registros (`CapSequenceRecord`, 12 bytes)

La reproducción recorre en orden los registros de un comando y salta los que
tienen `key` (byte 5) distinta de la clave actual. Una opción, o una acción
rechazada con clave de reserva, cambia la clave. El flag `0x80` hace del
registro un paso de escena; si no, es una línea.

### 7.1 Línea

| Offset | Campo | Decodificado | |
|---|---|---|---|
| `0x0` | `title` / `fallbackKey` | `speaker` / `fallback_key` | número de hablante + 1 (0 ninguno); con acción, la clave que elige un rechazo |
| `0x1` | `flags` | `left_aligned` (`0x02`), `caret` (`0x04`) | |
| `0x2` | `displayFrames` | `show_frames` | fotogramas mostrando el texto completo |
| `0x3` | `pauseFrames` | `pause_frames` | fotogramas vacíos después; 255 espera a ser reanudado; ambos 0: confirma el jugador |
| `0x4` | `soundAndTextFlags` | `instant` (bit 0), `room_sound` (bits 1..7) | aparición instantánea; `ROOM_MESSAGE_SOUND` con el sonido, una vez |
| `0x5` | `key` | `key` | |
| `0x6` | `actionId` | `action` | ver abajo |
| `0x7` | `minDisplayFrames` | `minimum_frames` | retiene una confirmación; distinto de 0 desactiva instant |
| `0x8` | `textRef` | `text` | |

| `actionId` | Acción |
|---|---|
| 0 | ninguna |
| 1..100 | objeto colocado *n* del escenario (su estado de dos bits, su entrada `AreaObjectPlace`). Estado 2: pasa como aceptado. Si no, `itemPickupPublishPlacedObject` pregunta por el objeto o la llave (aceptado: recogido, salvo reposición), el punto de guardado (teléfono y menú de guardado) o la pantalla de transferencia; rechazado o no disponible: key ← `fallbackKey` si no es 0 |
| 101..255 | el hijo de escena *n* − 100 (`SCENE_MESSAGE_FIND_OTHER_CHILD`, hijos fuera del tipo 9) recibe `CAP_ACTION_MESSAGE_REQUEST` |

No se leen en una línea: flags `0x01`, `0x08`, `0x10`, `0x20`, `0x40`.

### 7.2 Paso de escena

| Offset | Campo | Decodificado | |
|---|---|---|---|
| `0x0` | `view` | `view` | archivo de vista al que cambiar (lógica con el opcode EVS 41 `SET_CAP_DIRECT_VIEW_IDS`); 0 mantiene la vista; se aplica al empezar la línea siguiente |
| `0x1` | `flags` | `send_message` (`0x08`), `scene_sync` (`0x20`), `wait_for_cue` (`0x40`) | |
| `0x2` | `messageValue` | `message` | con `0x08` |
| `0x3` | `messageDelayFrames` | `message_delay` | con `0x08` |
| `0x4` | `messageRecipient` | `message_to` | con `0x08`: 0 jugador, 1 acompañante, 2..17 actor colocado 0..15 |
| `0x5` | `key` | `key` | |
| `0x6`..`0xB` | | | no se leen |

| Flag | Efecto |
|---|---|
| `0x08` | tras `message_delay` fotogramas: el jugador o el acompañante reciben `GAME_ACTOR_MESSAGE_SET_TEXTURE_SEQUENCE` con `message` (boca y expresión); un actor colocado recibe un modo de ojos (`capDelayedTextureMessageTask`) |
| `0x20` | tras el cambio de vista, se sincroniza con la tarea de control de subtítulos (`CAP_CONTROL_MESSAGE_BEGIN_SCENE_SYNC`) |
| `0x40` | espera a que un script de eventos aguarde una señal (`CAP_CONTROL_EVENT_SCRIPT_WAITING_FOR_CUE`) y la consume |

Un paso de escena avanza en el mismo tick: su texto nunca se dibuja, y el byte 4
y `minDisplayFrames` cargados para él se reemplazan por los del registro siguiente.

## 8. Índice de comandos y reubicación

| Offset | Tipo | |
|---|---|---|
| `0x0` | `s32 count` | mayor número de comando + 1 (1 si está vacío) |
| `0x4` | `u32 entries[count]` | offset del slot del comando *n*, 0 si no hay; la entrada 0 es siempre 0 |

`capRelocateFile` suma la base del archivo a los tres offsets de la cabecera, al
`textRef` de cada registro salvo `-1` (un terminador también salta el slot
siguiente, el del comando siguiente) y a cada entrada del índice distinta de
cero; publica `gCapGlyphCells` y `gCapCommandEntries`. No se reubica nada si
`glyphs` no es positivo, así que una segunda llamada solo vuelve a publicar.

## 9. Atlas de glifos (`font_atlas`)

| | |
|---|---|
| Almacenado | un trozo de imagen de 4 bits, extraído como un `pe2img` |
| Asset | `<dialogue>_atlas`, `generated_by: <dialogue>` |
| Dónde | el archivo de disco de la sala (diálogo de sala) o el de una vista (escena) |
| Texture page | (384, 0); la tarea de escena de la sala fija `capTPageX`/`Y`, o (960, 0) si `capTPageX` es 0. Algunos atlas se suben a otro sitio: (384, 256) para el texto de un actor (`dryfield_night_garage_dialogue_1`), (832, 0) para los dos del helipuerto, y los dos del tiro al blanco lado a lado en una imagen en (704, 0) y (768, 0), con la sala eligiendo la página por rango de comandos (`generated_by` los lista en orden de página) |
| Sin atlas | un diálogo que no dibuja glifos ni placas no tiene; uno que no genera ninguno dibuja con el de su carpeta (el de otro diálogo), comprobado sobre los píxeles de sus celdas |

Regla de diseño: recorriendo los flujos de texto en orden, cada celda nueva se
coloca en su primer uso y una placa de hablante tras los glifos de la primera
línea que la muestra; de izquierda a derecha, con una fila nueva 14 píxeles más
abajo cuando un elemento pasaría de x = 256. El resto de píxeles es 0.

Una segunda herramienta de diseño escribió dos diálogos (uno de sala y uno de
otra zona, ambos de contenido alternativo). Numera las celdas desde 0 en vez de
25 y no tiene placas de hablante: un título dibuja la celda de glifo que nombra,
como hace siempre `_capDrawTextStream`. Sus glifos son de una cara más gruesa
(`dialogue/font_bold`, y en japonés los del segundo) y su atlas lleva un ▼ en
(242, 242) que ninguna celda alcanza. Un diálogo decodificado lo indica en
`atlas`: `face`, `first_glyph` y `marks` (glifos de la cara por posición). Las
celdas del segundo se diseñaron para otro texto sobre una página japonesa que
nunca se redibujó, así que cortan sus glifos; el programa dibuja esos cortes y
la decodificación los conserva como `stored_cells`, con el texto refiriéndose a
ellos como `{cell n}`. Su página es una imagen propia (`dryfield_r04_glyph_page`),
no una que genere el diálogo.

## 10. Invariantes del disco

Sobre los 166 diálogos distintos (213 en bundles). Cada una permite derivar un campo.

| | |
|---|---|
| `field_4` = 8, `slotSize` = 12, `glyphs` = `0x14` | todos |
| slots de comando en orden de número | todos; número de comando = posición en la lista |
| un flujo de texto por registro, en orden de registro, ninguno compartido | todos |
| `limit` = mayor clave entre los registros del comando | 1328 de 1333 comandos |
| `tally_count` de un tally = mayor clave | 69 de 72 |
| `tally_count` sin leer: 1 en counter, flag y room, 0 en plain | la mayoría |
| `message_to` de paso de escena sin leer y sin `0x08`: 1 | 2089 de 2111 |
| celdas de glifo numeradas por primer uso | todos |
| el atlas sigue la regla de diseño y la tabla de celdas no contiene nada más | 105 de 162 decodificados |
| la celda de un hablante de reparto (que ningún registro muestra) tiene el tamaño de su placa | 627 de 637 (el resto: números que ningún diálogo muestra) |

## 11. Forma decodificada

`cap_decode.py decode <dialogue|bundle>` (y la extracción, para todos) →
`assets/USA/cap/<dialogue>.json`; `encode` reconstruye el diálogo y su atlas.
No se escribe nada salvo que ambos se reconstruyan exactamente.

```json
{"commands": [null, {"opcode": "counter", "records": […]}, …,
  {"opcode": "counter", "persists": true, "game_flag": "0x004", "unread": {"tally_first": 1},
   "records": [
    {"key": 0, "type": "line", "text": "{view 12}A SWAT ammunition box...\nIt's filled with 9mm rounds.\n", "room_sound": 5},
    {"key": 0, "type": "line", "action": {"placed_object": 1}, "instant": true}]}],
 "trailing_empty_text": true}
```

| Elemento | |
|---|---|
| `commands` | posición = número de comando; `null` si no hay; termina en el último comando |
| campos de comando y registro | los nombres decodificados de las secciones 6 y 7; se escriben solo si difieren de los valores por defecto de la sección 10 |
| `unread` | bytes que el opcode del comando o el tipo del registro no lee |
| `text` | caracteres; marcado `{view N [logical] [hide]}`, `{choice confirm\|silent\|cursor K}`, `{icon N}`, `{spacer}`, `{palette N}`, `{delay N}`, `{glyph name}`, `{code XXXX}` |
| `speaker` | nombre de la placa; `name#N` cuando la placa vale para varios números |
| `trailing_empty_text` | el flujo vacío extra (sección 1) |
| `atlas` | lo que la regla de diseño no implica: `placed`, celdas que el atlas tiene en otro sitio que el de la regla (`{cell: [x, y]}`); `cast`, celdas de hablantes que ningún registro muestra, `[x, y, w, h]` tal cual (ninguna se dibuja); `drawn`, las que tienen su placa en el atlas; `cells`, una tabla más larga de lo que necesitan sus celdas (4) |

Las imágenes van a la fuente de diálogo, dos fuentes del extractor
(`dialogue/font` y `dialogue/speakers`, registros `font` con `layout = "images"`):
un glifo por carácter, nombrado y asociado a él, y un glifo por placa de
hablante, con sus números en su lib. La imagen de un glifo es su dibujo, índices
de 4 bits leídos por índice (0 es transparente), escrito en la primera paleta de
texto (256, 245) o en la de las placas (304, 246); avanza su ancho y se apoya en
la línea base, como lo dibuja `captions.c`. La extracción decodifica cada
diálogo tras escribir `stages.json` (`extract.decode_dialogues`), de modo que la
fuente contiene todas las imágenes que muestran los diálogos decodificables: 83
glifos y 25 placas.

Reconocimiento inicial: `cap_glyphs.tsv` y `cap_plates.tsv` (hashes, sin
píxeles; los números de hablante de una placa en su tercera columna, para que
los nombres no dependan del orden de decodificación). Los caracteres dibujados
igual comparten línea, y el campo `glyphs` del diálogo en `asset_data.py`
(`{cell: "I"}`) elige. Sin él, `I` frente a `l` se deduce de los usos de la
celda: una minúscula antes la hace `l`; mayúsculas al lado, sola o antes de un
apóstrofo, `I`; al inicio de palabra, una vocal detrás es `l`, una consonante
`I`. Dos celdas de un diálogo con la misma imagen son una de cada.

`<dialogue>.warnings.json`: por celda, una ambigüedad sin resolver (con la
suposición), un glifo o placa no visto, o dos celdas con un mismo carácter.

## 12. Sin resolver

| | |
|---|---|
| `field_4` | siempre 8; función desconocida |
| flag `0x01` | sin lector |
| flag `0x10` (`CAP_SEQUENCE_TITLE_BANK`) | en 96 líneas, 92 sin hablante; se pasa a ambos renderizadores de subtítulos y ambos lo ignoran |
| diseño del atlas | el reparto: una tabla de celdas coloca una placa por cada hablante de algún reparto, en posiciones sobre sus glifos y entre sí, no donde se dibujó el atlas; el diseño que las colocó es desconocido, por eso `cast` las conserva tal cual; 18 atlas colocan celdas fuera de la regla (`placed`) |
