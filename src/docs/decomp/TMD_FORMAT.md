> Rutas relativas a `src/decomp/`.

# Formato de modelos (TMD)

Flujos de modelos dentro de los paquetes de overlay `.pe2pkg`: el contenedor que une una malla, el flujo de paquetes que describe sus caras y el significado de cada opcode. No es un tipo de chunk: el modelo vive dentro del paquete de sala o actor que lo usa. Ver [`OVERLAYS.md`](OVERLAYS.md) y [`ASSET_FORMATS.md`](ASSET_FORMATS.md) (§9, modelos y animación).

| Área | Código / herramientas |
|------|----------------|
| Recorrido del flujo y switches de opcodes | `src/main/tmd.c` (`_tmdResolveSourceDrawHandlers`, `tmdBuildBufferHalf`) |
| Handlers de la imagen temprana | `src/main/hasm/Tmd_StreamHandlers_Ops.s` |
| Tipos del contenedor | `include/main/tmd_types.h` (`TmdSource`, `TmdObject`) |
| Enlace al objeto | `src/gameplay/model_objects.c` (`modelObjectAttachTmd`), `src/main/task.c` |
| Localizar y extraer flujos | `tools/peassets/model/tmd.py` |

---

## 1. Datos de origen de un modelo

El flujo de caras no basta: los vértices viven fuera. Un registro `TmdSource` une las piezas. El spawn por descriptor pasa `TaskDesc.data.model` a `modelObjectAttachTmdWithBufferFlags`; `modelObjectAttachTmd` también enlaza fuentes prestadas para modelos reflejados.

```text
TmdSource (0x24 bytes; handlersResolved es 0 en disco, pasa a 1 tras el primer uso)
  +0x00  s32     handlersResolved (0 sin resolver, 1 resuelto)
  +0x04  s32     bufferHalfBytes: capacidad en bytes de una mitad del buffer de primitivas
  +0x08  s32     preXformRegionBytes: capacidad de la primera región / offset de la segunda
  +0x0C  s32     part count
  +0x10  u32  -> partVertexCounts: vértices por parte, metadato de solo lectura
  +0x14  u32  -> arreglo de vértices   8 bytes por entrada (forma SVECTOR)
  +0x18  u32  -> arreglo de normales   misma forma
  +0x1C  u32  -> esqueleto            36 bytes por entrada (TmdBone)
  +0x20  u32  -> flujo de caras
```

`tmdBuildBufferHalf` los copia a su espacio de trabajo como `workspace->verts` y `workspace->normals`; los handlers indexan desde ahí.

Cada objeto reserva dos mitades de `bufferHalfBytes`. Los primeros `preXformRegionBytes` bytes de cada mitad guardan primitivas pretransformadas; el resto, primitivas transformadas directamente al dibujar. Son capacidades de buffer, no longitudes serializadas. La mitad debe caber en la caché u16 del objeto y la primera región no puede excederla.

Los objetos toman prestados el registro, la geometría y el flujo. La geometría puede deformarse en sitio y resolver el flujo escribe sus slots de handler. El esqueleto se copia solo al crear. Las fuentes solo de flujo pueden tener geometría y punteros de conteo NULL; un modelo sin normales puede apuntar `normals` al límite del arreglo vacío. Los comandos no deben acceder a geometría ausente.

Un modelo se guarda contiguo con el registro al final, así que los conteos salen de los huecos:

```text
[ esqueleto ][ conteo de vértices por parte ][ vértices ][ normales ][ flujo de caras ][ TmdSource ]
  nverts   = (normals - vertices) / 8
  nnormals = (stream  - normals)  / 8
```

Para encontrar un `TmdSource`: buscar una palabra en `+0x20` igual al inicio de un flujo ya validado, con `+0x14` y `+0x18` dentro del paquete.

---

## 2. Flujo de paquetes

```text
repetido:
  u32 id            opcode; TMD_STREAM_END (0xFFFFFFFF) termina el flujo,
                    0xFFFFFFFE termina un grupo de comandos (ver 2.1)
  u32 handler_slot  se sobrescribe en ejecución
  u32 dims          (count << 16) | stride, stride en palabras
  u32 payload[stride * count]
```

`_tmdResolveSourceDrawHandlers` avanza `(dims >> 16) * (dims & 0xFFFF)` palabras. El producto es simétrico: para **delimitar** un flujo da igual el orden de las mitades, pero para **parsear elementos** no: la mitad alta es el conteo y la baja el stride. Pista en datos reales: una palabra tipo CLUT que se repite cada stride (cada 7 palabras en un paquete `0x78`, no cada 20).

`_tmdResolveSourceDrawHandlers` resuelve cada `id` a un handler y **escribe el puntero en `handler_slot`**, así que un flujo ya ejecutado no coincide con su forma en disco. Decodificar siempre desde el archivo extraído, nunca desde un volcado de RAM.

El resolvedor usa la unión privada `_TmdStreamWord` para ver el almacenamiento `u32` como `dataWord` o `drawHandler`. Solo la segunda palabra de un comando guarda un callback; los terminadores de grupo y de flujo ocupan una palabra de datos.

### 2.1 `0xFFFFFFFE` termina un grupo de comandos

Leerlo como "saltar una palabra y seguir" fusiona todo el esqueleto en un solo marco de coordenadas. `Tmd_DispatchStream` **retorna** al leer `0xFFFFFFFE` (`TMD_STREAM_GROUP_END`) y devuelve a su llamador el puntero al marcador. El marcador ocupa una palabra, sin slot de handler, dimensiones ni payload. El llamador consume esa palabra y avanza el slot de coordenadas aun con un grupo vacío, de modo que marcadores consecutivos conservan las partes vacías:

```text
tmdDrawModelStream(workspace, objectFlags, stream, model):
    remainingParts = model->partCount
    part = model->coords                           # cursor GfxCoord
    loop:
        w = *stream
        if w == TMD_STREAM_END: return              # 0xFFFFFFFF; deja la palabra
        if w != TMD_STREAM_GROUP_END and remainingParts > 0:
            GTE rotation    <- part->workm.m
            GTE light       <- workspace->viewLightRotation * part->workm.m
            GTE translation <- part->workm.t
        stream = Tmd_DispatchStream(workspace, objectFlags, stream)
        stream += 1                                # palabras u32; consume el marcador
        remainingParts -= 1;  part += 1
```

