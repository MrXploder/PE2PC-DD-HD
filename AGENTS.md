# AGENTS.md

Guía para agentes de código que trabajan en este proyecto.

## Git

Trabajar en la copia principal del repositorio. Crear un worktree solo cuando sea estrictamente necesario. Al terminar, conservar los resultados útiles en `.local-codex/` de la copia principal y retirar el worktree temporal tras comprobar que no quedan cambios pendientes.

## Delegación

Cuando haya trabajo independiente que convenga ejecutar en paralelo, el agente principal delega sin esperar una petición adicional del usuario.

- Usa `finder-agent` para localizar archivos, símbolos y referencias en modo de solo lectura.
- Usa `coder-agent` para implementar y probar cambios de código autorizados. Un diagnóstico por sí solo no autoriza ediciones.
- Asigna a cada agente un objetivo, un alcance y un resultado verificable. Reserva cada archivo para un único editor.
- Para estos dos perfiles prevalecen el modelo y el razonamiento de `.codex/agents/<nombre>.toml` sobre la regla global de `gpt-5.4-mini`. Si la interfaz no admite seleccionar el perfil por nombre, pasa sus instrucciones, modelo y razonamiento al crear el subagente. Si falta el modelo, continúa localmente sin sustituirlo.
- El agente principal comprueba las referencias, revisa el diff y valida las pruebas pertinentes antes de aceptar el resultado.

## Estructura

Port nativo a PC de un programa de PSX a partir de su decompilación.

| Ruta | Contenido |
|---|---|
| `pe2.exe` | Ejecutable instalado, compilado desde `src/` |
| `build.cmd`, `build.sh` | Compilan con `src/tools/build.py`; aceptan `check`, `test` e `install` |
| `play.cmd`, `play.sh`, `PE2DD.desktop` | Lanzadores (Windows directo, Linux vía Proton con `PROTON_PATH` opcional). Fijan `PE2_HOME=data`, `PE2_MODS=1` y, si no vienen definidos, `PE2_MODEL_DUMP=1`, `PE2_MODEL_DEPTH=1`, `PE2_MODEL_LIGHT=pixel` y `PE2_TRACE=models`, pasan los CHD de `disk/` y escriben en `game.log` |
| `data/` | `pe2.toml` (configuración de esta instalación) y `mods/pe2dd/` (`backgrounds/`, `textures/`, `textures-by-camera/`, `movies/`) |
| `disk/` | CHD originales del usuario. Nunca se leen, copian ni publican |
| `src/` | Código; estructura en `README.md` |
| [SYNC.md](SYNC.md) | Traspaso entre equipos, estado verificado y siguiente tarea |
| [.codex/agents/](.codex/agents/) | Perfiles compartidos por Git. Los registros y binarios de trabajo locales van en `.local-codex/`, fuera de Git |
| `ROADMAP.md` | Líneas de trabajo, fases y avance; se actualiza al terminar cada paso |
| `src/docs/` | Notas propias (`MODELS.md` y `WIDESCREEN.md` con el diseño de cada línea del roadmap; `TRANSITIONS.md`), `engine/` (motor) y `decomp/` (decompilación y formatos del disco) |

## Compilación

Objetivo fijo `i686-pc-windows-msvc` (`src/.cargo/config.toml`): las estructuras del programa se superponen a datos del disco y asumen punteros de 4 bytes. Requiere Windows con Rust, VS Build Tools x86, LLVM ≥ 18 en `PATH` y Python ≥ 3.10, y `core.autocrlf` desactivado (los parches del decomp no aplican con CRLF).

Desde `src/`:

```sh
python tools/build.py          # los tres pasos de abajo; --check, --test, --install
python tools/gen_units.py      # unidades e imágenes (desde decomp/build o, si no está, snapshot/)
python tools/build_game.py     # C del programa -> build/game/pe2game.lib
cargo build --release          # target/i686-pc-windows-msvc/release/pe2.exe
```

`snapshot/` corresponde al commit del decomp de `snapshot/decomp.txt`. Cambios en `#ifdef PC_PORT`, `src/port/` o Rust no lo afectan; renombrar, agregar o quitar símbolos o unidades del PSX lo deja desfasado y hay que regenerarlo desde el build PSX.

