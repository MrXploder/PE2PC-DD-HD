> Rutas relativas a `src/decomp/`.

# Codificadores LZSS

Codificadores del flujo LZSS del disco. El formato del flujo y la descompresión
están en [`ASSET_FORMATS.md`](ASSET_FORMATS.md) (sección 4) y en
`tools/peassets/lzss.py`. Este documento cubre solo la compresión.

No se conoce un segundo dialecto LZSS en el disco. La compresión original se
hizo fuera del ejecutable, así que los flujos del disco no se reproducen
necesariamente byte a byte; todo flujo generado aquí es válido para el
descompresor.

## Módulos

| Módulo | Función |
|---|---|
| `lzss.encode_lzss` | Codificador de producción (usado por `pack.py` e `image_codec.py`). Siempre compatible con el descompresor. Por defecto: voraz, coincidencia más reciente en empates. Con `kind="clut"` delega en `lzss_clut.encode_clut` |
| `lzss_clut.encode_clut` | Codificador de CLUT (`*.pe2clut`), política Okumura "last-at-max" |
| `lzss_bst.PersistentBST` | Árbol binario persistente por primer byte, usado por `encode_clut` |
| `lzss_cascading.encode_lzss` | Experimento congelado para paquetes (`*.pe2pkg`): reglas puntuales (`R###`, force-lit, not_max). No ampliar; no borrar |

Descompresores en tiempo de ejecución (mismo flujo, distinta E/S):

| Rutina | Uso | Diferencia |
|---|---|---|
| `fsDecompressStream` | paquetes de sala y tiras de imagen | reanudable, alimentada por sectores |
| `fsDecompressImagePayload` | cargas de imagen y CLUT | no reanudable, en memoria |

## Codificador de producción

`lzss.encode_lzss` cumple siempre `decode_lzss(encode_lzss(data)) == data`.

- Política por defecto: coincidencia más larga en los últimos 256 bytes escritos; en empate de longitud, la más reciente; se omiten los inicios de coincidencia no codificables (índice de anillo `0xFF`).
- CLUT (`kind="clut"`): `lzss_clut.encode_clut`.

## Codificador de CLUT

Política Okumura para `*.pe2clut`:

1. Coincidencia más larga en los últimos 256 bytes.
2. Literal forzado en el índice de escritura del anillo `0xFF`.
3. Literal forzado si el único candidato de longitud máxima tiene edad >= 242, o si `best==2` y edad >= 240.
4. En empate de longitud máxima: el último nodo del camino de búsqueda del árbol persistente (last-at-max) si es candidato máximo; si no, el más reciente.
5. Se prefiere el más reciente sobre last-at-max en formas donde el original nunca usó last-at-max (más reciente es literal; `M17+12`; `T2` frente a literal antiguo; `M17+16@1` final; edad del árbol >= 256, o >= 248 con `nc==2`).

Detalles del árbol (`PersistentBST`): se conserva durante toda la codificación (se inserta cada byte escrito y se borra `pos-256`); el nodo se reemplaza ante un empate de F bytes (`InsertNode` clásico); el anillo se inicializa a cero en `[-256, -1]`.

Resultados medidos (flujos únicos, 420 en total): 383/420 idénticos bit a bit. Los 37 restantes dependen de reglas que no se han podido derivar (coincidencias fuera del camino del árbol, literales forzados no explicados, `not_max`).

## Paquetes

Los paquetes comparten el núcleo del árbol, pero tienen una segunda política observada: `not_max` (coincidencia más corta que la voraz), literales forzados y candidatos antiguos fuera del camino de búsqueda. Con `lzss_cascading` (<= 4 KB) son idénticos 46/74 paquetes y 476/674 CLUT; son las líneas base a no bajar al tocar `lzss_cascading.py`.

Una regla que mejora la coincidencia en el camino del original puede empeorar la codificación completa: cambiar una elección a mitad de flujo altera las posiciones de los tokens siguientes. Toda regla nueva se valida con la identidad del flujo completo.

## Herramientas

| Script | Función |
|---|---|
| `tools/peassets/lzss_roundtrip_report.py` | Ida y vuelta del codificador de producción y registro del diseño de sectores (`--log layout_diff.log`) |
| `tools/peassets/lzss_identity_report.py` | Puntuaciones de identidad bit a bit del experimento congelado |
| `tools/peassets/lzss.py` | Decodificación, recorte, empaquetado y codificación de producción |
| `tools/peassets/lzss_clut.py` | Codificador de CLUT |
| `tools/peassets/lzss_bst.py` | Árbol persistente |
| `tools/peassets/lzss_cascading.py` | Experimento de paquetes |
