# Mods

Un mod es una carpeta de archivos propios que cambia lo que muestra el programa, sin tocar sus datos ni su lógica.

Los mods son una función **experimental**: se cargan solo con las funciones experimentales activas (Settings, General, Experimental en el lanzador, o `[general] experimental = true` en `pe2.toml`), y el lanzador muestra su pantalla Mods solo entonces. `PE2_MODS=1` los activa en una ejecución, sin importar lo anterior.

Un mod no contiene archivos del programa: los recursos se localizan por su posición en los discos o por el hash de lo que reemplazan. Nada extraído de los discos va al repositorio.

## Ubicación

Los mods están en `mods/` dentro de la carpeta de datos (`%APPDATA%\PE2PC\mods` en Windows). Cada mod es una carpeta:

```
mods/
  better-backgrounds/
    mod.toml
    backgrounds/
      rooms/dryfield/gas_station/stage2_101_file10_0.png
      ...
```

`mod.toml` es opcional, y también cada uno de sus campos:

```toml
name = "Better backgrounds"
author = "Your name"
version = "1.0"
description = "Hand-painted backgrounds for the first area"
priority = 0      # el mayor gana si dos mods reemplazan lo mismo
enabled = true    # false mantiene el mod instalado pero sin usar
```

Contenido posible de un mod, todo opcional:

| En el mod | Qué cambia | Sección |
|---|---|---|
| `backgrounds/` | fondos de salas e imágenes a pantalla completa | Fondos e imágenes a pantalla completa |
| `textures/` | modelos, interfaz, piezas de las salas | Texturas |
| `glyphs/` | mapa de una fuente que traen los archivos del mod, para redibujarla más fina | Texto redibujado con fuentes |
| `music/` | canciones | Música |
| `movies/` | películas | Películas |
| `files/` | cualquier archivo del programa, o fragmentos | Archivos del programa |
| `text/` | diálogo y nombres de los hablantes (`text/speakers.toml`) | Diálogo |
| `fonts/` | fuente del diálogo | Diálogo con fuente propia |
| `strings/` | textos de menús, detalles de objetos | Textos de los menús |
| `patches.toml` | memoria del programa (trucos) | Trucos y parches de memoria |

En `backgrounds/`, `textures/`, `glyphs/` y `text/` se pueden usar carpetas propias: lo que une un archivo con lo que reemplaza es su nombre (o, en `text/`, lo que dice por dentro). En `files/` (y en los detalles de objetos de `strings/`) la ruta nombra el archivo del programa; `music/` y `movies/` se leen sin carpetas.

La pantalla **Mods** del lanzador lista los mods instalados, activa o desactiva cada uno y fija su orden (más arriba gana), escribiendo `enabled` y `priority` en cada `mod.toml` y conservando el resto. También desactiva todos los mods (`[mods] enabled = false` en `pe2.toml`, o `PE2_MODS=0`) y abre la carpeta de mods. Los cambios se aplican al iniciar el programa; su log lista los mods usados.

**Install a mod (.zip)** extrae un zip en la carpeta de mods: los archivos en la raíz del zip (`mod.toml`, `backgrounds/`...) van a una carpeta con el nombre del zip, y los que están dentro de una carpeta del zip, a una carpeta con ese nombre. Un mod ya instalado en esa carpeta se reemplaza, conservando si estaba activo y su lugar en la lista.

## Extracción de los archivos del programa

Todo lo que un mod reemplaza se extrae de los discos con un comando, ejecutado en una terminal desde la carpeta de `pe2.exe`:

```text
pe2 --extract
```

Lee los discos que indica `pe2.toml` (o las imágenes dadas tras `--extract`) y guarda en `dumps/` de la carpeta de datos los archivos, imágenes, texturas, canciones, películas y textos. Tarda uno o dos minutos. Para extraer solo algunos, nombrarlos separados por comas: `files` (archivos de los discos y ejecutable), `backgrounds`, `textures`, `music`, `movies` y `texts` (diálogo y textos de menús); por defecto `all`:

```text
pe2 --extract textures,backgrounds [disc1.chd disc2.chd]
```

## Fondos e imágenes a pantalla completa

Las salas son imágenes prerenderizadas de 320x240 píxeles, y las pantallas de título y menú también son imágenes a pantalla completa. Un mod puede reemplazar cualquiera con una imagen propia de cualquier resolución: 1280x960 (4x) sirve para la mayoría, y se escala a la resolución interna.

1. Obtener las imágenes: la extracción (`pe2 --extract`) decodifica todas, unas 1.760 (salas, pantallas de título y menú, primeros planos al examinar cosas), en `dumps/backgrounds/<carpeta>/<lugar>.png`, ordenadas por tipo: `rooms/<área>/<sala>/` (rooms/dryfield/gas_station), `load_screens/`, `title/`... La primera imagen que muestra el programa (`INIT.BS`, en la raíz del disco, fuera de los archivos de los escenarios) está en `startup/`, nombrada por su hash (ver más abajo).
2. Hacer la versión propia (repintar, escalar...) y guardarla como `mods/<mod>/backgrounds/<mismo nombre>.png`, en cualquier carpeta dentro de `backgrounds/`: cuenta el nombre.

El nombre del archivo une el reemplazo con la imagen. La extracción nombra cada imagen por su posición en los discos: el archivo y su fragmento, `stage1_1001_file2_3` es el fragmento 3 del archivo 2 de la carpeta 1001 del escenario 1 (`stage0_file30_2` en el escenario 0); una imagen presente en varios lugares se nombra por el primero. Se conserva el nombre; el contenido puede ser cualquiera. Al iniciar, PE2DD lee esos lugares en los discos para saber qué imagen reemplaza cada archivo: la primera vez, unos segundos en un hilo propio (mientras tanto se ven las imágenes del programa); después los recuerda en `background-places.tsv` de la carpeta de datos y solo lee los lugares aún no consultados (borrar el archivo es seguro).

Las posiciones son iguales en los discos de todas las ediciones, así que las imágenes de otra edición (por ejemplo los títulos de carga con sus textos traducidos) sirven tal cual: extraer los discos de esa edición con una carpeta de datos propia (basta `pe2 --extract backgrounds`) y copiar su `dumps/backgrounds` al mod. Las idénticas a las del programa no cambian nada.

Una imagen también puede nombrarse por el hash de lo que muestra el programa: un hash FNV-1a de 64 bits del tamaño y los píxeles de la imagen tal como se envían al chip gráfico, en 16 dígitos hexadecimales (`9d80a9a2bc7a103c.png`). No requiere leer los discos, pero solo coincide con la imagen de los discos originales.

Notas:

- **Piezas de primer plano.** Las partes de una sala que pasan delante de los personajes (pilares, barandas, bordes de muebles) se dibujan aparte, desde la memoria de texturas, sobre el fondo: son texturas (ver más abajo) y deben reemplazarse para coincidir con el fondo. PE2DD las recorta de los fondos del mod:

  ```text
  pe2 --pieces-from-backgrounds mods/my-mod
  ```

  Para cada cámara de sala cuyo fondo reemplaza el mod (por lugar o por hash, a un múltiplo entero de 320x240), cada texel de sus piezas toma el bloque del fondo donde el programa lo dibuja, así que coinciden exactamente; sus texels transparentes siguen transparentes. Las hojas se escriben en `mods/my-mod/textures/` en las carpetas de la extracción, a la escala de los fondos; un archivo ya existente se conserva (borrarlo para rehacerlo). Los texels dibujados con tinte o semitransparencia, y los de cámaras que el mod no toca, conservan los colores del programa, ampliados. Lee los discos de Setup (o los dados tras la carpeta). `pe2 --camera-pieces-from-backgrounds <mod de fondos> <mod de salida> <imagen de disco> [imagen de disco]` es la variante por cámara.