`python tools/build_game.py --route-calls` habilita `PE2_INTERPRET` y `PE2_SHADOW` para comparar funciones nativas con el MIPS original.

Antes de reemplazar el `pe2.exe` instalado, guardar una copia con su SHA-256 y sustituirlo de forma atómica.

### Compilación local en Steam Deck — verificado el 2026-12-23

La instalación local está en `/home/deck/QuackedGames/PE2DD`, con el código fuente en `src/`. No es necesario usar Windows para compilar en este entorno: existe una toolchain local para compilación cruzada en `/home/deck/Documents/Codex/2026-12-11/si/work/pe2pc-toolchain/`.

- Se verificó la existencia de `env.sh`, `bin/`, `cargo/`, `rustup/`, `sysroot/`, `windows-sdk/` y `windows-cache/`.
- Tras cargar `env.sh`, funcionan `rustc 1.100.1` y `cargo 1.100.1`. Los targets instalados son `i686-pc-windows-msvc` y `x86_64-unknown-linux-gnu`.
- Se verificó la existencia de `Cargo.toml`, `Cargo.lock`, `tools/gen_units.py` y `tools/build_game.py` dentro de `src/`.
- La compilación anterior es de perfil `debug`, no `release`. Su resultado está en `src/target/i686-pc-windows-msvc/debug/pe2.exe`. No confundirlo con el ejecutable intermedio dentro de `debug/build/pe2-host/.../out/`.
- El ejecutable instalado `pe2.exe` (31 MB, fechado el 21 de diciembre a las 18:56) y el resultado anterior de `debug` tienen el mismo SHA-256, confirmado por el usuario: `788ff5c224404901d2c08f828856cc37ed7001f123119abf1394470dbb8bbb5f`.

Para recompilar localmente, conservando el ejecutable instalado:

```bash
cd /home/deck/QuackedGames/PE2DD/src &&
source /home/deck/Documents/Codex/2026-12-11/si/work/pe2pc-toolchain/env.sh &&
cp -a ../pe2.exe "../pe2.exe.backup-$(date +%Y%m%d-%H%M%S)" &&
python tools/gen_units.py &&
python tools/build_game.py &&
cargo build --offline --locked --target i686-pc-windows-msvc -p pe2-host
```

Los operadores `&&` detienen la secuencia ante un error. El comando usa las dependencias locales y conserva el lockfile; no actualizar dependencias automáticamente. La compilación genera archivos dentro de `src/` y no debe sustituir el ejecutable instalado.

Después de una compilación exitosa, comprobar los hashes del ejecutable instalado y del nuevo resultado, verificar el respaldo y realizar las pruebas pertinentes antes de instalarlo de forma atómica. Una compilación exitosa no implica aprobación visual.

**Estado:** entorno, fuentes y coincidencia de ejecutables verificados. El comando de respaldo y recompilación fue proporcionado al usuario, pero todavía no consta su ejecución ni su resultado. No dar por realizado el respaldo, la nueva compilación ni la instalación.

## Tests y verificaciones

```sh
cargo test --release -p pe2-host -p pe2-lang-import   # tests en #[cfg(test)] del mismo archivo
cargo test --release -p pe2-host mods::kit            # filtro por módulo o test
cargo fmt --all --check                                # max_width 120
cargo clippy --release -p pe2-host --tests
python tools/probe_units.py                            # cada unidad compila para PC
```

`pe2.exe` tiene modos sin ventana (`--dynamic-masks-check`, `--mod-check`, `--backdrop-seek-check`, entre otros) y herramientas de mods (`--extract`, `--upscale-prepare`, `--build-rgba-cache`, entre otros); la lista y sus argumentos están en `crates/pe2-host/src/main.rs`.

Las pruebas visuales las hace el usuario ejecutando el programa; compilar o pasar los checks no las aprueba.

## Arquitectura

Detalle en `src/docs/engine/ARCHITECTURE.md`.

