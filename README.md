# PE2DD

## Uso

`play.cmd` (Windows) o `play.sh` (Linux, vía Proton) inician `pe2.exe` con `disk/1.chd`, `disk/2.chd` y la carpeta de datos `data/`. La salida va a `game.log`. Las opciones están documentadas en `src/pe2.example.toml`.

| Tecla | Acción |
|---|---|
| Alt+Enter | Pantalla completa |
| P | Pausa |
| Esc | Menú de pausa |
| R | Reporte visual en `reports/` |
| F8 | Texturas en pantalla (`textures-on-screen.txt`) |
| F9 | PNG del fotograma final a tamaño de ventana en `screenshots/`, con filtros y efectos |
| F10 | Cambio manual de disco |

## Compilar

Desde `src/` (detalle en [BUILDING](src/docs/engine/BUILDING.md)):

```sh
python tools/gen_units.py
python tools/build_game.py
cargo build --release
```

## Estructura

| Ruta | Contenido |
|---|---|
| `data/`, `disk/` | Configuración y mods; imágenes de disco |
| `src/decomp/` | Código C del programa y su build PSX |
| `src/port/` | Lado C del port: rutinas Psy-Q, GTE por software |
| `src/crates/pe2-host/` | Runtime PSX y host en Rust |
| `src/crates/pe2-lang-import/` | Importador de idiomas |
| `src/snapshot/` | Datos para compilar sin el build PSX |
| `src/tools/` | Build, depuración y herramientas de mods |
| `ROADMAP.md` | [Roadmap](ROADMAP.md): líneas de trabajo, fases y avance |
| `src/docs/` | [Modelos](src/docs/MODELS.md), [16:9](src/docs/WIDESCREEN.md), [transiciones](src/docs/TRANSITIONS.md) |
| `src/docs/engine/` | [Arquitectura](src/docs/engine/ARCHITECTURE.md), [compilación](src/docs/engine/BUILDING.md), [mods](src/docs/engine/MODDING.md), [importador de idiomas](src/docs/engine/LANG_IMPORT.md) |
| `src/docs/decomp/` | [Build PSX](src/docs/decomp/OVERVIEW.md), [nombres](src/docs/decomp/NAMING.md) y formatos del disco |

Las fuentes de `src/crates/pe2-host/res/fonts/` y las bibliotecas tienen sus propias licencias; `python tools/third_party.py` genera `THIRD-PARTY-NOTICES.txt`.