- **Imágenes modificadas.** Algunas salas cambian un poco su imagen antes de mostrarla de nuevo (una luz que se enciende, el fotograma de la sala detrás de un menú). Esa imagen conserva el reemplazo, con lo que cambió (en bloques de 16x16) dibujado encima desde la imagen del programa, cuando cambió como máximo la cuarta parte.
- **Solo cambia la imagen.** El programa conserva su imagen en la memoria de video; reemplazarla no cambia cómo funciona el programa.
- **Cualquier resolución.** Los reemplazos se ven a cualquier resolución interna.
- **Carga.** Una imagen se lee la primera vez que se muestra su sala (mientras tanto se ve la original uno o dos fotogramas) y se conserva mientras se usa.
- **Solo renderizador por hardware.** Los reemplazos se ven solo con el renderizador de la tarjeta gráfica.

## Texturas

Los modelos (personaje, enemigos, armas), la interfaz (fuentes, HUD, menús), los mapas y las piezas de salas dibujadas sobre los fondos usan texturas, que un mod puede reemplazar a mayor resolución. Las texturas reemplazadas se dibujan solo con resolución interna mayor que 1 (a la de la consola se reducirían a sus texels).

### Cómo funcionan

Las texturas del programa son **hojas** (sheets): columnas de texels (256 de ancho a 4 bits por texel, 128 a 8 bits, hasta 256 de alto), cada una un recurso. El nombre de una hoja (`<sheet>` más abajo) es su posición en los discos: archivo, imagen dentro de él y columna; `stage1_1801_file0_1_0` es la columna 0 de la imagen 1 del archivo 0 de la carpeta 1801 del escenario 1 (`stage0_file1_0_0` en el escenario 0); una hoja presente en varios lugares se nombra por el primero. La extracción nombra así todo lo relativo a una hoja; se conserva el nombre, el contenido puede ser cualquiera. Al iniciar, PE2DD halla qué hoja corresponde a cada nombre en los discos. Las posiciones son iguales en todas las ediciones, así que un mod también se aplica a una traducción, incluidas sus imágenes traducidas.

Una hoja también puede nombrarse por un hash de su contenido, 16 dígitos hexadecimales (`7f1ed755e0e1401a`): coincide solo con esa imagen exacta y gana sobre el nombre por posición para la misma hoja. Con `PE2_TRACE=textures`, el log indica qué hoja es cada nombre por posición.

Casi toda hoja es de 4 u 8 bits: sus texels **no son colores sino números** (índices de una paleta, CLUT), y el programa elige la paleta en cada dibujado. Una hoja suele dibujarse con varias paletas: relleno y contorno de la fuente de la interfaz, variantes de color de un enemigo, página de un mapa e iconos encima. Hay dos formas de reemplazar una hoja:

| | Indexado (`<sheet>-<4\|8>bit.idx.png`) | En colores (`<sheet>.png`) |
|---|---|---|
| Contiene | los números, ampliados | una imagen, colores fijos |
| Coloreado por | la paleta del programa en cada dibujado, como el original | sí misma |
| Varias paletas | cada una dibuja con sus colores | una imagen para todas (o un archivo por paleta) |
| Usar para | **toda hoja de 4 y 8 bits: la forma correcta** | las pocas hojas de 15 bits (color directo); pruebas rápidas |

Una imagen en colores se ve bien solo donde el programa dibuja la hoja con la paleta de la que salió. Las imágenes en color que guarda la extracción son vistas previas: cada hoja coloreada con una paleta que la extracción halla en los discos (la de su archivo, o con la que el código del programa la dibuja), y en algunas hojas solo una suposición. Ampliada y usada tal cual, una vista previa errónea o parcial se ve mal en el programa (un personaje con colores equivocados, iconos como ruido). Ampliada y **convertida a indexada**, la misma imagen solo indica dónde van los números, y el programa los colorea bien.

Donde existen ambos para una hoja, gana el indexado; entre mods, gana el más alto de la lista del lanzador.

### Ampliar texturas, camino rápido

Tras la extracción (`pe2 --extract textures`):

```text
pe2 --upscale-prepare my-work rooms/mist
(ampliar todo en my-work por un factor entero, conservando los nombres,
 a my-work-big, con cualquier escalador)
pe2 --upscale-finish my-work-big mods/my-mod
```

`--upscale-prepare` pone en la carpeta dada cada textura a ampliar, en las carpetas de la extracción: las hojas de 4 y 8 bits como rampas (interfaz, fuentes y hojas de colores desconocidos) o en colores, las de 15 bits en colores. La carpeta tras ella (una de las de la extracción: `rooms/mist`, `characters/aya`, `ui`) toma solo lo que hay debajo; sin ella, todo (unas 2.100 hojas). Sus imágenes son opacas: los colores alrededor de las partes transparentes se extienden hacia ellas, para que un escalador no pierda la transparencia ni las bordee de negro o blanco.

`--upscale-finish` convierte las imágenes ampliadas en texturas del mod, nombradas y ubicadas como las de la extracción: las de 4 y 8 bits como reemplazos indexados (como el paso 5 de más abajo), las de 15 bits como imágenes en colores, todas con la transparencia del programa tomada de la extracción (no importa que el escalador la pierda o la difumine). Reescribe lo que hizo antes; una imagen que no es múltiplo entero de su hoja se omite, indicando por qué.

### Revisar un mod

```text
pe2 --mod-check mods/my-mod my-check
```

pone en `my-check`, en las carpetas del mod, una imagen de cada textura y fondo junto a la del programa (de la extracción, hallada por el mismo nombre), del mismo tamaño, sobre un damero donde son transparentes; las texturas indexadas con los colores de la vista previa del programa. `my-check/report.txt` las lista, con `!!` antes de lo que PE2DD rechazaría o dibujaría mal: una textura que no es múltiplo entero de su hoja (una vista previa del otro bit depth, por ejemplo), un fondo que no tiene la proporción 4:3 del programa, un archivo indexado ilegible, un nombre del que la extracción no tiene imagen (un error de tipeo, o un archivo nombrado por hash: esos no se comparan).

### Ampliar texturas, paso a paso

1. **Extraer**: `pe2 --extract textures`. Guarda en `dumps/`:

   | Carpeta | Qué | Uso |
   |---|---|---|
   | `textures/<carpeta>/<sheet>.png` | cada hoja en colores (vista previa), ordenada por tipo: `characters/aya/10200/`, `enemies/`, `weapons/`, `items/`, `maps/`, `ui/`, `rooms/<área>/<sala>/`, `other/` | mirar y ampliar |
   | `textures-ramp/<carpeta>/<sheet>-<4\|8>bit.png` | cada hoja en grises, cada número con su gris | ampliar fuentes, interfaz, todo lo dibujado con varias paletas |
   | `textures-indexed/<sheet>-<4\|8>bit.idx.png` | los números de cada hoja, a ambas profundidades, en una sola carpeta | herramientas y dibujo a mano |
   | `textures-glyphs/<sheet>-<4\|8>bit.toml` | qué letra es cada celda de las imágenes de texto del programa | `tools/hd_fonts.py` |
   | `textures/index.txt` | cada hoja: carpeta, posición en los discos, dónde carga en la memoria de video, profundidad y origen de los colores de su vista previa | hallar una hoja |