1. **Código del programa** (`src/decomp/src`, C): compilado con clang por `tools/build_game.py` a una librería estática. Los cambios del port van detrás de `#ifdef PC_PORT` y dejan el build PSX idéntico. Lo propio del port dentro del fork está en `decomp/src/main/pc/`.
2. **Lado C del port** (`src/port/`): rutinas Psy-Q, GTE por software (`port/include/pc/gte.h`), subpíxel (`pgxp.c`), thunks de imágenes (`images.c`), trampolín entre overlays (`dispatch.s`).
3. **Runtime PSX** (`crates/pe2-host/src/runtime/`): CD-ROM, GPU (wgpu en `gpu/hw.rs`), SPU/XA, MDEC, memcard, VSync, IRQ (`irq.rs`), accesos a los primeros 64 KiB (`lowmem.rs`) e intérprete R3000 de depuración (`mips.rs`).
4. **Host** (`crates/pe2-host/src/`): ventana, lanzador egui, configuración (`config.rs`, `settings.rs`) y mods (`mods/`). `crates/pe2-lang-import` es un programa aparte que convierte discos de otras regiones en mods de traducción.

Ideas que cruzan varios archivos:

- **Memoria**: 2 MiB de RAM en `0x80000000` (con espejos KSEG1/KUSEG) y scratchpad en `0x1F800000`, como en la PSX. Los globales se cargan desde el ejecutable del disco; el binario no contiene datos del programa original.
- **Re-enlace por imagen** (`tools/pclink.py`): los datos en C pasan a símbolos `psx_<ADDR>` y las funciones a `pcfn_<imagen>_<ADDR>_<nombre>`; al cargar un overlay el runtime escribe un `jmp` en cada dirección PSX, así los punteros a función de sus datos funcionan. Lo que no tiene cuerpo en C se llama `pcrt_<nombre>` y, si falta, cae en un stub que registra la llamada.
- **Overlays**: tras cada callback de CD, VBlank y VSync el runtime compara hashes de cabeza y cola en cada dirección de carga e instala los thunks de la imagen presente.
- **Mods**: cambian lo que se muestra, nunca la lógica. Archivos por primer sector (`mods/files.rs`), fondos por hash de la imagen enviada a VRAM (`mods/backgrounds.rs`), texturas por catálogo de hojas (`mods/sheets.rs`), textos por `pc_text_translate` (`mods/strings.rs`), música y películas por hash. Lo propio de PE2DD: `mods/dynamic_masks.rs`, `mods/mask_cache.rs`, `mods/rgba_cache.rs` y `camera_trace.rs` (en `crates/pe2-host/src/`).

## Reglas

- Documentación sobria, tipo notas técnicas: el proyecto debe parecer personal y de aprendizaje sin decirlo ni explicar de qué trata, y sin presentarse como producto.
- Nunca mencionar el título original, sus personajes ni mecánicas con nombre propio (respuestas, código, comentarios, interfaz, commits, documentos). En vez de "juego": "programa", "código" o sus variantes.
- Sin créditos, reconocimientos ni referencias a otros proyectos, personas o servicios en la documentación; solo se conservan las licencias obligatorias de fuentes y bibliotecas.
- No renombrar `src/decomp/`, `src/snapshot/` ni los identificadores (`pe2.exe`, `pe2-host`, `PE2_*`, `pe2.toml`, `%APPDATA%\PE2PC`): rompería el build o la instalación.
- Nunca agregar imágenes de disco, archivos extraídos, includes generados desde el disco, partidas ni capturas (`src/.gitignore` los excluye).
- El comportamiento del programa original es la referencia; las mejoras son opcionales y desactivables.
- Antes de tocar cachés, precarga o tiempos de presentación de fondos, máscaras y películas, leer `src/docs/TRANSITIONS.md`.

## Sustitución de modelos 3D — estado al 2026-12-23

### Objetivo y alcance

Sustituir la malla visible del modelo de prueba `10200` por una de mayor resolución, reutilizando el esqueleto y las animaciones originales. La sustitución debe ser exclusivamente visual, opcional y reversible. No modificar la lógica, colisiones ni temporización del programa para adaptar el recurso gráfico.