La composición de la matriz de luz usa multiplicación GTE con 12 bits fraccionarios y saturación IR con signo. El llamador aporta la proyección, la matriz de color, el color de fondo y el estado inicializado de paquetes, profundidad y OT. Ni el recorrido de grupos ni su despachador inicializan el `gteFlag` guardado del workspace; todo comando que lea esa palabra la necesita ya cargada. Los grupos vacíos y los posteriores a `partCount` dejan las matrices GTE actuales. No se comprueban los límites de almacenamiento, y los paquetes emitidos y la tabla de ordenamiento deben seguir válidos hasta que la GPU termine de consumirlos.

Los grupos correspondientes a partes del esqueleto se dibujan con su propia matriz de hueso, así que **los vértices solo comparten espacio de coordenadas dentro de una parte**. El arreglo de vértices guarda cada parte en su marco local: en `aya_10200` ambos brazos abarcan `x[-39, 40]`, uno dentro del otro, y dibujar las 19 partes juntas da un amasijo sin piernas ni cabeza.

Consecuencias:

* **El conteo de partes es el de huesos.** `TmdSource.partCount` es el número de entradas del esqueleto, no de grupos del flujo. Los flujos empaquetados tienen `partCount + 1` terminadores de grupo: uno por parte y uno para un grupo final que puede dibujar primitivas pretransformadas sin otra carga de matriz. `aya_10200` tiene 19, el cuerpo del personaje principal 20, `actor_100300` 19. Las partes sin geometría son articulaciones.
* **La pose de reposo viaja en el `TmdSource`.** Las matrices de ejecución viven en `TmdObject.coords`, un arreglo `GfxCoord` de 0x50 bytes cada uno (de ahí el stride 0x50), con `workm` en `+0x24` y su traslación en `+0x38`/`+0x3C`/`+0x40`, tal como las lee el handler. El esqueleto del que se construyen está en disco, en tres campos de `TmdSource`:

  | Campo | Significado |
  |---|---|
  | `partCount` (`+0x0C`) | número de entradas del esqueleto, copiado a `TmdObject.partCount` |
  | `partVertexCounts` (`+0x10`) | `partCount` x u32: vértices que posee cada parte |
  | `skeleton` (`+0x1C`) | `partCount` x `TmdBone` (0x24 bytes): la pose de reposo |

  `TmdBone.local` es un `MATRIX` (rotación 3x3 de reposo, identidad en disco con `4096` = 1.0, y `t[3]` que traslada desde el padre) seguido del `s32` `TmdBone.parentIndex`. Todo índice está en `[0, partCount)`; una raíz nombra su propio índice y se une inicialmente a la coordenada de vista. `tmdCreateModel` copia las matrices a `TmdObject.coords`: la animación cambia la pose en ejecución y el esqueleto de origen no varía.

  `partVertexCounts` describe los grupos de vértices locales a cada parte (352 entradas en total para `aya_10200`, 300 para el cuerpo del personaje principal). No prueba la extensión total del arreglo: las tablas de `actor_110300`, `actor_110800` y una fuente de `actor_311900` suman 357 mientras sus arreglos de vértices tienen 360 entradas. Para longitudes totales de geometría usar los límites de asset ya establecidos; ninguna longitud total está en `TmdSource`.

  Componiéndolos por el padre como hace `actorRenderComposeCoordChain` (`workm.m = parent.workm.m * coord.m`, `workm.t = parent.workm.m * coord.t + parent.workm.t`) se arma el personaje. Para el personaje principal da pelvis en `y = -951`, cabeza en `-1594`, brazos hasta `x = ±211` y pies en `-108` con la raíz en el suelo (`y` hacia abajo).

  La animación actualiza la transformación *local* de cada hueso y conserva los enlaces al padre: `_animationBlendRotation` escribe la rotación en `GfxCoord.coord.m` y marca obsoleta la composición cacheada, salvo que se pida una pose desempaquetada. La codificación 1 también actualiza la traslación local. La reproducción usa esta misma composición con la transformación local animada, y un conjunto de animación lleva exactamente una pista por hueso (`ASSET_FORMATS.md` §9.3.1).

El **grupo de comandos** final no tiene parte de esqueleto: puede llevar primitivas pretransformadas (`op & 0x01`), cuyas coordenadas de pantalla escribieron los pases `0xC8` de las partes anteriores bajo sus propias matrices. Ya están posicionadas, por lo que no pueden dibujarse desde vértices crudos en un único marco.

### 2.2 Rechazo de flujos falsos

`0x0` es un opcode válido con `dims` 0 (sin payload), así que **una racha de ceros de relleno se parsea como cadena de paquetes vacíos** y un escáner la acepta como flujo. Entre los flujos a los que apunta un `TmdSource` ninguno empieza con `0x0` ni `0x4`; entre los candidatos sin referencia, sí 215 de 415. Por eso esos dos opcodes se rechazan como *primer* paquete:

```python
BAD_FIRST_OPCODES = frozenset({0x0, 0x4})
```

Si el resultado más común de un escáner no tiene análogo en el subconjunto de verdad conocida, sospechar del escáner antes de teorizar sobre el formato.

---

## 3. Layout de elementos

### 3.1 Regla general

Un elemento de geometría es una serie de **offsets en bytes** `u16`, dos por palabra: primero vértices y luego normales. El índice en cualquiera de los arreglos es `offset / 8`, ya que ambos usan 8 bytes por entrada. Lo que sigue a las referencias es UV, CLUT, tpage y color.

```text
refs = [v0 .. v(nv-1)] ++ [n0 .. n(nn-1)]     empaquetadas de a dos desde w0
nv   = 4 if opcode & 0x40 else 3              esquinas
nn   = nv if opcode & 0x20 else 1             normales por vértice, o una normal de cara
```

Así `0x38` (triángulo, gouraud) es `w0=(v0,v1) w1=(v2,n0) w2=(n1,n2)`, y `0x78` (cuadrilátero, gouraud) es `w0=(v0,v1) w1=(v2,v3) w2=(n0,n1) w3=(n2,n3)`.

**Validación.** Aplicada a todo modelo con `TmdSource`, comprobando que cada ref esté alineada a 8 y dentro de su arreglo:

| Opcodes | Layout | Elementos | Válidos |
|---|---|---:|---:|
| `0x18` `0x1C` `0x1E` | 3v + 1n | 127 | 100% |
| `0x20` `0x22` `0x30` `0x38` `0x3A` `0x10038` `0x1003A` | 3v + 3n | 5106 | 100% |
| `0x58` | 4v + 1n | 214 | 100% |
| `0x60` `0x62` `0x70` `0x78` `0x7A` `0x10078` | 4v + 4n | 6097 | 100% |
| `0x5C` `0x5E` | 4 refs | 102 | 100% |

`0x5C` / `0x5E` encajan en `4v + 0n` y en `3v + 1n` (consumen las mismas cuatro refs y la comprobación de rango no los distingue); lo decide su handler.

### 3.2 Bits del opcode

Derivados de los dos conjuntos de handlers: los de init en `Tmd_StreamHandlers_Ops.s` (qué palabras leen, a qué arreglo `ws` se suma cada ref, dónde guardan coordenadas de pantalla, qué comandos GTE emiten) y los de dibujo en `src/gameplay/model_objects.c` y `src/gameplay/model_lighting.c` (qué tipo `POLY_*` construyen).

Cada handler carga campos `ws` *distintos* en los mismos registros, así que un nombre de registro no significa nada por sí solo: `tmdDrawStreamGt3` usa `$t6` para el arreglo de vértices; `tmdDrawStreamPrimGt3PreXform` lo usa para la caché de profundidad por vértice.

| Bit | Significado | Cómo se ve |
|---|---|---|
| `0x40` | **cuadrilátero** (4 esquinas) en vez de triángulo | `AVSZ4` en vez de `AVSZ3`; cada handler `AVSZ3` tiene su pareja `AVSZ4` en `+0x40` |
| `0x20` | **gouraud**: una normal por esquina | el handler suma 3-4 refs a `$t5`; sin él, exactamente 1 |
| `0x10` | suma 3 palabras de cola | stride +3 en cada par que difiere solo en este bit |
| `0x08` | **constante en vez de valor por elemento**: una palabra menos | stride -1 en cada par así; `0xC0` lleva una palabra de color de material donde `0xC8` usa RGB neutro `0x00808080` (§3.4) |
| `0x10`+`0x08` | **texturizado**: neto +2 palabras | los XY se guardan a 12 bytes (`POLY_*T*`) en vez de 8; +2 en 7 de 8 pares, con excepción de `0x21`→`0x39` |
| `0x04` | **sin color por vértice**: `POLY_F*` en vez de `POLY_G*`, y sin iluminación en el pase de transformación | `0x18`→`0x1C` es `GT3`→`FT3`, `0x58`→`0x5C` es `GT4`→`FT4`; `0xC0`→`0xC4` quita `NCCS` y deja solo `RTPS` |
| `0x02` | variante ABR / semitransparente | mismo handler y stride que el opcode base |
| `0x01` | **pretransformado**: las refs indexan la caché de `0xC8` | el handler lee coordenadas de pantalla ya en el buffer de primitivas y solo hace culling; las refs son offsets de palabra en `ws->szTable`, así que el índice es `ref / 4` (100% válido en todos los modelos) |
| `0x4000` | **dos primitivas por elemento**: dibujo en capas | §3.2.1 |
| `0x8000` `0x10000` `0x20000` | **rutina de transformación alterna, aportada por el paquete del modelo**: layout sin cambios | §3.2.1 |
| `0x100` | **un color por esquina**: el elemento nombra uno para cada esquina | una palabra más por esquina: +2 en triángulo, +3 en cuadrilátero, nada en una familia que ya no lleva color (§3.2.1) |

`0x38` se lee así: `0x20` gouraud + `0x10`+`0x08` texturizado, sin `0x40`: un triángulo gouraud texturizado (`POLY_GT3`), que es lo que construye el handler.

`0x10` y `0x08` son **bits separados**, no un solo "texturizado": sus efectos de stride (+3 y -1) se componen en el +2 visto con ambos, y cada uno aparece sin el otro (`0x30`, `0x70` llevan solo `0x10`). Ambos producen una primitiva texturizada; lo que cambia es lo que hay antes de las palabras UV: el registro de `0x38` se ilumina desde una constante y sus refs desembocan directo en las palabras de textura, mientras que el de `0x30` lleva un color propio entre ambos, desplazando las palabras de textura una palabra más (§5.1).

`0x20` y `0x04` están relacionados pero son distintos: `0x20` controla cuántas **normales se leen** (entrada de iluminación); `0x04` controla si la primitiva lleva un color o uno por esquina (`POLY_F*` vs `POLY_G*`, la salida).

### 3.2.1 Los bits altos

No son una sola cosa. Comparando los handlers de dibujo de cada par aparecen tres mecanismos:

**`0x4000`: dos primitivas por elemento.** `tmdBuildStreamGt3LayeredBase` (`0x4038`) reserva un par de slots `POLY_GT3` por elemento y usa el mismo inicializador de textura que `tmdBuildStreamGt3` (`0x38`) solo en el segundo slot, la base opaca. Es un dibujo en capas: la misma cara emitida dos veces, como base opaca y como capa semitransparente que el handler de transformación enlaza en la tabla de ordenamiento tras ella. Verificado en los cuatro pares (`0x38`, `0x78`, `0x39`, `0x79`): las primitivas por elemento pasan de 1 a 2 sin mover las posiciones de las palabras UV.

En este camino por defecto, las coordenadas de textura de la capa no salen del elemento. Cada par tiene un handler alterno. Para triángulos de la región de transformación, `tmdBuildBufferHalf` elige `tmdBuildStreamGt3OffsetLayer` en las áreas 15 y 16 de la etapa 2: ambos paquetes copian las palabras de textura del elemento, con desplazamientos independientes de página/CLUT para capa y base. La capa solo activa el bit 5 de ABR tras la reubicación, conservando el bit 6 (modos 1 o 3); no suma los desplazamientos de la base. Los handlers por defecto difieren por región: los de la región de transformación rellenan solo la base y dejan la capa al pase de transformación. El constructor de triángulos pretransformados `tmdBuildStreamGt3PreXformEnvLayer` siembra la página del primer slot con `getTPage(0, GPU_BLEND_ADD, 960, 256)` y su CLUT con `getClut(256, 240)`. Copia las palabras 2..4 a los campos de textura de la base y suma solo los desplazamientos de la base. La proyección aporta el U/V de la capa; su handler de dibujo de entorno reemplaza la página sembrada por una de color directo, dejando el CLUT guardado pero sin uso en ese formato de textura.