2. **Hallar las hojas.** Explorar `dumps/textures/` por carpeta. Para saber qué dibuja un lugar, pulsar **F8** allí en el programa (con resolución interna mayor que 1): las texturas dibujadas en el siguiente medio segundo se listan en `textures-on-screen.txt` de la carpeta de datos (y en `pe2.log`), cada una con la carpeta y el nombre de la extracción, la profundidad con que se dibuja y el hash de su paleta. `PE2_TRACE=textures` registra cada hoja la primera vez que se dibuja, durante toda la sesión.
3. **Elegir la imagen a ampliar**, por hoja:
   - la vista previa en colores (`dumps/textures/...`) para imágenes: personajes, enemigos, objetos, piezas de salas, mapas (un escalador rinde mejor con colores naturales);
   - la rampa (`dumps/textures-ramp/...`) para fuentes e interfaz, cuyos colores se parecen en cada paleta (relleno y contorno de la fuente de la interfaz).
4. **Ampliar** por un factor entero (4x: una hoja de 256 x 256 a 1024 x 1024), conservando el nombre de cada archivo; las carpetas son libres.
5. **Convertir** a reemplazos indexados, directo al mod:

   ```text
   pe2 --indexed-from-upscale my-upscaled-folder mods/my-mod/textures
   ```

   Imprime cada archivo que escribe. Las hojas sin números (15 bits, unas pocas) dicen `not a 4- or 8-bit sheet`: copiar esas imágenes a `mods/my-mod/textures/` tal cual, en colores. Una hoja dada dos veces (una rampa y una vista previa, o una vista previa por paleta) se hace una vez, desde la primera.
6. **Jugar**, con resolución interna mayor que 1 y mods activos. Las primeras líneas del log cuentan las texturas del mod; una que el programa no puede usar se registra (`ignored indexed texture ...`) y se ve la original.

### Si algo se ve mal

| Se ve | Por qué | Qué hacer |
|---|---|---|
| La textura original, no la propia | resolución interna 1; mods desactivados; el nombre del archivo no es el de la hoja; o fue rechazada (ver `pe2.log`) | revisar eso; `pe2 --indexed-check <archivo>` revisa un indexado |
| La textura con colores equivocados (una cara azul) | una imagen en colores, donde el programa dibuja con otra paleta que la de la vista previa | convertirla a indexada (paso 5) |
| Una franja de ruido en una vista previa (arriba en las hojas de mapas) | parte de la hoja se dibuja a la otra profundidad (iconos de 4 bits en una página de 8): ninguna vista previa muestra ambas | inofensivo: un reemplazo de 8 bits sirve la página y los iconos, dibujados a 4 bits, siguen siendo los del programa (o hacer uno de 4 bits desde la rampa `-4bit` de la hoja) |
| Pixelado, sin suavizar | las texturas indexadas se dibujan sin filtrado (los números no se pueden mezclar) | el detalle es lo que dibuja el escalador: un factor mayor (hasta el de la resolución interna) da bordes más finos |
| La textura de un mod para una imagen traducida nunca aparece | con los discos USA, la imagen traducida viene de `files/` de un mod de traducción, que las posiciones no ven (se leen en los discos) | el mod de traducción debe traer esa imagen en `files/` (lo hace `tools/import_strings.py`) y la textura debe nombrarse por el hash de la hoja traducida; con los discos de la traducción basta el nombre por posición |

### Reemplazos indexados

El detalle completo, para dibujarlos a mano o escribir herramientas.

1. Extraer (`pe2 --extract` o `pe2 --extract textures`): cada hoja de 4 y 8 bits, unas 2.090, se guarda en `dumps/textures-indexed/` (todas en esa carpeta, donde las herramientas las hallan por nombre) a su tamaño propio, como índices, a ambas profundidades: `<sheet>-4bit.idx.png` y `<sheet>-8bit.idx.png`, cada una con su cabecera (`.idx.toml`). El programa puede dibujar una hoja a cualquiera de las dos profundidades (la imagen de 8 bits del título es también el marco de 4 bits de los menús); `depth_source` en la cabecera dice a cuál se sabe que la dibuja ("drawn so: ...") y cuál es la otra.
2. Ampliarla, de dos maneras:
   - **Con un escalador (IA u otro), en bloque.** Un escalador no puede trabajar con índices (un índice entre otros dos es otra entrada de paleta, no un color intermedio), así que amplía una imagen de la hoja y PE2DD devuelve el resultado a índices. Para eso se guardan dos imágenes por hoja:
     - `dumps/textures-ramp/<carpeta>/<sheet>-<4|8>bit.png`, la hoja como rampa: cada índice con su gris (17 de separación a 4 bits). Lo mejor para fuentes, interfaz y todo lo dibujado con varias paletas cuyos colores se parecen en cada una (relleno y contorno de la fuente de la interfaz).
     - `dumps/textures/<carpeta>/<sheet>.png` (o `-<paleta>.png`), la hoja en colores. Lo mejor para imágenes (piezas de salas, personajes) cuya paleta distingue los índices, donde un escalador rinde mejor con colores naturales.

     Ampliar las deseadas por un factor entero (4x: 256 x 256 a 1024 x 1024), conservar los nombres y ponerlas en una carpeta (las carpetas internas se conservan en la salida). Luego:

     ```text
     pe2 --indexed-from-upscale my-upscaled-folder mods/my-mod/textures
     ```

     Cada píxel ampliado pasa a ser, de los índices de su texel y los ocho que lo rodean en el original, aquel cuyo color (o gris) más se acerca al suyo; un empate conserva el de su propio texel. El escalador decide dónde van los bordes; los índices siguen siendo los de la hoja, incluso donde una paleta repite un color, y no aparece ningún índice que no estuviera cerca. Donde el escalador dibujó un degradado entre dos colores de la paleta, píxeles contiguos alternarían entre sus índices (grano): un píxel con como máximo uno de sus ocho vecinos de su mismo índice toma el que tienen la mayoría, así desaparecen las motas y se conservan los bordes y líneas finas.
   - **A mano.** Ampliar por un factor entero repitiendo cada texel, para que sus valores sigan siendo los mismos índices, y dibujar el detalle con los índices que usa la hoja (un lápiz sobre un PNG gris o indexado, sin antialiasing):

     ```text
     pe2 --indexed-scale dumps/textures-indexed/7f1ed755e0e1401a-4bit.idx.png 4 mods/my-mod/textures
     ```
3. Revisarlo (y cualquiera hecho a mano):

   ```text
   pe2 --indexed-check mods/my-mod/textures/7f1ed755e0e1401a-4bit.idx.png
   ```

