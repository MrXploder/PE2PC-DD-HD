# Registros de uso de assets

Un archivo por overlay: cómo usa el código cada asset que posee el overlay y cada
asset de sus ancestros que su código usa. Leídos de las fuentes; cada línea
`established` lleva la ubicación del código que lo demuestra.

Ocho campos separados por tabulador:

    asset  part  user  how  when  evidence  status  note

`status` es `established` u `open`; una línea `open` indica en `note` qué falta.
Las líneas que empiezan con `#` son observaciones sobre el overlay completo.
`tools/peassets/asset_map.py` las lee y las muestra junto a cada asset y overlay.

El número de línea de `evidence` corresponde a la fecha del barrido (2026-10-09);
las fuentes siguen cambiando, así que la referencia estable es la función o el
símbolo que nombra la línea. Un uso es `established` cuando se demuestran el
mecanismo y su alcance; un mecanismo sin camino hallado hasta él es `open`, con
lo comprobado; un uso que el código excluye es `established` con "not reached" en
`when`.