### Preparación del recurso

- Referencia original extraída en GLB: 792 triángulos, texturas y 19 articulaciones. El GLB de referencia no contiene clips de animación; las animaciones del programa se gestionan por separado.
- Se evaluaron distintas herramientas de generación 3D y se eligió una malla generada a partir de referencias visuales. Se corrigió su escala antes de importarla definitivamente.
- Malla generada inicial: 7.961 triángulos, 10.069 vértices registrados, un material y tres texturas; sin esqueleto propio. Altura aproximada de 167,3 cm, igual a la referencia. Anchura y profundidad ligeramente superiores (48 y 28,8 cm frente a 44,8 y 25,3 cm).
- Estas cifras corresponden a la malla anterior a la soldadura y las correcciones; no asumir que son las cifras finales del GLB.
- Edición en Blender 5.3.1 sobre macOS, con automatización mediante scripts Python en la consola. Se conservó la referencia original y se crearon respaldos independientes antes de las correcciones importantes.

### Adaptación al esqueleto

1. Importar ambas mallas, comprobar escala y alineación frontal y lateral en reposo. Conservar la jerarquía, nombres, transformaciones de reposo y articulaciones originales.
2. Crear en la malla nueva los grupos de vértices originales y transferir pesos mediante `DATA_TRANSFER`, `VGROUP_WEIGHTS`, `POLYINTERP_NEAREST`, correspondencia por nombre y mezcla `REPLACE`.
3. Aplicar únicamente el modificador de transferencia. Emparentar la malla al armature conservando `matrix_world`; agregar un modificador `ARMATURE` con grupos de vértices. No aplicar este último ni convertir una pose de prueba en reposo.
4. Resultado inicial: 19 grupos, 19 articulaciones y cero vértices sin peso. Esto no garantizó una deformación correcta: aparecieron influencias cruzadas entre manos, brazos, chaqueta y muslos.
5. Se depuraron influencias anatómicas incorrectas, se trabajó sobre una copia con vértices soldados y se revisaron las normales. Se suavizaron localmente los pesos mediante vecinos de la topología y se normalizaron los valores. No reconstruir el esqueleto para resolver defectos de la malla.
6. Se corrigieron hombros y axilas individualmente, y posteriormente se transfirieron pesos por simetría del lado izquierdo al derecho (254 vértices, ninguno omitido). La geometría no es perfectamente simétrica: desviación media de 5,65 mm y máxima de 15,27 mm en la región analizada.
7. Se corrigió la transición pelvis-muslos, especialmente las aristas de la entrepierna con extremos asignados casi exclusivamente a muslos opuestos. Se probaron ambas caderas por separado y conjuntamente.
8. Se suavizó la transición cintura-pecho y se redujeron influencias de los brazos en la parte inferior de la chaqueta (238 vértices procesados, cero sin pesos). Se conservó un respaldo previo.

### Validación realizada en Blender

Se utilizaron poses temporales, restableciendo `matrix_basis` entre pruebas. Se inspeccionaron visualmente hombros, codos, muñecas, caderas, rodillas, tobillos, torso y cabeza. Las pruebas incluyeron elevación de hombros y caderas de 60°, flexión de rodillas, rotación de muñecas y cabeza de 45° y torsión del torso.

Para diagnosticar deformaciones se comparó la longitud de las aristas en reposo y en pose evaluada. El cociente 1 representa la longitud original; 3 representa el 300 % de dicha longitud. Se inspeccionaron los pesos de los extremos de las aristas más afectadas.

| Región | Cociente máximo inicial | Último valor medido | Observación |
|---|---:|---:|---|
| Hombro izquierdo | 19,972 | 4,158 | Medición anterior a la depuración anatómica adicional; aprobación visual posterior |
| Hombro derecho | 14,166 | 3,748 | Dos aristas sobre 300 % en esa medición; transferencia simétrica posterior sin nueva medición registrada |
| Cadera izquierda | 11,392 | 2,735 | Cero aristas sobre 300 % tras la corrección medida |
| Cadera derecha | 4,680 | Pendiente | Corrección posterior aprobada visualmente |
| Torso | 3,417 | Pendiente | Corrección posterior; se decidió avanzar sin repetir el diagnóstico numérico |