El programa lo dibuja donde dibuje la hoja a esa profundidad: el índice de cada texel del reemplazo se busca en la CLUT que el programa fijó para la primitiva, en el shader, como la consola busca el del original. El color de índice 0 es transparente, el bit 15 del color sigue decidiendo la semitransparencia, y la mezcla, el sombreado (colores de vértice) y la ventana de textura de la primitiva se aplican como antes.

Formato, versión 1. `<sheet>-<4|8>bit.idx.png` guarda un valor por texel: un PNG gris o indexado de 8 bits por píxel o menos, sin alfa; sus valores almacenados son los índices (al leerlo no se aplica paleta, gamma ni conversión de color). Las filas van de arriba abajo, los texels de izquierda a derecha: el texel (u, v) de la hoja es el bloque en (u, v) por la escala. Su cabecera, `<sheet>-<4|8>bit.idx.toml`:

| Campo | Valor |
|---|---|
| `format` | `"pe2pc-indexed-texture"` |
| `version` | `1` |
| `sheet` | nombre de la hoja, como en el nombre del archivo (su posición o su hash); si se nombra por posición, también sirve el hash de la hoja que hay allí en los discos de origen |
| `depth` | `4` u `8`, como en el nombre del archivo |
| `native_width`, `native_height` | la hoja en texels: 256 (4 bits) o 128 (8 bits) de ancho, 1 a 512 de alto |
| `width`, `height` | tamaño del PNG: el tamaño nativo por un único factor entero (igual en ambos lados), como máximo 2048 |
| `layout` | `"sheet-rows"` |
| `depth_source` | opcional, lo escribe la extracción, no se lee |

Un reemplazo se rechaza (se registra y se dibuja el original) cuando falla alguno de estos datos, cuando un archivo de 4 bits contiene un valor mayor que 15, o cuando el programa dibuja la hoja a la otra profundidad o con otro tamaño que el de la cabecera.

Notas:

- **Solo nearest.** Los índices no se filtran: la opción bilinear suaviza las texturas del programa, no los reemplazos indexados. El detalle es lo que se dibuja a mayor resolución.
- **Solo renderizador por hardware.**

#### Texto redibujado con fuentes

Las imágenes de texto del programa conviene redibujarlas más que ampliarlas. La extracción escribe un mapa de cada una en `dumps/textures-glyphs/<sheet>-<4|8>bit.toml`: su `kind`, sus `sheets` (lado a lado) y, de cada glifo, `cell` (`[u, v, width, height]` en texels) y `text` (`{name}` para un icono o logo, vacío si se desconoce); el de la fuente de la interfaz da además `face` y `baseline` (la fila de la celda sobre la que apoyan sus letras). Los tipos:

| `kind` | Qué |
|---|---|
| `ui-font` | fuente de los menús: tres caras (media, grande, pequeña), según las métricas del ejecutable |
| `loading` | títulos de la pantalla de carga (fecha y lugar), y la copia de su fuente en el informe inicial de la misión: dos mapas |
| `title` | pantalla de título: PRESS START BUTTON, copyright y logo, `New Game`, Continue, Option; su archivo `palette` en los dumps |
| `dialogue` | cada página de glifos del diálogo (el glifo `l` dibuja también la I mayúscula); una fuente de mod lo hace mejor, ver Diálogo |
| `disc-prompt` | líneas del cambio de disco: Change to DISC 1, Change to DISC 2, Wrong DISC |

PE2DD ya redibuja por defecto la fuente de los menús (`ui-font`), los títulos de carga y las líneas del cambio de disco con sus fuentes integradas (`[video] hd_fonts`, a escalas mayores que 1); un reemplazo indexado de un mod para la misma hoja gana. Un mod que reemplaza la fuente de los títulos (la de una traducción, en `files/`) da su mapa en `glyphs/<sheet>-4bit.toml`, como los escribe la extracción (`kind = "loading"`), y PE2DD la redibuja igual. Un glifo cuya imagen queda fuera de su celda (la copia de una traducción dibujada una fila más abajo de donde la lee el programa) da además `like = [u, v, width, height]`, donde está la imagen: su letra se dibuja entera en su celda. Para usar otras fuentes, `tools/hd_fonts.py` redibuja los tres primeros con fuentes elegidas (requiere Python con numpy, pillow y scipy):

```text
python tools/hd_fonts.py ui      <dumps> sans-bold.ttf mods/my-mod/textures --fill-width --weight 0
python tools/hd_fonts.py loading <dumps> serif.ttf mods/my-mod/textures
python tools/hd_fonts.py title   <dumps> mono-regular.ttf mono-bold.ttf mods/my-mod/textures --serif serif.ttf --logo logo.svg
```

Cada glifo se dibuja 8 veces más fino (`--factor`) en su celda, con los índices que usan los glifos del programa, de modo que sus paletas lo siguen coloreando; `--weight` engrosa o adelgaza los trazos (en píxeles del programa) y `--fill-width` ensancha las letras de cada cara hasta los anchos del programa, de modo que cualquier fuente conserva su espaciado (las letras angostas siguen angostas). Las letras de la fuente de la interfaz comparten una escala por cara y apoyan en las líneas base de sus registros, como las dispone el programa (los pares con kerning del programa, como Wr o MM, se solapan como en el original). Sin `--serif` ni `--logo`, el título los conserva como estaban, solo más suaves. El logo se dibuja con las formas de un SVG a la izquierda de x = 320 (en sus unidades).

### Reemplazos en colores

Para hojas de 15 bits y pruebas rápidas; para hojas de 4 y 8 bits lo correcto es un reemplazo indexado (ver "Cómo funcionan").

1. Extraer los archivos del programa (`pe2 --extract`): cada hoja, unas 2.100, se guarda entera en colores en `dumps/textures/`, ordenada por tipo, con los nombres de la decompilación: `characters/aya/10200/`, `enemies/`, `weapons/`, `items/`, `key_items/`, `armor/`, `pe/` (habilidades especiales), `ui/`, `maps/`, `rooms/<área>/<sala>/` (piezas propias de cada sala), `other/` para las pocas que no nombra. `index.txt` lista cada una (con su carpeta), su origen y el de sus colores. Estas imágenes son también la forma de mirar las hojas: las indexadas son números. El `textures/` de un mod puede tener sus reemplazos en cualquier carpeta: cuentan los nombres.

   Los texels de una hoja son números de una paleta, y la paleta que los colorea se elige al dibujar. La extracción la halla en el disco:
   - **Piezas de salas** (lo que pasa delante de los personajes, recortado de los fondos): para cada cámara, el programa halla los sprites que las dibujan mediante el mapa de su escenario y el paquete de la sala, cada sprite con su paleta, y la extracción los halla igual. Cada texel dibujado se colorea como lo dibuja el programa, y los sprites de cada cámara se comparan con su fondo (el log de la extracción indica cuántos difieren). Lo que ningún sprite dibuja nunca se muestra y queda transparente.
   - **Personajes, enemigos, armas, objetos**: sus archivos traen sus paletas, una por columna de sus imágenes (primero las columnas más altas, donde una imagen corta las precede).
   - **Mapas**: ambas columnas de la página de un mapa con la única paleta con que la dibuja el programa, la segunda de las seis de su archivo; los iconos encima son de 4 bits, con otra paleta, y se ven como ruido en la vista previa.
   - **Fuentes del diálogo**: cada página de glifos que usa el diálogo de una sala, donde cargue, con las paletas con que la dibuja el código del programa (las etiquetas de nombre de los hablantes con las suyas).
   - **Pantallas propias de las salas** (terminales, mapas): con las paletas con que las dibuja el código de la sala.
   - **Los créditos**: como los dibujan las pantallas de bonificación tras el final.
   - El resto (7 hojas: trozos de imágenes que no se halla que el código dibuje) sale en gris, cada texel por su número.