`tmdBuildStreamGt4PreXformEnvLayer` hace lo mismo para el par de cuadriláteros (`0x4079`): el primer slot recibe `getTPage(0, GPU_BLEND_ADD, 960, 256)` / `getClut(256, 240)` (`0x3F` / `0x3C10`), y la base opaca recibe las palabras 2..4 con los desplazamientos base del modelo. Su handler de dibujo también reemplaza la página de la capa por una de entorno de color directo. En las áreas 15 y 16 de la etapa 2, `tmdBuildStreamGt4PreXformOffsetLayer` copia esas palabras de textura a ambos slots con desplazamientos independientes de capa y base, activando solo el bit 5 de ABR en la página reubicada de la capa y conservando el bit 6.

**`0x8000` / `0x10000` / `0x20000`: el modelo trae su propia rutina de transformación.** Resuelven a handlers de init en `0x8013xxxx`, dentro del **overlay del paquete de actor**, no de main ni gameplay:

| Opcode | Handler de init | Vive en | Constructor de paquetes |
|---|---|---|---|
| `0x38` | `tmdDrawStreamGt3` | main (hasm) | `tmdBuildStreamGt3` |
| `0x8038` | `D_80136224` | paquete de actor | `tmdBuildStreamGt3` |
| `0x10038` | `D_8013700C` | paquete de actor | `tmdBuildStreamGt3` |
| `0x20038` | `D_801379B4` | paquete de actor | `tmdBuildStreamGt3` |

El constructor de paquetes, y por tanto el layout del elemento, es idéntico al del opcode base. Solo cambia la rutina de transformación/iluminación, aportada por el paquete que se dibuja; por eso estos bits nunca mueven el stride. Qué hacen esas rutinas está fuera de alcance: viven en overlays que el proyecto no divide.

**`0x100`: el elemento nombra un color por esquina.** Las palabras UV se mueven según la familia: +2 palabras para `0x30`→`0x130`, +3 para `0x70`→`0x170`, y +0 para `0x31`→`0x131` y `0x71`→`0x171`. Lo que se desplaza es el color del elemento: una familia que apaga `0x08` lleva su color de material en el elemento, y `0x100` lo convierte en una palabra por esquina en vez de una por elemento. Lo muestran los handlers de la imagen temprana: `tmdDrawStreamPrimGt3CornerColors` carga tres de esas palabras en el registro de color del GTE, una antes del paso de iluminación de cada esquina, y `tmdDrawStreamPrimGt4CornerColors` carga cuatro, guardando cada resultado en el color de la esquina correspondiente del paquete `POLY_GT3`/`POLY_GT4`, que completan en sitio. Las familias que no ganan nada son las pretransformadas (bit `0x01`), cuyos colores escribe el pase `0xC8` en el buffer de primitivas, por lo que sus elementos no llevan ninguno que desplazar.

### 3.3 Cómo se estableció la aridad

Por `AVSZ3` vs `AVSZ4`, corroborado por dónde guarda cada handler las coordenadas de pantalla. Nunca por el comentario de cabecera del hasm, que es incorrecto en ambos sentidos.

| Handler | Stores XY | Primitiva | Aridad |
|---|---|---|---|
| `tmdDrawStreamPrimG3CornerNormals` | `0x8`, `0x10`, `0x18` | `POLY_G3` | triángulo |
| `tmdDrawStreamGt3` | `0x8`, `0x14`, `0x20` | `POLY_GT3` | triángulo |
| `tmdDrawStreamPrimG4CornerNormals` | `0x8`, `0x10`, `0x18`, `0x20` | `POLY_G4` | cuadrilátero |
| `tmdDrawStreamGt4` | `0x8`, `0x14`, `0x20`, `0x2C` | `POLY_GT4` | cuadrilátero |
| `tmdDrawStreamPrimGt4OneNormal` | `0x8`, `0x14`, `0x20`, `0x2C` | `POLY_GT4` | cuadrilátero |

`tmdDrawStreamGt4` escribe la esquina 3 antes de proyectar las esquinas 2, 1, 0. Cuando la esquina 3 es la esquina 0 del elemento anterior, reutiliza esa proyección.

El avance de primitiva de cada handler es exactamente el tamaño de la primitiva:

| Avance | Primitiva | Opcodes |
|---|---|---|
| `0x1C` | `POLY_G3` | `0x00` `0x20` |
| `0x24` | `POLY_G4` | `0x40` `0x60` |
| `0x28` | `POLY_GT3` | `0x18` `0x38` `0x39` `0x130` |
| `0x34` | `POLY_GT4` | `0x58` `0x78` `0x79` `0x170` |

### 3.4 Pase de transformación previo: `0xC0` / `0xC4` / `0xC8`

Estos tres **no llevan geometría**. Son un pase de transformación por vértice que corre antes de los opcodes de dibujo: rellena coordenadas de pantalla y colores del buffer de primitivas y puebla una caché por vértice. `0xC8` es el opcode de mayor volumen en los datos.

Difieren solo en el manejo del color:

| Opcode | Stride | Elemento | Color | GTE |
|---|---|---|---|---|
| `0xC0` | 3 | `w0` refs, `w1` color, `w2` destinos | por elemento, `lwc2 $6, 0x4($a2)` | `RTPS` + `NCCS` |
| `0xC8` | 2 | `w0` refs, `w1` destinos | constante `0x00808080` cargada una vez en `RGB` del GTE | `RTPS` + `NCCS` |
| `0xC4` | - | `w0` refs, `w1` destinos | ninguno | solo `RTPS` |

`0xC0` y `0xC8` usan el mismo algoritmo de proyección, iluminación y dispersión; el bit `0x08` reemplaza la palabra de color por elemento por una constante. Por eso sus palabras de destino ocupan posiciones distintas. Las expansiones escritas a mano son separadas: `0xC0` carga esa palabra de destino antes de cachear la profundidad, y su cola de dispersión decodifica las mitades de la palabra en temporales opuestos a los de `0xC8`.