La inspección final en reposo con materiales visibles fue satisfactoria. Persisten pequeñas diferencias entre hombros y pliegues en la chaqueta durante ciertas poses. Se aceptaron provisionalmente para priorizar la integración. No confundir esta aprobación visual con la validación de animaciones originales en el programa.

### Exportación y sincronización local

- El archivo editable de Blender conserva el modelo original, la malla corregida, el armature y las copias de respaldo. La malla corregida es la copia de trabajo soldada, no la importación inicial ni los respaldos.
- Antes de exportar, restablecer todas las poses de prueba y poner el armature en `REST`. Guardar el proyecto y empaquetar recursos externos (`File > External Data > Pack Resources`).
- Seleccionar exclusivamente la malla corregida y el armature original. Exportar GLB con UV, normales, materiales y skin; conservar todas las influencias (`export_all_influences=True`), sin animaciones de prueba (`export_animations=False`) y sin aplicar modificadores (`export_apply=False`). Excluir la malla original y respaldos de la exportación.
- Se proporcionó el script de exportación y el comando de copia a `~/Repos/PE2-DD-HD/sync/`. No consta todavía la salida de ejecución de esos comandos ni la validación del archivo resultante.
- `sync/` es una zona de intercambio local para el proyecto editable `.blend` y el GLB remasterizado. Identificar los archivos existentes por extensión y versión; no renombrarlos automáticamente. No incorporar copias `.blend1`, exportaciones intermedias ni respaldos sueltos. Mantener los recursos derivados y extraídos fuera del control de versiones conforme a las reglas del proyecto; comprobar las exclusiones antes de cualquier commit.

### Siguiente paso: integración y comprobaciones pendientes

1. Confirmar la existencia de los dos archivos en `sync/` y registrar sus tamaños y SHA-256. Validar el GLB antes de modificar el runtime.
2. Inspeccionar el GLB exportado: malla, materiales, imágenes integradas, UV, normales, índices, skin, nombres y jerarquía de las 19 articulaciones, matrices de bind inversas, transformaciones y pesos normalizados. Comprobar el número real de influencias por vértice y si el consumidor admite conjuntos adicionales `JOINTS_n` / `WEIGHTS_n`.
3. Leer `src/docs/MODELS.md`, `ROADMAP.md` y el código de modelos existente para identificar el contrato real de sustitución. No asumir que existe un cargador GLB funcional ni inventar rutas, formatos o identificadores de recursos.
4. Comparar el esqueleto exportado con la referencia original, incluyendo orden de articulaciones, jerarquía, ejes, escala, pose de reposo y matrices. No asumir que el orden de nodos GLB coincide con los índices del programa.
5. Implementar o adaptar la sustitución visual de forma opcional, manteniendo el modelo original como fallback. Conservar las animaciones originales; evitar aplicar dos veces las transformaciones del esqueleto. No alterar el ejecutable instalado sin respaldo y las verificaciones indicadas arriba.
6. Ejecutar las verificaciones automatizadas pertinentes y solicitar aprobación visual del usuario en el programa con poses reales: reposo, desplazamiento, giros y demás secuencias disponibles. Revisar también texturas, iluminación, profundidad, oclusión y posibles diferencias de escala.
7. Refinar los pesos únicamente si las pruebas reales revelan defectos relevantes. Actualizar `ROADMAP.md` y `src/docs/MODELS.md` cuando se complete cada paso verificable.

Estado: rigging aprobado provisionalmente en Blender; exportación, sincronización, compatibilidad del recurso e integración en el runtime aún no confirmadas. No se han acreditado cambios de código ni compilaciones como parte de esta etapa de preparación del recurso.

### Revisión visual del modelo 10200 — lecciones del 2026-12-27

#### Partir de la versión correcta