2. Hacer la versión propia, a cualquier múltiplo del tamaño de la hoja (4x: 1024 de ancho para una hoja de 256 texels) y guardarla como `mods/<mod>/textures/<mismo nombre>.png`.

Notas:

- **Paletas.** Las partes de una hoja pueden dibujarse con paletas distintas (un enemigo en dos colores): `<sheet>.png` se dibuja con cualquier paleta. `<sheet>-<paleta>.png` (con el hash de una paleta) la reemplaza solo para esa paleta. La fuente de la interfaz (`stage0/file1/0#0`, 4 bits) se guarda una vez por paleta con que se dibuja: las cuatro paletas de relleno y las tres de contorno que el programa carga de su ejecutable (`textUploadPalettes`).
- **Forma.** Una imagen cuyas proporciones no coinciden con la hoja a la profundidad con que la dibuja el programa se rechaza (se registra con el tamaño esperado) y se ve la original.
- **Profundidad.** Que los texels de una hoja sean de 4 u 8 bits sale de la paleta o los sprites que la colorean; en las grises la extracción lo supone (una suposición errónea se ve como ruido, al otro ancho). Con `PE2_TRACE=textures` el log del programa nombra cada hoja al dibujarse, con su profundidad.
- **Transparencia.** Se usa la transparencia de la imagen: los píxeles con menos de la mitad de opacidad no se dibujan. Que el resto se mezcle (semitransparencia) sigue la textura del programa. Una imagen en colores fija una paleta: donde el programa dibuja la hoja con otra (pasada de contorno de una fuente, variante de color), usar `<sheet>-<paleta>.png` por paleta, o un reemplazo indexado.
- **Solo renderizador por hardware**, como los fondos.

## Música

La música del programa es secuenciada: reproduce canciones tipo MIDI en las voces del chip de sonido, una a la vez, cada una conocida por un id de secuencia. Un mod puede reemplazar una canción con una grabación propia (OGG Vorbis, FLAC o WAV, cualquier frecuencia de muestreo, mono o estéreo):

1. Extraer los archivos del programa (`pe2 --extract`): cada canción, 69 en total, la reproduce el secuenciador del propio programa y se guarda como `dumps/music/<id>.wav` de la carpeta de datos, hasta donde se repite su bucle y unos segundos más. Junto a él, `<id>.txt` contiene el bucle de la canción como lo toma `music.toml` (ver abajo), en segundos de ese `.wav` (con precisión de un fotograma, 1/60 s, como coloca las notas el programa); las canciones que terminan tienen `looping = false`.
2. Guardar la grabación como `mods/<mod>/music/<mismo id>.ogg` (o `.flac`, `.wav`). El id son dos dígitos hexadecimales, como en el nombre del archivo: `26` es una de las canciones.

Mientras suena un reemplazo, las voces de la canción se quitan de la mezcla y suena la grabación, siguiendo los fundidos, silencios y ajustes de volumen del programa y deteniéndose cuando la canción se detiene. Los efectos de sonido y el audio de las películas no se tocan. La grabación se repite del final al inicio; los archivos OGG con etiquetas `LOOPSTART` y `LOOPLENGTH` (en muestras) repiten ese tramo. `music.toml` en el mod ajusta esto por canción:

```toml
[track.26]
volume = 0.8        # volumen respecto de la canción original (por defecto 1)
loop_start = 12.5   # segundos (por defecto: la etiqueta, o el inicio)
loop_end = 95.0     # segundos (por defecto: la etiqueta, o el final)
looping = true      # false reproduce la grabación una vez
```

Una grabación se decodifica la primera vez que suena su canción (mientras tanto suena la original) y se conserva.

## Películas

Las películas (FMV) del programa se leen del disco fotograma a fotograma. Un mod puede mostrar en su lugar un archivo de video: un MP4 con video H.264 y, si trae el suyo, sonido AAC, de cualquier resolución y frecuencia de fotogramas.

1. Extraer los archivos del programa (`pe2 --extract`): cada película que lista el programa, 46 en total, se lee de los discos a `dumps/movies/`. Una película se conoce por un hash de su primer fotograma, y también por su duración en fotogramas cuando otras empiezan con el mismo fotograma (uno negro): su nombre es `<hash>` o `<hash>-<fotogramas>`. `<nombre>.str` es la película tal como está en el disco (video y sonido), `<nombre>.mp4` sus imágenes, listas para ser la película de un mod (con el sonido propio de la película), `<nombre>.png` muestra una imagen, `<nombre>.wav` es su sonido (si tiene propio) y `<nombre>.txt` indica su duración en fotogramas y segundos, su frecuencia de fotogramas, su tamaño y dónde figura.
2. Guardar el video como `mods/<mod>/movies/<mismo nombre>.mp4`.

El video no debe usar fotogramas B (el decodificador no los soporta). Con ffmpeg:

```
ffmpeg -i my-movie.mkv -c:v libx264 -bf 0 -pix_fmt yuv420p -c:a aac -b:a 192k <hash>.mp4
```

El programa sigue reproduciendo su propia película por debajo: el video se muestra en su lugar, en el instante que da el fotograma del programa (así sigue su ritmo y se detiene cuando la película del programa termina o se omite), y su sonido reemplaza al de la película. Un video sin pista de sonido conserva el sonido de la película (nuevas imágenes sobre el mismo sonido: `-an` en vez de las opciones `-c:a`). Debe durar lo mismo que el original (el `.txt` indica cuánto).

El `.mp4` de la extracción es la película original como la usa un mod, para partir de él. ffmpeg también lee los archivos `.str`, sonido incluido (su "I/O error" al final es solo que llegó al fin):

```
ffmpeg -i <nombre>.str -c:v libx264 -bf 0 -pix_fmt yuv420p -c:a aac <nombre>.mp4
```

## Archivos del programa

Todo lo demás que lee el programa del disco (modelos, texturas, bancos de sonido, paquetes de salas, textos de menús, diálogo) vive en su propio sistema de archivos: los archivos de `STAGE0.CDF` y las carpetas de `STAGE1.CDF` a `STAGE5.CDF`. Un mod puede reemplazar cualquiera.

1. Extraer los archivos: `pe2 --extract`. Van a `dumps/files/` de la carpeta de datos (unos 130 MB; ambos discos los comparten); cada fondo de sala como imagen a `dumps/backgrounds/`, cada hoja de textura a `dumps/textures/` (ambas ordenadas por tipo), cada canción a `dumps/music/`, cada película a `dumps/movies/` y el diálogo como texto a `dumps/text/`.
2. Hallar el deseado. Con `PE2_TRACE=files` el log del programa nombra cada archivo al leerse, de modo que jugar hasta un lugar muestra qué archivos usa.
3. Poner la versión propia en `mods/<mod>/files/` con la misma ruta.

