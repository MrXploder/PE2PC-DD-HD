# Parches a maspsx

Correcciones que el build necesita en `tools/maspsx`. `ninja_config.py` las
reaplica en cada ejecución, así que un árbol parcheado es el estado esperado.
Se aplican en este orden sobre el commit `4ffa8b5` de maspsx:

| Parche | Aplicado por |
|---|---|
| `maspsx-lo-load-nop.patch` | `_ensure_maspsx_patch` |
| `maspsx-bss-layout.patch` | `_ensure_maspsx_bss_layout_patch` |
| `maspsx-bss-local.patch` | `_ensure_maspsx_bss_local_patch` |

Cada función busca una línea de su parche en `maspsx/__init__.py` y lo aplica
solo si falta. Los dos archivos fuente de maspsx son entrada de todo paso de
ensamblado, por lo que cambiar un parche reensambla todo. Con los parches, falla
una prueba propia de maspsx, `test_lcomm_alignment_none`: espera todo símbolo
`.lcomm` global, lo que `maspsx-bss-local.patch` deshace.

maspsx sustituye a ASPSX 2.77 (el ensamblador de Psy-Q): reescribe la salida del
compilador para que GNU `as` produzca lo que produciría ASPSX. Cada parche
cierra una diferencia entre ambos, observada en las herramientas reales
(ASPSX 2.77 de Psy-Q 4.3; PSYLINK 4.4 y 4.5, que se comportan igual aquí).

## `maspsx-lo-load-nop.patch`

Trata una carga escrita con `%lo()` explícito, `lw $2,%lo(sym)($3)`, como la
instrucción única que es, de modo que se conserva el nop de load-delay previo
cuando la instrucción anterior cargó el registro base. maspsx supone que tal
carga se expande vía `$at`, como `lw $2,sym($3)`, y descarta el nop; ya hacía
la distinción para almacenamientos.

ASPSX 2.77 ensambla

```
lw  $3,0($5)
lw  $2,%lo(sym)($3)
```

como `8CA30000 00000000 8C620000` (inserta el nop y emite la segunda carga en una
palabra). La misma carga escrita `lw $2,sym($3)` sale como
`3C010000 00230821 8C220000`, la forma de tres instrucciones vía `$at`.

## `maspsx-bss-layout.patch`

Alinea las variables `.comm` de un objeto como lo hace PSYLINK: a 2 desde dos
bytes, a 4 desde cuatro y a 8 desde ocho.

El compilador entrega `.lcomm` y `.comm` con tamaño y sin alineación, así que
dónde cae cada variable lo deciden dos programas. ASPSX coloca las `.lcomm` al
inicio del `.bss` del objeto, y maspsx hace lo mismo. De una `.comm` ASPSX solo
anota nombre y tamaño y la coloca el linker: PSYLINK las pone tras el `.bss`
propio del objeto, con la alineación indicada. maspsx las alineaba como `.lcomm`,
hasta 16.

El compilador emite `.lcomm` y `.comm` en el orden dado, mientras ASPSX pone
primero las `.lcomm`. Por eso en las fuentes toda variable `static` de BSS se
declara antes que las no `static` del archivo.

PSYLINK ordena las `.comm` de un objeto por un hash de sus nombres, no por el
orden en que el objeto las registra. Los nombres originales no se conocen, así
que las fuentes fijan ese orden declarando esas variables por dirección.

Comportamiento observado:

- `.bss`: el objeto de ASPSX 2.77 declara `.bss` con alineación 8, y PSYLINK inicia el `.bss` de cada objeto en múltiplo de 8.
- `.lcomm` (ASPSX 2.77): una `.lcomm` de N bytes tras una de un byte cae en el offset 1 para N = 1, 2 para N = 2, 4 para N = 3 y 4, 8 para N = 5 a 8, y 16 para todo N de 9 a 100 probado.
- `.comm` (PSYLINK 4.4): una `.comm` de N bytes tras un byte del `.bss` del propio objeto cae 1 byte dentro para N = 1, 2 para N = 2 y 3, 4 para N = 4 a 7, y 8 para todo N de 8 a 100 probado: nunca 16.
- Ubicación: con dos objetos enlazados, PSYLINK 4.4 y 4.5 ponen las `.comm` de cada objeto tras su bloque `.lcomm` y antes del siguiente objeto. Una `.comm` que nombran ambos objetos va con el primero. PSYLINK 4.1 las reúne todas tras todo el `.bss`; el parche sigue el comportamiento de 4.4.
- Orden: PSYLINK 4.4, 4.5 y 4.6 colocan las `.comm` en el mismo orden, el de las variables del programa. Regla (código de PSYLINK 4.5):
  - su tabla de símbolos calcula el hash de un nombre como su longitud más la suma de sus bytes, módulo 512 (con `/c`, como aquí, se usan los bytes tal cual; si no, pasan antes por una tabla de traducción);
  - un nombre nuevo en el enlace se añade al frente de la cadena de su bucket;
  - las `.comm` se toman recorriendo los buckets de 0 a 511 y cada cadena de adelante hacia atrás, alineada cada una a 1, 2, 4 u 8 según su tamaño.

  Dentro de un objeto salen por hash ascendente y, de dos en el mismo bucket, sale primero la que el enlace vio después. Ejemplos: `cdrom` va de `Stframe_no` (24) a `StRingSize` (508), con `StRingBase` antes de `StRingAddr` en 476; `waitrc2` es `_startTime` (38), `_waitTime` (428); `free3` es `_r_bp` (7), `_r_freep` (330), `_r_p` (420).

Lo que esto excluye en las fuentes: una `static` tras una no `static` del mismo
objeto, o una `static` de nueve bytes o más en un offset que no sea múltiplo de
16, es un diseño que las herramientas reales no pueden producir y no coincide
con ellas.

## `maspsx-bss-local.patch`

Marca un símbolo `.bss` como global solo si viene de `.comm`; uno de `.lcomm`
(una `static` de C) queda local. maspsx marca todo `.bss` como global, y dos
archivos fuente de un mismo overlay con una `static` del mismo nombre definirían
el mismo global dos veces:

```
actor_210600_contacts.c.o: multiple definition of `ActorContact_ScratchPosition';
actor_210600.c.o: first defined here
```

En el objeto que escribe ASPSX 2.77, cada símbolo `.lcomm` es un registro de
símbolo local y cada `.comm` uno global.