`0xC4` (`0xC0 | 0x04`) omite la iluminación por completo, en línea con `0x04` como bit "sin color por vértice". `0xC4` nunca aparece en los modelos extraídos.

Layout del elemento, tomando `0xC8`:

```text
w0.low   -> offset en bytes del vértice    índice = offset / 8
w0.high  -> offset en bytes de la normal   índice = offset / 8
w1.low   -> offset de destino del XY de pantalla transformado
w1.high  -> offset de destino del color iluminado
```

Los elementos consecutivos que nombran el mismo vértice omiten la transformación y reutilizan el resultado previo; por eso un vértice aparece en varios elementos con normales distintas (en un modelo de 360 vértices, 514 elementos cubren 180 vértices distintos).

El pase también escribe una **caché de profundidad por vértice** en `ws->szTable`, que fija el divisor `ref / 4` del bit `0x01` desde el código y no por inferencia. `tmdXformStreamVerts` guarda el resultado de `RTPS` en la dirección de byte `(u8*)workspace->szTable + (vertex_byte_offset >> 1)`, equivalente a `&workspace->szTable[vertex_byte_offset >> 3]`, de modo que la caché tiene una palabra por vértice; `tmdDrawStreamPrimGt3PreXform` lee sus refs en `(u8*)workspace->szTable + ref` y las pasa a `SZ1`/`SZ2`/`SZ3`. Al dividir a la mitad el stride de 8 queda 4: una ref pretransformada es `vertex_index * 4` y el slot de caché corresponde uno a uno con un vértice. La comprobación de valor negativo del handler de dibujo (`bltz` sobre la palabra cargada) prueba `TMD_VERTEX_DEPTH_INVALID`. `tmdXformStreamVerts` activa ese bit cuando el bit 31 de FLAG del GTE, `TMD_GTE_ERROR_FLAG`, está activo.

`tmdXformStreamVerts` deja sin cambios los conteos, las palabras GTE guardadas y los cursores de paquetes del workspace. Sus destinos de paquete son relativos al `workspace->preXformWrite` actual, y escribe XY y color incluso si la proyección falla. La reutilización de proyección conserva también las coordenadas de un vértice fallido y su profundidad negativa en caché; el handler de primitiva posterior decide si lo enlaza. El delay slot de la rama del recorrido de elementos también lee la palabra inmediatamente posterior al payload, incluso en un registro con cero elementos, por lo que esa palabra debe ser legible (normalmente el siguiente opcode o marcador de grupo).

Lo que cualquiera de los handlers deja en un destino es el registro de color del GTE, una palabra completa de color de primitiva: el R, G y B que produjo la iluminación, con el byte alto aportado por la fuente de color (la palabra del elemento en `0xC0`, la constante en `0xC8`). El byte con que se dibuja un paquete no es ninguno de esos: el handler que completa un registro pretransformado (`0x39`, `0x79`) corre tras el pase previo y escribe su propio código sobre el de la primera esquina.

El handler de `0xC4` es C decompilado (`tmdXformStreamVertsUnlit` en `src/gameplay/model_lighting.c`). Los pases previos escritos a mano actualizan la profundidad desde una lectura nueva de FLAG (`cfc2` $31, luego `bgez`); este handler prueba la palabra `gteFlag` guardada tal como la dejó el recorrido:

```c
vertexRef = elementHalfwords[0];
if (vertexRef != previousVertexRef) {                                  // la rama de caché
    gte_ldv0((const u8*)workspace->verts + (vertexRef & TMD_STREAM_GEOMETRY_BYTE_OFFSET_MASK));    // arreglo de vértices, alineado a 8 bytes
    gte_rtps();
    gte_stsz(&workspace->gteResult);                        // conserva Z
    if (workspace->gteFlag & TMD_GTE_ERROR_FLAG)
        workspace->gteResult |= TMD_VERTEX_DEPTH_INVALID;   // rechaza usando el FLAG guardado
    workspace->szTable[elementHalfwords[0] >> TMD_STREAM_VERTEX_INDEX_SHIFT] = workspace->gteResult;  // caché[índice de vértice]
}
gte_stsxy(workspace->preXformWrite + elementHalfwords[1]);                    // XY de pantalla a la primitiva
```

De ahí salen tres cosas:

- **La caché es `ws->szTable` indexada por `offset >> 3`** (el índice de vértice), con una palabra cada una. Confirma de forma independiente la lectura del bit `0x01` en §3.2: las refs de esos opcodes son offsets en bytes en este arreglo de palabras, así que el índice de vértice es `ref / 4`.
- **Una entrada de caché negativa marca una proyección rechazada.** Su bit de signo es `TMD_VERTEX_DEPTH_INVALID`; los 16 bits bajos conservan la Z de pantalla del GTE. El pase previo activa el bit al probar `TMD_GTE_ERROR_FLAG` en FLAG, y los handlers `0x01` prueban la entrada con `bltz` y omiten la cara si alguna esquina lo lleva. Para `0xC4`, la decisión usa el FLAG guardado previamente y no el FLAG de hardware de la proyección actual.
- **`idx & 0xFFF8`** enmascara los tres bits bajos antes de usarse, así que llevan flags y no dirección.

**Un exportador puede ignorar los tres.** Posiciones y caras salen de los opcodes de geometría; este pase solo programa el sombreado. Su único uso es el emparejamiento explícito vértice-normal, que de otro modo solo está implícito en los elementos de cara.

## 4. Estructura de opcodes

### 4.1 Dos tablas de despacho

El opcode se resuelve dos veces contra conjuntos de handlers distintos, con trabajos distintos:

| Switch | Handlers | Qué hace |
|---|---|---|
| `_tmdResolveSourceDrawHandlers` | callbacks de dibujo en la imagen temprana, gameplay y el overlay actor403600 | una sola vez mientras `TmdSource.handlersResolved` es cero. Resuelve 61 opcodes soportados, con cinco alternos según ubicación, y **escribe cada callback en la palabra de slot del comando**; no invoca ninguno. Las combinaciones desconocidas resuelven a `tmdSkipStreamRecord`. Las creaciones posteriores reutilizan las elecciones cacheadas. Los callbacks de capa con offset se eligen solo en un área concreta de la etapa 2; los callbacks de actor requieren el overlay actor403600 al dibujar. |
| `tmdBuildBufferHalf` | el overlay cargado, `0x8009xxxx`, decompilado en `src/gameplay/model_objects.c` y `src/gameplay/model_lighting.c` | recorre el flujo al construir las primitivas del modelo y de nuevo cuando cambia su página de textura o CLUT: dispone las primitivas y rellena sus campos **estáticos** (UV, CLUT, tpage). Elige el handler por el opcode del propio registro y salta la palabra de slot, que corresponde leer al pase de dibujo. |