Un archivo es una sucesión de fragmentos (chunks), y la extracción guarda el contenido de cada uno como `<archivo>/<fragmento>.<tipo>`, por ejemplo `stage1/1501/file6/0.bs` (el fondo de una sala) o `stage0/file20101/2.txt` (la descripción de un arma). Un mod reemplaza un fragmento con un archivo de la misma ruta; el resto del archivo queda como en el disco. `<archivo>.bin` reemplaza en cambio un archivo entero con sus bytes del disco (cabeceras de fragmentos incluidas), para herramientas que construyen archivos por sí mismas.

| Tipo | Qué es | Edición |
|---|---|---|
| `.txt` | Textos de menús y objetos, con marcas (`\Ss`, `\B9`, `\Z` termina) | Cualquier editor de texto |
| `.bs` | Fondo de sala como lo lee el decodificador de películas (MDEC) | Un codificador BS |
| `.pe2img`, `.pe2clut` | Imágenes y paletas para la memoria de video, comprimidas | Herramientas de la decompilación |
| `.pe2pkg` | Paquetes de código y datos (salas, menús, actores), comprimidos | Herramientas de la decompilación |
| `.pe2cap2` | Paquetes de diálogo: imágenes, tablas de glifos y scripts | Herramientas de la decompilación |
| `.spk` | Bancos de sonido | Herramientas de la decompilación |

Las rutas y el contenido de los fragmentos son los de las herramientas de assets de la decompilación (`decomp/tools/peassets`): la extracción coincide byte a byte con su almacén `raw/`, así que pueden descomprimir y reconstruir lo que guarda.

Notas:

- **Tamaños.** Un reemplazo puede ser mayor que el original: el lector de disco lo sirve en lugar del original cuando el programa lo lee, así que nada en el disco se mueve. Pero el programa carga cada fragmento en un lugar fijo de la memoria y lo que sigue puede estar en uso: un texto o paquete mucho mayor que el original puede sobrescribir otros datos. Mantener los tamaños cercanos a los originales salvo que se sepa que el espacio está libre.
- **Código.** Este port ejecuta el código del programa de forma nativa: el código de un paquete no se ejecuta, y cambiarlo impide que el paquete se reconozca (el programa entonces se detiene). Los datos de los paquetes sí pueden cambiar.
- **Diálogo.** Las líneas habladas no se guardan como texto: ver más abajo.

## Diálogo

Las líneas del programa no se guardan como texto sino como imágenes de glifos: cada archivo de diálogo (un archivo CAP, en un paquete `.pe2cap2`) tiene una tabla de glifos dibujados desde una imagen de las letras que usan sus líneas, y sus líneas son índices de esa tabla. La extracción las convierte en texto reconociendo cada imagen de glifo y guarda las líneas de cada archivo de diálogo en `dumps/text/<archivo>/<fragmento>-<n>.toml`:

```toml
cap = "1f9d66fcd224f2dd"   # el archivo de diálogo al que corresponde

[[line]]
record = 0x117C            # la línea, en ese archivo
speaker = "CHIEF"
original = '''
Agent, where are you going?
We need you back here now!'''
text = ''
```

En las líneas, `{_}` es un espacio angosto, `{color N}` cambia el color, `{81NN}` a `{83NN}` inician las opciones de una pregunta y los demás `{XXXX}` son controles (cambios de cámara, iconos). Un glifo no reconocido aparece como `{gN}`.

Salen las 8.400 líneas, salvo dos archivos cuya imagen de glifos no se halló (escenario 1 carpeta 2101, escenario 2 carpeta 401: 67 líneas). La I mayúscula y la l minúscula son la misma imagen en la fuente del programa; la extracción las distingue por su posición en las palabras, lo que puede fallar de vez en cuando.

### Traducir

1. Copiar los archivos a traducir de `dumps/text/` a `mods/<mod>/text/` (con carpetas libres; la línea `cap` indica a qué archivo de diálogo corresponde cada uno).
2. Escribir la traducción de cada línea en su `text`, conservando los códigos `{...}` donde corresponden: las opciones de una pregunta necesitan sus códigos `{81NN}`, y los saltos de línea los pone el traductor (una línea admite aproximadamente lo que la más larga del original).

```toml
[[line]]
record = 0x117C
speaker = "CHIEF"
original = '''
Agent, where are you going?
We need you back here now!'''
text = '''
Agente, aonde você vai?
Precisamos de você aqui agora!'''
```

Las líneas vacías conservan el original, y `original` y `speaker` son solo para el traductor: el programa lee `cap`, `record` y `text`.

Los nombres de los hablantes (las etiquetas sobre las líneas) se traducen una vez para todo el diálogo, en `mods/<mod>/text/speakers.toml`. La extracción los lista todos en `dumps/text/speakers.toml`; dar solo los que se cambian:

```toml
"POLICE OFFICER" = "POLICIAL"
"MALE VOICE" = "VOZ MASCULINA"
```

Cuando el programa carga un archivo de diálogo con líneas traducidas, recibe una copia con el texto de esas líneas, y los glifos que necesitan se agregan a su imagen de glifos, debajo de los originales. Salen de la fuente de diálogo del propio programa (recogida del disco en los segundos posteriores al inicio; un diálogo cargado antes muestra el original hasta cargarse de nuevo), y las letras acentuadas (á à â ã ä é è ê ë í ì î ï ó ò ô õ ö ú ù û ü ç ñ y mayúsculas) se construyen con ella con marcas que dibuja PE2DD. Un carácter que la fuente no tiene aparece como `?`. Los nombres de hablantes los dibuja PE2DD con su fuente integrada (inclinada como las etiquetas del programa), en blanco sobre el recuadro verde del programa, con su traducción si `speakers.toml` la da: las etiquetas del programa son imágenes de nombres completos. `PE2_TRACE=text` registra cada archivo traducido al cargarse.

### Discos de una traducción, tal cual

Los discos de la traducción de aficionados al portugués brasileño funcionan sin mod: indicarlos en Setup en vez de los USA. La traducción conserva el código del programa y reescribe sus textos e imágenes, así que PE2DD reconoce cada paquete de código solo por el código (los textos que contienen son los de la traducción), y lee las letras, sílabas y nombres de hablantes de la traducción en el diálogo, los menús y los títulos de carga por sus imágenes, para dibujarlos con las fuentes de alta definición como los del programa (`glyphs/`, ver "Discos de otra edición" más abajo). Con esos discos no se quiere un mod de traducción hecho desde ellos: dejarlo desactivado.

Otra traducción que conserve el código también funciona; sus letras propias siguen siendo las imágenes que dibuja hasta que sus etiquetas se agreguen a `tools/glyph_labels/` y se rehagan las tablas. Lo que una traducción cambia en el propio código no lo sigue el código nativo, salvo que `crates/pe2-host/src/codefix.rs` conozca el cambio y lo haga en los datos (la de portugués brasileño borra el "OK" del menú de memory card).

### Una traducción desde los discos de otra edición