- Identificar el archivo instalado, la última copia aceptada y la referencia visual. Comprobar sus rutas y SHA-256 antes de trabajar. Para 10200, el destino local es `data/mods/pe2dd/models/9dfdb95656d65363.glb`. Distinguir las variantes con chaqueta y sin chaqueta.
- Acordar el alcance. Para un cambio de color, conservar la malla, las UV, los materiales y los pesos. Para cambiar el diseño, limitar la edición a las zonas indicadas. Un accesorio colgante puede requerir geometría propia y una zona de textura sin simetría para que el texto sea legible.
- Trabajar en una copia. Si se solicita una vista previa antes de sustituir el archivo, mostrarla y esperar autorización. Respetar las pausas y los pasos que requieran confirmación. Si se usa Blender en segundo plano, indicar dónde queda la copia editable.

#### Diagnosticar antes de retocar

1. Reproducir el defecto en un primer plano. Fijar cámara, pose, escala, luces y gestión de color. Comparar el antes y el después con esos mismos ajustes.
2. Renderizar la textura sin iluminación mediante emisión y hacer otra prueba con un material gris uniforme. Si el defecto aparece en la primera, revisar la imagen y las UV. Si aparece en la segunda, revisar la geometría, las normales y las sombras entre superficies. Comprobar también si contribuyen ambas causas.
3. Localizar las caras afectadas y sus coordenadas UV. Medir el color a ambos lados del borde, en vertical y en horizontal, incluyendo piel o tela vecina. Registrar el espacio de color, el origen de las coordenadas y la resolución. Comparar valores en el mismo espacio.
4. Si una prueba conserva el defecto, detener los ajustes repetidos y revisar la hipótesis. Reducir el brillo de una zona completa puede dejar intacto el contraste que produce una franja. Volver a la copia de referencia antes de probar otra corrección.

#### Casos comprobados

- **Mentón.** En el atlas de 2048 × 1024, con origen superior izquierdo, el canal rojo de la fila 242 pasó de 142 a 206 entre las columnas 130 y 133. La prueba oscurecida conservó un salto de 101 a 146. Las caras 111 y 58 comparten UV y normales en la arista central. La inclinación de la mandíbula acentúa el contraste. La prueba que eliminó la banda en el render reconstruyó el degradado con los tonos vecinos y suavizó los bordes laterales. Revisar las filas 236 a 257 y las columnas 110 a 182 en esa versión del atlas. Volver a localizar la zona si cambia la distribución de UV. El degradado se incorporó al PNG y se comprobó al reabrir el GLB en Blender. Queda pendiente la revisión en el programa.
- **Pelo.** La línea del flequillo desapareció al mostrar la textura sin iluminación. Revisar sombras entre mechones superpuestos y la dirección de las normales. Comparar bajo luz directa y difusa. El sombreado personalizado de Blender puede diferir del programa, que ilumina por vértice y muestrea la textura con filtrado bilineal.
- **Ropa y piel.** Revisar los límites de cada zona antes de aplicar máscaras. Una misma página contiene piel, pelo, prendas y accesorios. Preservar las transparencias y comprobar que el color del cinturón, las botas o el cuello no alcance la piel. Para aumentar el detalle, equilibrar costuras, pliegues y variación de color. El relieve pintado queda fijo en la textura.
- **Proporciones y movimiento.** Comparar el modelo de origen y la copia con la misma cámara y luz. Conservar la silueta al ajustar articulaciones. Revisar hombros, puños, dobladillo, entrepierna y manos en reposo y en movimiento. Medir el estiramiento absoluto y relativo de las aristas. Una arista corta puede duplicarse sin destacar en la medición en centímetros. Comprobar que los vértices coincidentes de una costura tengan pesos compatibles.
- **Accesorios.** Comprobar que la cadena siga los pesos de la superficie que recorre y que la placa quede delante de la ropa al moverse. La grabación del cuerpo permite revisar estas uniones, pero el agarre del arma requiere una pose con el arma visible en el programa.

#### Criterios de entrega