Para los registros gouraud sin textura soportados, la construcción reserva espacio sin inicializar campos del paquete. `modelLightingReserveStreamPrimG3` y `modelLightingReserveStreamPrimG4` solo avanzan sus cursores de primitiva un `POLY_G3` (`sizeof(POLY_G3)`, `0x1C`) y un `POLY_G4` (`sizeof(POLY_G4)`, `0x24`) respectivamente, y avanzan el cursor del flujo por el stride en palabras u32. Un `POLY_G3`/`POLY_G4` sin textura no tiene UV que refrescar; su avance de primitiva confirma el tipo para opcodes cuyo handler no nombra ningún `POLY_*`.

`tmdBuildBufferHalf` confirma además la división de `dims`:

```c
workspace->elemStride = ((u16*)stream)[0];   // stride, se suma al cursor del handler por elemento
workspace->elemCount = ((u16*)stream)[1];   // count, contador del bucle del handler
```

Little-endian: `[0]` es la media palabra baja (stride) y `[1]` la alta (count).

---

## 5. Referencia de opcodes

### 5.1 Familias de dibujo

Cada familia a la que despacha el switch por frame, con la primitiva que construye y de dónde salen sus coordenadas de textura. Algunos cuerpos son de la imagen temprana; el resto está decompilado en `src/gameplay/model_objects.c` y `src/gameplay/model_lighting.c`. La imagen temprana los resuelve por dirección absoluta mediante `configs/USA/sym.main.imports.txt`.

"Refs" es lo que precede a las palabras UV: el bloque de refs (`nv` offsets de vértice y luego `nn` de normal, empaquetados de a dos) más, en las familias que iluminan con el color del propio elemento y no con una constante, una palabra de color después. El bit `0x08` decide cuál: una familia que lo apaga lleva el color y una que lo activa se ilumina desde una constante (§3.2). La columna cuenta esa palabra con las normales, ya que los offsets UV miden el bloque. El bloque es derivado (la primera palabra UV marca su fin) y concuerda con la comprobación de rango al 100% de §3.1.

| Base | Primitiva | Esquinas | Refs | Palabras UV | Opcodes | Elementos |
|---|---|---|---|---|---|---:|
| `0x0` | POLY_G3 | 3 | - | - | `0x0` `0x20` `0x120` `0x4000` `0x4020` `0x4120` | 146169 |
| `0x4` | POLY_F3 | 3 | - | - | `0x4` | 52 |
| `0x5` | POLY_F3 | 3 | 3v (caché) | - | `0x5` | - |
| `0x18` | POLY_GT3 | 3 | 3v + 1n | u0=w2 u1=w3 u2=w4 lo | `0x18` `0x1A` | 128 |
| `0x1C` | POLY_FT3 | 3 | 3v + 1n | u0=w2 u1=w3 u2=w4 lo | `0x1C` `0x1E` | 357 |
| `0x30` | POLY_GT3 | 3 | 3v + 3n, color | u0=w4 u1=w5 u2=w6 lo | `0x30` | 28 |
| `0x31` | POLY_GT3 | 3 | 3v (caché) | u0=w2 u1=w3 u2=w4 lo | `0x31` `0x39` `0x3B` `0x131` `0x8039` | 6395 |
| `0x38` | POLY_GT3 | 3 | 3v + 3n | u0=w3 u1=w4 u2=w5 lo | `0x38` `0x3A` `0x8038` `0x10038` `0x1003A` `0x20038` | 13925 |
| `0x40` | POLY_G4 | 4 | - | - | `0x40` `0x60` `0x160` `0x4040` `0x4060` `0x4160` | 173 |
| `0x44` | POLY_F4 | 4 | - | - | `0x44` | 122 |
| `0x45` | POLY_F4 | 4 | 4v (caché) | - | `0x45` | - |
| `0x58` | POLY_GT4 | 4 | 4v + 1n | u0=w3 u1=w4 u2=w5 lo u3=w5 hi | `0x58` `0x5A` | 407 |
| `0x5C` | POLY_FT4 | 4 | 4v + 0n | u0=w2 u1=w3 u2=w4 lo u3=w4 hi | `0x5C` `0x5E` | 417 |
| `0x70` | POLY_GT4 | 4 | 4v + 4n, color | u0=w5 u1=w6 u2=w7 lo u3=w7 hi | `0x70` | 22 |
| `0x71` | POLY_GT4 | 4 | 4v (caché) | u0=w2 u1=w3 u2=w4 lo u3=w4 hi | `0x71` `0x79` `0x7B` `0x171` `0x8079` | 3566 |
| `0x78` | POLY_GT4 | 4 | 4v + 4n | u0=w4 u1=w5 u2=w6 lo u3=w6 hi | `0x78` `0x7A` `0x8078` `0x10078` `0x20078` | 13103 |
| `0x130` | POLY_GT3 | 3 | 3v + 3n, 3 colores | u0=w6 u1=w7 u2=w8 lo | `0x130` | - |
| `0x156` | POLY_GT4 | 4 | 4v + 8n | u0=w6 u1=w7 u2=w8 lo u3=w8 hi | `0x156` | 16 |
| `0x170` | POLY_GT4 | 4 | 4v + 4n, 4 colores | u0=w8 u1=w9 u2=w10 lo u3=w10 hi | `0x170` | - |
| `0x4038` | POLY_GT3 | 3 | 3v + 3n | u0=w3 u1=w4 u2=w5 lo | `0x4038` | 460 |
| `0x4039` | POLY_GT3 | 3 | 3v (caché) | u0=w2 u1=w3 u2=w4 lo | `0x4039` | 539 |
| `0x4078` | POLY_GT4 | 4 | 4v + 4n | u0=w4 u1=w5 u2=w6 lo u3=w6 hi | `0x4078` | 376 |
| `0x4079` | POLY_GT4 | 4 | 4v (caché) | u0=w2 u1=w3 u2=w4 lo u3=w4 hi | `0x4079` | 117 |