La extracción lee también el diálogo de discos traducidos: sus imágenes de glifos son las letras del programa encuadradas de otro modo en sus celdas, más las letras que agregan, y sus celdas pueden contener sílabas completas, con el espacio entre palabras dentro de la celda; los glifos se reconocen por su forma (las letras del programa y las acentuadas de la traducción, etiquetadas a ojo), y una celda de varias letras se lee letra por letra. Las celdas que no apuntan a ningún glifo (dejadas por edición manual de los discos) quedan como `{gN}`.

`tools/import_dialogue.py` genera un mod de traducción a partir de eso: extraer los discos del programa y los traducidos, cada uno con su carpeta de datos, y

```text
python tools/import_dialogue.py <original dumps/text> <translated dumps/text> mods/my-translation --name "My translation"
```

pone cada línea traducida en el `text` de la línea del programa en el mismo lugar (mismo archivo, mismo orden: los registros de los archivos traducidos se mueven), donde ambas tienen los mismos controles. Los traductores pueden haber eliminado una línea (una vacía que solo tenía un cambio de cámara, por ejemplo) o agregado otra, así que las líneas se emparejan por su forma: controles, distancia al siguiente registro, saltos de línea, puntuación final, números. `report.txt` lista lo omitido (líneas sin contraparte, líneas con controles distintos) y las líneas con glifos no leídos (mostrados como `?`). Dibujado con una fuente de mod (abajo), cualquier acento aparece.

### Diálogo con fuente propia

PE2DD dibuja por defecto el diálogo con una fuente de alta definición, su fuente integrada (`[video] hd_fonts`, activo salvo que se desactive). `fonts/captions.ttf` (o `.otf`) de un mod reemplaza esa fuente para todo el diálogo, traducciones incluidas (y entonces cualquier carácter que tenga la fuente, acentos incluidos, sin marcas dibujadas por PE2DD). Se usa la del mod activo de mayor prioridad que la tenga. Un `fonts/captions.toml` opcional la ajusta:

```toml
cap_height = 9.0   # alto de una mayúscula en píxeles del programa (el del programa: 9)
tracking = 0       # píxeles añadidos entre letras (puede ser negativo)
weight = 0.0       # píxeles que crecen los trazos (negativo: más finos)
```

Cada archivo de diálogo que carga el programa recibe una copia cuyas líneas usan glifos dibujados con la fuente, agregados a su imagen de glifos debajo de los originales, con las mismas entradas de paleta que los glifos del programa (un contorno oscuro de un píxel, el relleno, los tonos intermedios en los bordes). Así el programa mismo dispone las líneas (con los anchos de la fuente: las líneas se centran con ellos y su recuadro las contiene), las colorea, dibuja su sombra y las revela letra a letra. Los glifos se dibujan dos veces: a la resolución del programa, en la imagen de glifos, para cualquier renderizador y escala; y 8 veces más finos, que es lo que dibuja el renderizador por hardware, de modo que el texto se ve nítido a cualquier escala.

Qué carácter es cada glifo del programa sale de los discos, recogido en los segundos posteriores al inicio (un diálogo cargado antes muestra el original hasta cargarse de nuevo). Los glifos no reconocidos siguen siendo imágenes del programa; los nombres de hablantes se redibujan como en las traducciones (arriba), con la fuente propia de PE2DD. Las líneas toman los anchos de la fuente, así que una fuente ancha puede necesitar `tracking` o un `cap_height` menor para que las líneas largas quepan en pantalla.

Para mods que redibujan las imágenes de glifos (reemplazos indexados de las páginas), la extracción también mapea cada página de glifos del diálogo: ver "Texto redibujado con fuentes" en Texturas.

## Textos de los menús

