# Transiciones de fondos en cortes de cámara

Ensayos descartados para evitar que el fondo original aparezca un instante antes del remasterizado en los cortes de cámara a escala 8×, y mediciones de los tirones en escenas que mezclan fondos, máscaras y películas. Leer antes de tocar cachés, precarga o tiempos de presentación.

## Referencia

- Máscaras dinámicas bajo demanda: `BUDGET` de 192 MiB en `crates/pe2-host/src/mods/dynamic_masks.rs`.
- Fondos: `BACKGROUNDS_BUDGET` de 320 MiB en `crates/pe2-host/src/mods/backgrounds.rs`.
- Caché GPU común: `PICTURES_KEPT` = 24 imágenes en `crates/pe2-host/src/runtime/gpu/hw.rs`.
- Escalado de películas en GPU.
- El ejecutable es PE32 large-address-aware: el límite es el espacio de direcciones del proceso de 32 bits, no la RAM física.

## Ensayos descartados

| Ensayo | Cambios | Resultado |
|---|---|---|
| 1 | Precarga de cuatro vistas, prioridad de máscaras, espera de preparación y retención del último fotograma de hasta 750 ms. | Congelaciones al cambiar de cámara. |
| 2 | Sin esperas; dos vistas especulativas. | Vuelve el comportamiento inicial con un parpadeo breve al reemplazar el fondo. |
| 3 | Fondos 640 MiB, máscaras 320 MiB, hasta 16 vistas, cuatro grupos de máscaras en cola, un trabajador de PNG más, 32 imágenes GPU recientes y ocho preparadas, transferencia anticipada. | Sin parpadeo, pero más tirones al cambiar de zona, sobre todo con fondos y vídeos simultáneos. |
| 4 | Caché GPU propia para vídeos (12 imágenes, 128 MiB), un fotograma de distancia máxima en películas de textura, espera de 8 ms, precarga del inicio de los bucles, máscaras especulativas aplazadas y PNG espaciados durante el vídeo. | Tirones intensos. |

Todos se revirtieron al comportamiento original.

## Mediciones

- **Sala de la fuente** (cuatro películas `5169ca16f7b2d7a3`, `1452228c58b97eab`, `7f4d6b2ae3e19239`, `f6864130b1373999`): 1413 de 1420 fotogramas exactos; algunos saltos (175→66, 239→211) y reinicios (1→304). YUV→RGBA: mediana 3 ms, máximo 21 ms. Cambio de archivo a primer envío: 16–45 ms. El LRU GPU común expulsaba fondos al acumular fotogramas de vídeo (retransferencias de 2,2–3,0 ms), sin demostrar que causara los peores tirones.
- **Escalera mecánica** (`7ee4be912a9dd6e8`, `bc1a91346567e226`): 199 de 199 fotogramas exactos; flujo consecutivo con mediana 67 ms y máximo 73 ms. En el segundo vídeo el fotograma 1 estaba decodificado a los 20 ms, pero el primer envío visible llegó a los 252 ms (fotograma 4). La espera está en la presentación nativa y no se aisló. La alternancia de búferes no es un congelamiento de pantalla.
- Al entrar en `stage1/1001` coinciden ocho precargas de fondo y 30 máscaras (240 MiB) durante unos cuatro segundos; alrededor del segundo vídeo llegaron 269 de 300 notificaciones de ventana, 22 tarde, con una separación máxima de 62,3 ms. Coincidencia temporal, no causa probada.
- La búsqueda en frío del fotograma 127 de `7ee4be912a9dd6e8` tardó 1998 ms aunque el flujo consecutivo era estable.
- Los fondos a 1280×960 que quedan en la colección no explican los tirones; no tocar la colección por eso.

## Qué evitar

- Subir a la vez presupuestos, trabajadores de precarga, colas y esperas: pasan las comprobaciones técnicas y empeoran el resultado visual.
- Bloquear la presentación de una cámara mientras termina de cargar una imagen o una máscara.
- Usar la velocidad de conversión de píxeles como medida de la latencia completa (decodificación, acceso aleatorio, programación de la escena).
- Retocar el temporizador de transición original de una escena sin medir antes la causa de la demora.
- Tomar `--dynamic-masks-check` (identidad y reutilización de máscaras) como medida del tiempo real de cada fotograma.

## Forma de probar

Un cambio pequeño, medible y reversible a la vez. Conservar el `pe2.exe` de referencia con su SHA-256, recorrer el mismo trayecto con ambos ejecutables y comparar. La validación es visual, ejecutando el programa.

## Ambiente de la calle diurna · 29 de diciembre

La fase 6 se habilita solo para el fondo `stage2/201/file2_1` (identificador `32197109caabb05f`) en la presentación por GPU, fuera de películas. Para desactivarla arrancar con `PE2_WEATHER=0`. El modelo y los archivos del fondo no cambian.

La textura limpia se comparte con el presentador mediante una vista de GPU. Esta referencia puede retener una textura de 18,75 MiB a escala 8 incluso si sale de la caché. El reloj del presentador mantiene el movimiento al estar el modelo inmóvil. En `street.wgsl` se comparan los colores del fotograma y del fondo antes de aplicar los efectos. Una diferencia suficiente protege elementos superpuestos. Es una aproximación y puede fallar en píxeles de color similar. Las máscaras se calibraron en coordenadas de 960 × 720 para el encuadre restaurado. El movimiento se incluye en la captura del fotograma final.

La versión simplificada conserva el movimiento del cielo y partículas sueltas de polvo. Se retiraron las sombras de nubes, el movimiento de arbustos, la reverberación del asfalto y las bandas de polvo. La prueba comprueba que la carretera, el arbusto junto al porche y la fachada permanezcan fijos y que menos del 2 % de la muestra de arena cambie entre dos instantes.

La prueba de Vulkan sin ventana admite `PE2_TEST_WEATHER` con la ruta del PNG restaurado y, de forma opcional, `PE2_WEATHER_PREVIEW` como salida RGBA de 144 fotogramas de 960 × 720 a 24 fps. La vista previa usa el fondo limpio y omite el modelo y el tratamiento de pantalla.

## Captura final · 30 de diciembre

F9, informes visuales y capturas automáticas solicitan el siguiente fotograma presentado. El PNG contiene el área de dibujo de la ventana, incluidas las bandas, el escalado, la interfaz, los filtros y el ambiente. No incluye elementos externos del compositor. La lectura usa la superficie final si admite `COPY_SRC`. Si no, se repite el mismo pase con los mismos parámetros, reloj y formato en una textura auxiliar solo cuando haya una solicitud. La espera y la codificación se realizan fuera del hilo de la ventana.

La prueba sin ventana compara el PNG decodificado con la lectura independiente del destino renderizado en Vulkan. También se prueban canales BGRA y RGBA y relleno de filas.
