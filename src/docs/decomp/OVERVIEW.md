> Rutas relativas a `src/decomp/`.

# Decompilación

`src/decomp/` es el código C del programa para PlayStation (USA: ejecutable `SLUS_010.42`, paquetes de código y overlays de los dos discos). El port lo compila con clang (ver [`ARCHITECTURE.md`](../engine/ARCHITECTURE.md)); los cambios propios van detrás de `#ifdef PC_PORT`. Su build PSX (GCC 2.8.1 + maspsx, librerías Psy-Q 4.5 en `lib/`) solo hace falta si se cambia el decomp de forma que altere símbolos o unidades; sin él, el port compila desde `snapshot/`.

## Organización

```text
asm/                   # Desensamblado generado por el split
assets/                # Archivos extraídos del disco
build/                 # Salida del build
configs/               # configs de splat, manifiesto de overlays, mapas de símbolos, checksums
include/               # Headers: tipos, headers por módulo, Psy-Q
lib/                   # Objetos .o de Psy-Q enlazados en el ejecutable
linkers/               # Scripts de enlace generados
rom/                   # Imágenes de disco y árboles extraídos
src/                   # C: src/main, src/gameplay, src/title,
                       #   src/<familia>/<overlay>, src/stages/<stage>/rooms/<room>
                       #   (salas día/noche fusionadas), y src/shared: código que
                       #   incluyen varios overlays, por módulo (actor, creatures/<name>,
                       #   effects, room, screen, walk)
tools/                 # Pasos de build, comprobaciones, refactor, tracer, extractor, parches
ninja_config.py        # Configura, extrae y genera el build ninja
```

`asm/`, `assets/`, `build/`, `linkers/` y `rom/` se generan y no se versionan. Las convenciones de nombres están en [`NAMING.md`](NAMING.md).

## Build PSX

Requisitos:

- Python 3.11+ y las dependencias de `requirements.txt` (en un venv; splat se instala con pip).
- Ninja.
- Linux: `binutils-mips-linux-gnu` >= 2.45 (ensamblador, linker, objcopy, cpp; con versiones anteriores suele fallar el ensamblado o el enlace) y `clang-format`.
- Windows y macOS: el compilador, binutils y el preprocesador vienen en `tools/windows/` y `tools/macos/`. En Windows no se usa `tools/build-and-verify.sh`: ejecutar `ninja_config.py` y `ninja` directamente. Los parches de maspsx exigen finales de línea LF.

Herramientas incluidas en el árbol: `tools/maspsx` (front-end de ensamblador compatible con ASPSX, parcheado por el build; ver [`tools/patches/README.md`](../../decomp/tools/patches/README.md)), `tools/objdiff` (diffs por objeto) y el compilador GCC 2.8.1 de PSX en `tools/linux/`, `tools/macos/` y `tools/windows/`.

Pasos, desde la raíz de `src/decomp/`:

1. Colocar las imágenes de los dos discos USA en `rom/image/`: `SLUS-01042.bin` + `.cue` (disco 1) y `SLUS-01055.bin` + `.cue` (disco 2). Cada `.cue` debe referenciar su `.bin` por nombre (`FILE "SLUS-01042.bin" BINARY`).
2. Extraer: `python3 ninja_config.py --iso_extract` (usa `dumpsxiso`; deja `rom/USA/disk1/`, `rom/USA/disk2/` y los archivos del programa en `assets/USA/`). `--iso_extract_minimal` extrae solo lo que necesita el build.
3. Configurar y construir: `python3 ninja_config.py` (ejecuta splat y genera `build.ninja`, scripts de enlace, etc.) y luego `ninja`. En Linux, `./tools/build-and-verify.sh` formatea, reconfigura, construye y comprueba; admite `--only <overlay|familia>[,...]` y `--clean`.

Opciones de `ninja_config.py`:

| Flag | Significado |
|---|---|
| `-iso_e` / `--iso_extract` | Extrae todo de las imágenes |
| `-iso_min` / `--iso_extract_minimal` | Extrae solo lo que necesita el build |
| `-iso_raw` / `--iso_extract_raw` | Extrae solo los archivos crudos, sin descomprimir ni convertir |
| `-o` / `--only` | Divide y construye solo las familias u overlays indicados |
| `--fresh` | Ignora la caché del split y divide todo lo seleccionado |
| `-c` / `--clean` | Limpia la salida del build |
| `-j` / `--jobs` | Trabajadores de split en paralelo (por defecto `$PE2_JOBS`, si no la cantidad de CPU) |
| `-sc` / `--skip_checksum` | Construye sin el paso de checksum |
| `-obj` / `--objdiff_config` | Genera la configuración de objdiff |

Con `decomp/build` presente, `tools/gen_units.py` y `tools/build_game.py` (en `src/`) lo usan en lugar de `snapshot/`; `snapshot/decomp.txt` guarda el commit del decomp al que corresponde el snapshot y un cambio posterior que altere símbolos o unidades lo desfasa.

## Herramientas

| Herramienta | Función |
|---|---|
| `tools/refactor/find_references.py`, `rename_item.py` | Buscan y renombran símbolos C mediante el parseo del compilador, nunca por sustitución de texto |
| `tools/refactor/flag_refs.py` | Todos los lugares donde el código lee o escribe un flag dado |
| `tools/refactor/check_decls.py` | Declaraciones que no coinciden con su definición entre archivos |
| `tools/check/` | Comprobaciones de símbolos, aritmética de punteros y casts |
| `tools/gametrace/` | Registra lo que hace el programa en ejecución, vía el servidor GDB de un emulador, con interfaz de terminal |
| `tools/peassets/` | El extractor de assets y sus decodificadores de formato |

## Documentos

- [`NAMING.md`](NAMING.md): convenciones de nombres de símbolos y módulos
- [`ASSET_FORMATS.md`](ASSET_FORMATS.md): contenedores del disco, imágenes, LZSS
- [`OVERLAYS.md`](OVERLAYS.md): paquetes, slots de RAM, salas, modelos y animaciones
- [`STREAM_FORMATS.md`](STREAM_FORMATS.md): audio MTS y películas STR
- [`TMD_FORMAT.md`](TMD_FORMAT.md): flujos de modelo y sus opcodes
- [`BUNDLE_FORMAT.md`](BUNDLE_FORMAT.md): bundles de recursos (paletas de vista, diálogos, créditos, demos)
- [`CAP_FORMAT.md`](CAP_FORMAT.md): diálogo CAP
- [`LZSS_ENCODER.md`](LZSS_ENCODER.md): el compresor
- [`TASKS.md`](TASKS.md): modelo cooperativo de tareas y actores
- [`tools/patches/README.md`](../../decomp/tools/patches/README.md): parches de maspsx