Los menús, objetos, habilidades especiales, lugares, opciones, tiendas y mensajes de memory card son textos del código del programa (el ejecutable y sus paquetes de código), en la codificación de la fuente de los menús: ASCII, las letras acentuadas de Latin-1 y códigos `\` (`\B9`, `\Sm`: columnas, caras, desplazamientos; `}` `{` `~` `|` dibujan los botones del mando). La extracción los lista en `dumps/strings/<archivo>/<dirección de carga>.toml`, cada texto una vez (donde se halla primero):

```toml
[[string]]
at = 0x800FC16C            # dónde está, como referencia
original = '''
Customize game settings.'''
text = ''
```

Hallarlos es una suposición (secuencias de letras terminadas en cero), así que algunas entradas son bytes de código que casualmente se leen como letras: dejarlas vacías.

Las pantallas propias de PE2DD (el menú de pausa, Esc) tienen textos propios, que no están en ningún disco: la extracción los lista en `dumps/strings/pc/menu.toml`, y los de Options (categorías, ajustes, sus opciones) en `dumps/strings/pc/options.toml`, que se traducen igual (sus títulos se dibujan con la cara pequeña, sin acentos). PE2DD los trae en el idioma del lanzador (`crates/pe2-host/res/lang/<código>.toml`: pt, fr, es, de, it); la traducción de un mod gana sobre ellos.

Los detalles de objetos (Triangle sobre un objeto: especificaciones y descripción larga) son archivos de texto del disco, uno por objeto; la extracción lista cada uno como `dumps/strings/<archivo>/txt-<fragmento>.toml`, el archivo entero en una entrada. El programa lee uno traducido en lugar del del disco, así que puede tener cualquier número de líneas (las cinco primeras son las filas de especificaciones, y `\Z` lo termina).

### Traducirlos

Copiar los archivos a `mods/<mod>/strings/` (carpetas libres) y escribir cada traducción en su `text`; los vacíos conservan el original. El programa lee solo `original` y `text`, así que un archivo propio con entradas de cualquier origen también sirve. Una traducción se aplica donde el programa use ese texto exacto; para un solo lugar (el mismo inglés que en otra parte significa otra cosa), dar su `at` y `here_only = true`:

```toml
[[string]]
at = 0x801D5BDC            # la Help de la configuración de teclas, no el título de un panel
here_only = true
original = '''
Help'''
text = '''
Ajuda'''
```

- Conservar los códigos `\` y los botones donde corresponden.
- Conservar el número de líneas. El texto de un objeto son campos, uno por línea (su nombre, las líneas de su descripción y luego lo mismo sin identificar), y el programa dibuja un campo desde la mitad del texto; una traducción con otro número de líneas se usa solo para su primera línea.
- Una línea admite hasta 63 caracteres (el programa copia líneas a buffers de 64 bytes); las más largas se cortan. Los menús y recuadros conservan su tamaño, así que traducciones más largas que el original pueden desbordarlos.
- La fuente tiene las letras acentuadas de Latin-1 (á à â ä é è ê ë í ì î ï ó ò ô ö ú ù û ü ç ñ ¿ ¡ y mayúsculas), y PE2DD agrega ã õ Ã Õ: construidas desde â ô Â Ô de la fuente con una tilde, y dibujadas con la fuente de alta definición sobre la resolución de la consola. La cara pequeña de los menús (títulos de paneles, Lv., algunas etiquetas) no tiene acentos: ahí las letras acentuadas se dibujan sin acento (SELEÇÃO como SELECAO). Las comillas tipográficas, guiones y puntos suspensivos pasan a los simples; cualquier otro carácter aparece como `?`.
- Los textos que el programa arma por partes (`Obtained` + nombre de un objeto + `.`) se traducen pieza por pieza, en el orden del original.

Las celdas de las letras agregadas están en el mapa de glifos de la fuente de los menús (ver "Texto redibujado con fuentes"), con `like`, la celda de la letra de la que se construyen: un mod que redibuje esa hoja debe dibujarlas ahí.

### Discos de otra edición

`tools/import_strings.py` genera un mod de traducción desde discos traducidos: los textos de los menús, los títulos de las pantallas de carga y las imágenes que cambió la traducción. Extraer los discos del programa y los traducidos, cada uno con su carpeta de datos (`pe2 --extract files,texts,textures`: el importador lee el código de `dumps/files`, las palabras del diálogo de `dumps/text` y la fuente de los títulos de las texturas; sin texturas, los títulos conservan la fuente de la traducción), y

```text
python tools/import_strings.py <original dumps> <translated dumps> mods/my-menus --name "My menus"
```

Las traducciones de discos reescriben los textos en su sitio y reapuntan lo que los usa, así que cada texto se halla donde apuntan los datos y el código de la versión traducida en vez de los del original (textos a los que nada apunta, entre sus vecinos, o donde estaban: tablas de nombres en registros de tamaño fijo). El mismo inglés en otras partes también se busca, en cada paquete de código (`dumps/files/load-addresses.txt` indica dónde carga cada uno; la extracción lista un texto solo donde lo halla primero, pero la tienda de cada sala que tiene una guarda su propia copia): la traducción de un texto es la que tienen la mayoría de sus lugares, y un lugar traducido de otro modo recibe la suya, solo para él (`here_only`).

Sus bytes se leen con la fuente de la versión traducida: esas traducciones dibujan las letras que necesitan, y sílabas completas, sobre códigos que los menús no usaban, un conjunto distinto en cada una de las tres caras de la fuente. Un código se lee como la letra del programa de la misma imagen en la misma cara, o como una imagen etiquetada en `tools/glyph_labels/<nombre>.toml` (`[menus]`; la de la traducción de aficionados al portugués brasileño es `ptbr.toml`); cada texto se lee en la cara donde hay más códigos conocidos y más palabras propias de la traducción (de su diálogo, `dumps/text`). `report.txt` lista lo omitido, y las imágenes desconocidas se guardan en `report-glyphs/` para etiquetarlas.

Los títulos de las pantallas de carga (fecha y lugar) no son texto sino glifos de una fuente propia; una traducción redibuja esa fuente, así que salen tal cual: su tabla de glifos y los títulos como `patches.toml`, y el mapa de sus glifos en `glyphs/` (letras leídas como las del programa de la misma imagen, o por los `[captions]` de las etiquetas), de modo que PE2DD las redibuja más finas como las del programa.

PE2DD también lee esas imágenes por sí mismo, desde tablas de sus hashes (`crates/pe2-host/src/mods/glyphs/`): las fuentes de los títulos y de los menús, y las etiquetas de nombres de hablantes que dibuja una traducción. Una traducción cuyas etiquetas están en `tools/glyph_labels/` se agrega a ellas desde los dumps de ambas versiones (`pe2 --extract files,textures,texts`, que también lista la imagen de cada etiqueta de nombre en `dumps/text/labels.tsv`; los `[speakers]` de las etiquetas los nombran como la traducción):

```text
python tools/gen_glyph_tables.py <original dumps> ptbr=<translated dumps>
```

Cada imagen que cambió la traducción (la fuente de los títulos, una por archivo de pantalla de carga; mapas, letreros, las pantallas `GAME OVER` y de final) va en `files/`, de modo que el programa muestre la traducida; una textura hecha para esa imagen se aplica solo con ella, y solo nombrada por el hash de la hoja traducida (un nombre por posición equivale a lo que hay en los discos allí, la imagen del programa). Unas pocas siguen siendo las del programa, y PE2DD u otros mods las reemplazan (la fuente de los menús, la hoja del HUD, la página del título: `PICTURES_KEPT` de la herramienta).

### Discos de una edición europea

Las ediciones francesa, alemana, española e italiana (SLES-02559 a SLES-02562) se reconstruyeron desde las mismas fuentes: su código y datos están en otro lugar y sus fuentes asignan otros códigos a las letras, así que sus textos se hallan alineando el código de ambas versiones en vez de en su sitio. Las letras acentuadas de su diálogo están en las tablas de imágenes de glifos de PE2DD; la extracción lista las imágenes que no conoce en `dumps/text/glyphs-unknown.tsv`, con palabras donde aparecen, para nombrarlas allí.

pe2-lang-import ([LANG_IMPORT.md](LANG_IMPORT.md), junto a `pe2.exe`) genera ese mod desde los discos del jugador (diálogo, menús, objetos, imágenes de texto, títulos de carga y películas con texto). La pantalla Mods del lanzador lo inicia.

Los títulos de las pantallas de carga de esas ediciones son registros del ejecutable, en otro lugar y dispuestos de otro modo (la edición francesa dibuja los suyos abajo a la derecha), así que no se pueden parchear en su sitio. En cambio, `captions.toml` de un mod da la tabla de celdas de los títulos y, para cada script de título del programa, el que se muestra en su lugar, dónde y sobre qué recuadro. Antes de mostrar un título, PE2DD apunta su registro al del mod (las imágenes de las celdas que agrega la edición vienen en `files/` del mod, con la fuente de los títulos):

```toml
cells = "00000a0a1000090a..."  # tabla de celdas (bytes u, v, ancho, alto), hex

[[caption]]
original = "121e292d..."       # script del programa, hex, sin su byte final
text = "37452c1e..."           # el que se muestra en su lugar
x = -34                        # dónde (píxeles del entorno de dibujo)
y = 54
line_height = 15
box_width = 190                # su recuadro
box_height = 32
```

## Trucos y parches de memoria

`patches.toml` de un mod cambia la memoria del programa en cada fotograma, como un cartucho de trucos: códigos GameShark (Action Replay) como circulan para PlayStation, o escrituras directas.

```toml
[[cheat]]
name = "Always 50 HP"
codes = ["80073BA0 0032"]

[[patch]]
name = "Always 7 MP"
address = 0x80073BA4   # una dirección de RAM de PlayStation
size = 2               # 1, 2 o 4 bytes (por defecto 4)
value = 7
```

Ambos se aplican en cada vertical blank, antes del handler del propio programa, con el programa detenido. Cada entrada admite `enabled = false` para conservarla sin usarla. Donde dos mods escriben el mismo lugar, el más alto en el orden escribe al final y gana.

Tipos de código GameShark soportados: `80` (escritura de 16 bits), `30` (escritura de 8 bits), `10`, `11`, `20`, `21` (incremento y decremento de 16 y 8 bits), `D0` a `D3` y `E0` a `E3` (igual, distinto, menor y mayor de 16 y 8 bits: el siguiente código se ejecuta solo si pasa la prueba) y `50` (repetidor serial). Un truco con otro tipo (activadores por botón como `D4`, temporizadores como `C0`) se omite, y el log del programa dice por qué.

Los mapas de símbolos de la decompilación dan las direcciones de las variables del programa (`gPlayerStatus` contiene HP, MP, experiencia y más).

Un parche que escribe en cada fotograma también escribe mientras carga una partida: uno que cambie `gPlayerStatus` hace que el programa informe la partida como corrupta. Desactivar esos mods para cargar, o proteger el código con una condición.