- Reabrir el GLB exportado y revisar el primer plano, el cuerpo completo, el perfil y las poses relevantes. Una vista de estudio puede ocultar defectos que aparecen bajo otra luz. Mostrar la comparación y señalar cualquier borde o intersección que persista.
- Para cambios de textura, comparar el PNG extraído del GLB con el original. Comprobar el alfa y los píxeles fuera de la zona editada. Distinguir diferencias en píxeles transparentes de cambios visibles. Verificar que los datos de geometría, UV, normales, esqueleto y pesos coincidan cuando corresponda.
- Antes de sustituir el archivo autorizado, guardar un respaldo fuera de la carpeta del mod, verificar su SHA-256 y comprobar que el destino sigue siendo la versión revisada. Sustituirlo de forma atómica y comparar el SHA-256 instalado con el de la copia validada.
- Distinguir la vista previa de Blender, la validación del GLB, la instalación local y la prueba en el programa. Confirmar la carga de la clave en `game.log` y revisar el resultado real antes de dar por resuelta una diferencia visual en el programa.

## Toolchain local y compilación reproducible

### Entorno oficial de trabajo

La ruta oficial del repositorio en todos los equipos es:

    ~/Repos/PE2PC-DD-HD

Distribución de responsabilidades:

- Steam Deck: compilación, ejecución y pruebas.
- Mac personal: desarrollo y edición de código.
- Mac del trabajo: desarrollo y edición de código.
- Git: sincronización del código, documentación y scripts.

No se contempla la compilación desde macOS.
El entorno oficial de compilación es SteamOS sobre Linux x86_64.
Excepción: la migración a 64 bits (`PLAN-64bits.md`) incorpora la
compilación nativa en macOS ARM64 a partir de su tarea 1.1. Hasta
entonces rige lo anterior.

### macOS ARM64 · etapas 1.1 y 1.2

Con Xcode y Python 3.12 disponibles, ejecutar `./toolchain/setup.sh` desde la raíz.
La instalación verifica los archivos de `toolchain/manifests/macos-arm64.sha256`
y extrae Rust y LLVM en `toolchain/mac/`. Para otra ubicación mantener
`PE2_TOOLCHAIN_DIR` definido al instalar y al compilar.

Usar `./build.sh --toolchain-check` con `--profile release` (predeterminado)
o `--profile debug`. El destino del M2 es `aarch64-apple-darwin`. Los objetos
de prueba se separan en `src/build/<destino>/<perfil>/` para C y
`src/target/<destino>/<perfil>/` para Rust. Usar `./build.sh --pilot` para enlazar la prueba aislada de C y Rust y ejecutar
cinco veces las comprobaciones de la ventana de memoria y de `TmdSource` con
`main/tmd` convertido. Admite `--profile debug`. El reescritor de direcciones se
usa con `build_game.py --addr32` (ver `src/docs/engine/ABI.md`).
El programa completo sigue sin enlazarse en ARM64.
En la Deck usar `./build.sh --no-install` para recompilar sin instalar.

### Independencia del entorno de compilación

La toolchain reside dentro del repositorio, en `toolchain/`.

No debe depender de directorios externos de trabajo, rutas absolutas,
asistentes de programación ni instalaciones anteriores.

La instalación es local, no requiere sudo y no modifica el sistema
operativo.

### Versiones de referencia

| Componente | Versión |
|---|---|
| Clang | 22.1.8 |
| LLVM | 22.1.8 |
| LLD | 22.1.8 |
| Compiler RT | 22.1.8 |
| GCC | 16.1.1 |
| Rust | 1.100.1 |
| Cargo | 1.100.1 |
| Xwin | 0.10.0 |
| Microsoft CRT | 14.44.17.14 |
| Windows SDK | 10.0.26100 |
| Paquetes SteamOS | 3.9 |
| Target | i686-pc-windows-msvc |

No actualizar estas versiones automáticamente. Cualquier actualización
debe ser intencional y validada mediante una compilación limpia.

### Estructura de la toolchain

    toolchain/
      setup.sh
      setup-linux.sh
      env.sh
      manifests/
        steamos-x86_64.lock
        rustup-linux.sha256
        xwin-linux.sha256
      bin/
      cargo/
      rustup/
      packages/
      sysroot/
      windows-sdk/
      windows-cache/

Los scripts y manifiestos deben versionarse en Git.

