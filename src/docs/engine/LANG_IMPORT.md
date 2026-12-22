# pe2-lang-import

Genera mods de idioma para PE2DD: francés, alemán, español, italiano o japonés.

PE2DD usa los discos USA. Este programa lee los discos propios de otra edición y los convierte en un mod con:

- diálogo y nombres de los hablantes;
- menús, objetos y sus descripciones;
- imágenes de texto (mapas, letreros, fuente de los títulos de carga);
- títulos de carga;
- las dos películas con texto (la del menú de título y la del prólogo).

De la edición japonesa toma el diálogo y las tres películas con texto (también la llegada al primer pueblo). Los menús, objetos y títulos de carga quedan en inglés.

Nada del programa original viaja con esta herramienta: todo se lee de los discos del usuario.

## Requisitos

- PE2DD configurado con los discos USA. `pe2-lang-import.exe` va junto a `pe2.exe`.
- Volcados propios de otra edición, discos 1 y 2, como imágenes `.chd` o `.cue`:

  | Idioma | Edición |
  |---|---|
  | Francés | SLES-02559 |
  | Alemán | SLES-02560 |
  | Español | SLES-02561 |
  | Italiano | SLES-02562 |
  | Japonés | SLPS-02480/81 |

- Unos 2 GB libres durante la importación (se liberan al terminar).

Es un programa de Windows; en Linux y Steam Deck corre bajo Proton junto a PE2DD.

## Uso

1. En el lanzador de PE2DD, abrir **Mods** y pulsar **Import a language from European discs...** (o ejecutar `pe2-lang-import.exe` directamente).
2. Elegir los discos de la otra edición. Los discos USA salen de los ajustes de PE2DD.
3. Pulsar **Make the mod**. La importación tarda unos minutos.

El mod se guarda en la carpeta `mods` de PE2DD y queda activado. Los mods requieren **Experimental features (mods)** en **Settings > General**. Para que las pantallas de PE2DD (lanzador, menú de pausa, Options) también salgan en el idioma, elegirlo en **Settings > General > Language**.

Mantener activo un solo mod de idioma a la vez.

## Desde terminal

```
pe2-lang-import run [--pe2 <pe2.exe>] --usa <disc 1> <disc 2> --release <disc 1> <disc 2>
pe2-lang-import import <USA dumps> <release's dumps> <mod folder> [--name NAME]
```

- `run` hace lo mismo que la ventana.
- `import` genera el mod a partir de dos extracciones ya hechas. Cada extracción es `pe2 --extract files,textures,texts` ejecutado en su propia carpeta de datos (`PE2_HOME`).

## Funcionamiento

Las ediciones europeas se reconstruyeron desde las mismas fuentes, por lo que su código y datos están en otras direcciones, y sus fuentes asignan otros códigos a las letras.

- **Diálogo:** las líneas se emparejan archivo por archivo, en orden (alineación por controles, disposición y puntuación).
- **Menús:** cada texto se halla donde apunta el código europeo. Sus letras se leen con la fuente de esa edición y se cotejan con sus propios textos.
- **Objetos:** se emparejan en orden, por los modelos y números de sus nombres.
- **Títulos de carga:** cada registro se muestra con su traducción europea. Los títulos al cargar una partida quedan en inglés en los discos europeos, por lo que se construyen con una fecha traducida y los nombres de lugar de `crates/pe2-lang-import/res/<language>/places.toml`.

Los nombres de los hablantes (`crates/pe2-lang-import/res/<language>/speakers.toml`) son imágenes en los discos, transcritas a mano.

La edición japonesa dibuja el diálogo de cada sala con una imagen de glifos propia, con solo los kana y kanji que esa sala necesita. La extracción de PE2DD no puede leerlos.

- `crates/pe2-lang-import/res/ja/pages.toml` da la imagen de glifos de cada archivo de diálogo.
- `crates/pe2-lang-import/res/ja/glyphs.toml` da el carácter de cada glifo, indexado por el hash de su imagen. Los 1775 glifos se leyeron una vez, por OCR y a ojo.
- Las líneas se insertan en las líneas del programa en el mismo lugar, archivo por archivo. Un archivo con distinto número de líneas, o una línea con otras opciones, queda en inglés.
- PE2DD las dibuja con la fuente del mod (`crates/pe2-lang-import/res/ja/NotoSansJP-Bold.otf`, licencia en `crates/pe2-lang-import/res/ja/OFL.txt`).

## Compilación

Desde `src/`, igual que `pe2.exe` (ver [BUILDING.md](BUILDING.md)):

```
cargo build --release --target i686-pc-windows-msvc -p pe2-lang-import
```

Tests: `cargo test -p pe2-lang-import`.

## Licencia

La fuente `crates/pe2-lang-import/res/ja/NotoSansJP-Bold.otf` se rige por la licencia de `crates/pe2-lang-import/res/ja/OFL.txt`.