Cada handler copia las palabras UV tal cual a la primitiva y luego sesga los registros de página:

```c
poly->tpage += ws->texturePageOffset; // de TmdObject.texturePageOffset
poly->clut  += ws->encodedClutOffset; // TmdObject.clutRowOffset con signo, escalado por 64
```

Así, los `tpage`/`clut` guardados son **relativos**: el desplazamiento de página de textura del objeto se suma al construir el buffer de primitivas, y el del CLUT es el número de filas con signo del objeto escalado por `1 << TMD_ENCODED_CLUT_ROW_SHIFT` (el campo de fila de una palabra CLUT de GPU, 64 por fila). Un exportador debe aplicar el mismo sesgo para resolver una página real.

`u0` y `u1` se escriben como palabras completas, así que cada una lleva un par `u`,`v` más la media palabra `clut` (en `u0`) o `tpage` (en `u1`), tal como las disponen `POLY_GT3` / `POLY_GT4`. `u2`/`u3` son escrituras de media palabra: solo UV.

### Registros que el pase de construcción salta

`tmdBuildBufferHalf` no tiene entrada para estos opcodes, así que recorre sus elementos sin construir nada. Eso no dice qué dibuja un frame desde el registro: `_tmdResolveSourceDrawHandlers` sí resuelve un handler en él y el recorrido de dibujo (`Tmd_DispatchStream`) lo ejecuta cada frame. Todos dibujan; lo que dibujan es cosa de su handler, y el trabajo es por frame: transformación, culling, archivado del paquete y enlace a la tabla de ordenamiento.

| Opcode | Handler de init | Stride | Elementos | Rol |
|---|---|---:|---:|---|
| `0x21` | `tmdDrawStreamPrimG3PreXform` | 2 | 2 | `POLY_G3` opaco pretransformado: tres offsets u16 en bytes direccionan la caché de profundidad; devanado positivo y profundidades sin `TMD_VERTEX_DEPTH_INVALID` permiten un enlace OT `AVSZ3`. Cada elemento consume 28 bytes de paquete; ignora los flags de mezcla/culling inverso del objeto (§3.4) |
| `0x22` | `tmdDrawStreamPrimG3CornerNormals` | 4 | 8 | `POLY_G3` iluminado por esquina; la palabra RGB/código del elemento aporta la mezcla, y el dibujo consume un slot de paquete por elemento pese a la construcción omitida |
| `0x61` | `tmdDrawStreamPrimG4PreXform` | - | - | `POLY_G4` opaco pretransformado: cuatro offsets u16 en bytes direccionan la caché de profundidad. La orientación requiere `NCLIP(0,1,2) > 0` o `NCLIP(1,2,3) < 0`; las cuatro profundidades deben carecer de `TMD_VERTEX_DEPTH_INVALID` para un enlace OT `AVSZ4`. Cada elemento consume 36 bytes de paquete; ignora los flags de mezcla/culling inverso del objeto (§3.2) |
| `0x62` | `tmdDrawStreamPrimG4CornerNormals` | 5 | 26 | `POLY_G4` iluminado por esquina: cuatro offsets u16 de vértice, cuatro de normal y una palabra RGB/código; comparte el cuerpo de dibujo de `0x60`. El byte de comando del material aporta la mezcla. El dibujo consume 36 bytes de paquete por elemento pese a la construcción omitida, incluidos los cuadriláteros rechazados |
| `0xC0` | `tmdXformStreamVertsElemColor` | 3 | 6 | pase previo de transformación + iluminación, color por elemento (§3.4) |
| `0xC4` | `tmdXformStreamVertsUnlit` | - | - | el pase `0xC8` sin iluminación; no aparece en los datos (§3.4) |
| `0xC8` | `tmdXformStreamVerts` | 2 | 30262 | pase previo de transformación + iluminación (§3.4) |
| `0x121` | `tmdDrawStreamPrimG3PreXform` | - | - | resuelve al mismo handler opaco de `0x21`: ambos conservan el RGB de esquina ya escrito por el pase de vértices y leen solo los tres offsets de la caché de profundidad |
| `0x122` | `tmdDrawStreamPrimG3CornerColorsSemiTrans` | - | - | tres referencias de vértice y tres de normal en bytes, luego tres palabras RGB/código por esquina; ilumina un G3 semitransparente de forma independiente por esquina. La construcción lo salta, pero el dibujo consume un slot de paquete por elemento |
| `0x161` | `tmdDrawStreamPrimG4PreXform` | - | - | resuelve al mismo handler opaco de `0x61`: ambos conservan el RGB de esquina ya escrito por el pase de proyección y leen solo los cuatro offsets de la caché de profundidad |
| `0x162` | `tmdDrawStreamPrimG4CornerColorsSemiTrans` | - | - | el registro del cuadrilátero `0x60` con el bit de color por esquina, en su forma semitransparente: un vértice, una normal y un color por esquina, de modo que cada esquina se ilumina desde el par que nombra; leído del handler, nunca visto en los datos |
| `0x40C8` | `tmdXformStreamVertsEnvLayer` | 2 | 1568 | referencias de vértice/normal más destinos en bytes de los grupos de color de capa/base; proyecta ambas esquinas, cachea profundidad, ilumina ambas y aporta UV de entorno y un marcador temporal de página 0/1. El área 16 de la etapa 2 resuelve al pase previo con offset de capa |
| `0x200C8` | `D_801386EC` | 2 | 607 | `0xC8` con otro camino de sombreado |

---

## 6. Pendiente por conocer

- **Qué hacen las rutinas de transformación por paquete.** `0x8000` / `0x10000` / `0x20000` delegan la transformación en una rutina dentro del paquete de actor (§3.2.1). El layout del elemento no cambia y la geometría se decodifica igual, pero el sombreado que aplican no puede leerse sin dividir los overlays de actor.
- **Registros de las familias desplazadas.** `0x100` suma los colores por esquina del elemento (§3.2.1), pero solo un opcode que lo lleva (`0x156`) aparece en los modelos extraídos, con 16 elementos. Los layouts de `0x130` y `0x170` se leyeron solo de los handlers, así que sus colores por esquina no se han visto en datos. Las formas desplazadas de la familia sin textura de normales por esquina (`0x120`, `0x160`, `0x162`) se leyeron igual, y ninguna aparece en los modelos extraídos.
- **Importación.** Reescribir un flujo requiere el `handler_slot` tal como está en disco (no el puntero de ejecución) y deshacer el sesgo de tpage/clut (§5.1).