Los binarios, SDK, paquetes descargados, instaladores y caches deben
permanecer excluidos mediante .gitignore.

No distribuir el SDK de Windows a través del repositorio.

### Instalación desde cero

Desde la raíz del repositorio:

    ./toolchain/setup.sh

El instalador:

1. Comprueba que el entorno sea Linux x86_64.
2. Descarga los paquetes de compilación.
3. Verifica los hashes SHA-256 de los paquetes.
4. Extrae LLVM y sus dependencias en el sysroot local.
5. Instala Rust, rustfmt, Clippy y el target Windows x86.
6. Descarga y verifica Xwin.
7. Descarga y prepara el CRT y el SDK de Windows.
8. Solicita la aceptación de la licencia cuando corresponde.

La instalación no debe requerir privilegios de administrador.

### Compilación

Desde la raíz del repositorio:

    ./build.sh

Compilar e instalar:

    ./build.sh --install

Comprobar formato y análisis estático:

    ./build.sh --check

Ejecutar pruebas:

    ./build.sh --test

En SteamOS, Cargo ejecuta las pruebas de Windows con Proton 10.0 o Experimental
en un prefijo aislado en `.test-proton`. Para usar otra versión, define
`PROTON_PATH` con la ruta al ejecutable. Se respeta un lanzador personalizado
en `CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUNNER`.

El script build.sh activa automáticamente toolchain/env.sh y ejecuta
src/tools/build.py.

No es necesario configurar manualmente las variables de entorno.

El flujo de compilación permanece:

1. Generación de unidades mediante gen_units.py.
2. Compilación de la biblioteca C mediante build_game.py.
3. Reenlace de símbolos mediante pclink.py.
4. Generación de pe2game.lib.
5. Compilación del ejecutable mediante Cargo.

El ejecutable generado se encuentra en:

    src/target/i686-pc-windows-msvc/release/pe2.exe

No reemplazar el ejecutable instalado sin conservar su respaldo.
Utilizar --install para mantener el procedimiento de respaldo existente.

### Validación de instalaciones alternativas

El instalador permite utilizar una ubicación alternativa mediante
PE2_TOOLCHAIN_DIR.

Ejemplo:

    TEST_DIR="$(mktemp -d "$HOME/pe2pc-toolchain-test.XXXXXX")"
    PE2_TOOLCHAIN_DIR="$TEST_DIR" ./toolchain/setup.sh

Esto permite probar una instalación nueva sin modificar la toolchain
principal.

### Estado de validación al 2026-12-23

- Toolchain original recuperada y copiada al repositorio.
- Tamaño local aproximado: 3.3 GB.
- Compiladores ejecutados correctamente desde la nueva ubicación.
- Target Windows x86 instalado y verificado.
- Exclusiones de Git verificadas.
- Manifiestos de paquetes y hashes recuperados.
- Instalador para Steam Deck creado.
- Instalación alternativa desde cero completada.
- Compilación con la instalación alternativa confirmada por el usuario.
- Activación automática del entorno incorporada a build.sh.
- Compilación desde macOS descartada por decisión del propietario.

### Limitaciones y tareas pendientes

- El instalador de Rustup todavía se obtiene desde su fuente oficial
  sin verificar el hash histórico conservado en el manifiesto.
- Las versiones del SDK y CRT se solicitan explícitamente, pero el
  manifiesto remoto de Microsoft no está congelado.
- Los paquetes de SteamOS dependen de la disponibilidad de sus
  fuentes originales.
- La reproducibilidad binaria exacta no ha sido demostrada.
- Falta verificar el lanzador definitivo mediante una compilación.
- No eliminar la toolchain original ni las instalaciones de prueba
  hasta completar la validación final.

### Reglas de mantenimiento

- No introducir dependencias hacia directorios externos de trabajo.
- No incorporar rutas absolutas específicas de un usuario.
- No versionar compiladores, SDK, caches ni artefactos generados.
- Mantener las versiones y hashes de las dependencias documentados.
- Validar los cambios del instalador mediante una instalación aislada.
- Mantener Steam Deck como entorno oficial de compilación.
- Actualizar esta documentación cuando cambie el procedimiento.

