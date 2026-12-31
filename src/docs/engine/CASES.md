# Registros comparables

Un archivo JSON Lines UTF-8 por caso. Ejemplo completo de la versión 1.

```jsonl
{"type":"case","version":1,"name":"inicio","revision":"a","architecture":"i686","config":{},"seed":0,"inputs":[]}
{"type":"event","seq":1,"name":"carga","data":{}}
{"type":"state","seq":2,"name":"memoria","fields":{"address":"0x80001000","value":7}}
{"type":"end","count":2,"status":"ok"}
```

Numerar eventos y estados desde 1 en orden lógico. El recuento incluye ambos. Para `fail` y `skipped` incluir `reason`. Registrar campos explícitos y direcciones originales de ocho dígitos hexadecimales. Excluir relleno, punteros del proceso y horas absolutas. Se rechazan cadenas con más de ocho dígitos hexadecimales tras `0x`. Guardar duraciones en `<caso>.timing.jsonl` con el mismo `seq`.

Ejecutar `python3 src/tools/compare_cases.py a.jsonl b.jsonl`. Se omiten revisión, arquitectura y claves que empiezan por `_`. El orden de las listas importa. Los dos archivos deben estar completos y compartir cabecera comparable.

- 0 si coinciden, incluso si ambos registran el mismo fallo.
- 1 ante la primera diferencia de contenido, orden o cantidad.
- 2 ante condiciones distintas, JSON inválido, cierre ausente o recuento incorrecto.
- 3 si un caso quedó pendiente.

Para revisar una reproducción individual usar `python3 src/tools/compare_cases.py --replay game.log` con un registro por ejecución. Se exige `done at update` y se informa el primer `out of step`. Las diferencias de intervalos entre actualizaciones se omiten. El código de salida del programa no interviene.