### Dónde están los modelos

El manifiesto de overlays declara cada modelo con su registro `TmdSource` (764 en 225 paquetes), y `configs/USA/resident.toml` los cinco de gameplay (`bullet_casing`, `rifle_casing`, `p229_casing`, `shotgun_shell_casing`, `thrown_model_91`). El build comprueba que cada registro decodifica y que su objeto de modelo es exactamente los arreglos y el flujo a los que apunta.

Un registro puede apuntar a un flujo que abre con una o más palabras `TMD_STREAM_GROUP_END` (`0xFFFFFFFE`), que cierran grupos vacíos (`_tmdResolveSourceDrawHandlers` las salta), así que el primer paquete puede quedar más allá de la dirección que declara el registro: la malla del cuerpo del personaje principal declara `0x15D4` y su primer paquete está en `0x15D8`. Los modelos sin normales (`norms == stream`), como los objetos de forma plana y la geometría de 10 paquetes `mappic`, se declaran como cualquier otro. Todo paquete `mappic` son solo esos modelos, cada uno seguido de su registro.

---

## 7. Herramientas y notas para un exportador

`tools/peassets/model/codec.py` decodifica todos los modelos y los recodifica byte a byte; `python3 tools/peassets/model preview <familia>` los escribe como USD, y el visor y el mapa de assets los dibujan desde ahí. Notas que producen salidas plausibles pero erróneas si se ignoran:

**El pase previo de transformación no es geometría, pero sus consumidores sí.** Omitir `0xC0`/`0xC4`/`0xC8` es correcto (§3.4), pero los opcodes con el bit `0x01` no deben omitirse: indexan la caché de sombreado, que es `ws->szTable[offset >> 3]`, una palabra por *vértice*. Sus refs son offsets de palabra en un arreglo indexado por vértice, así que el índice es `ref / 4` y no `ref / 8`. Leerlos como refs normales pierde en silencio cerca de un tercio de las caras de un personaje (270 de 398 en el cuerpo del personaje principal). Se confirma así: con `/4` ese cuerpo decodifica a 398 caras, 0 rechazadas y toda arista compartida por exactamente dos caras; con `/8` son 279 caras, 119 rechazadas y solo 71% de aristas compartidas.

**Los cuadriláteros de PlayStation van en orden Z.** `v0 v1` arriba, `v2 v3` abajo, así que el devanado del polígono es `v0 v1 v3 v2`. Emitirlos en orden de índice referencia los cuatro vértices correctos pero cada cuadrilátero queda en "moño" y las caras vecinas dejan de compartir aristas. Una malla cerrada cumple `E = V + F - 2`.

**El backface culling es `NCLIP`, no una prueba de normal.** `tmdDrawStreamGt3` pasa los puntos proyectados por `NCLIP` (`0x4B400006`) y descarta la primitiva cuando `MAC0 <= 0` (`mfc2 $t0, $24` y luego `blez`). Nunca consulta una normal para decidir visibilidad. Las normales guardadas son entrada de `NCCT`, o sea iluminación: son normales de sombreado, no necesariamente la normal geométrica de la cara, y filtrar por ellas elimina superficie real.

El recorrido está dispuesto dos veces y un bit de los `flags` del objeto elige entre las copias: la segunda descarta con `MAC0 >= 0`. Un modelo que el espejo de sala dibuja como reflejo lo pide, porque la transformación de espejo invierte las caras. Un renderizador fuera de línea necesita ambos: `MAC0 = x0(y1-y2) + x1(y2-y0) + x2(y0-y1)` sobre los puntos *proyectados* para visibilidad, y la normal guardada para sombreado.

**El devanado es horario, así que tampoco orienta una cara por sí solo.** Medido contra el arreglo de normales en las coordenadas crudas del archivo, `cross(v1-v0, v2-v0)` apunta *opuesto* a la normal del propio elemento en 97-100% de las caras (363/368, 263/270, 271/274 y 45/45 en cuatro modelos). Hay que tomar la normal de la ref de normal. Los opcodes pretransformados gastan sus palabras finales en índices de caché y no en refs de normal; esas caras (cerca de una cuarta parte de un personaje) recurren al devanado.

Negar Y para pasar del espacio Y-abajo de PlayStation a un visor Y-arriba es una *reflexión* que invierte el sentido, así que en espacio Y-arriba la normal derivada del devanado coincide con la normal guardada (también invertida) y pueden mezclarse. **No** toca Z: `SZ3` crece con la distancia en el hardware, así que +Z sigue *alejándose* del observador y un orden de pintor dibuja primero la profundidad descendente.

| Herramienta | Rol |
|---|---|
| `tools/peassets/model/tmd.py` | recorre y delimita flujos, resuelve cada uno a su `TmdSource`, los extrae a `raw/tmd/*.tmd` |
| `tools/peassets/pkg_anim.py` | el lado de animación; ver `ASSET_FORMATS.md` §9.2 |

Cuando se halla un `TmdSource`, la entrada del mapa del store trae lo que un exportador necesita para leer la malla:

```json
{
  "model_source":  "pe2pkg_0.pe2pkg",
  "model_offset":  "0x0019C",
  "model_ops":     ["0x38", "0x78"],
  "source_offset": "0x00420",
  "verts_offset":  "0x0002C",
  "norms_offset":  "0x000E4",
  "vertex_count":  23,
  "normal_count":  23
}
```

Los conteos salen de los huecos entre los tres punteros (§1); no están declarados en ningún sitio.

## 8. Documentos relacionados

- [`ASSET_FORMATS.md`](ASSET_FORMATS.md): tipos de chunk, imágenes, CLUT, layout del store y formato de animación (§9).
- [`OVERLAYS.md`](OVERLAYS.md): qué paquete carga dónde y qué contiene cada slot de RAM.
- [`STREAM_FORMATS.md`](STREAM_FORMATS.md): audio de CD y películas.
