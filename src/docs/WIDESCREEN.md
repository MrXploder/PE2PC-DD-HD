# Soporte panorámico 16:9 en PE2DD

**Fecha:** 20 de diciembre de 2026.
**Estado:** investigación de código; prototipo pendiente.

## Objetivo

Campo de visión panorámico real de 16:9, manteniendo proporciones de los modelos, perspectiva vertical y correspondencia entre geometría, fondos y máscaras. Esta nota cubre motor, jugabilidad y renderizado; ampliar los fondos como arte es trabajo aparte.

## Hallazgos

| Sistema | Hallazgo | Referencia |
|---|---|---|
| Colisiones | Cuadrículas de habitación, planos, esferas y cápsulas en unidades 3D. La cuadrícula recupera X/Z del espacio de la habitación. | [world_collision.c](../decomp/src/gameplay/world_collision.c), [object_lists.c](../decomp/src/gameplay/object_lists.c), `worldCollisionViewToCell` |
| Movimiento del personaje jugable | Velocidad horizontal a partir del eje local normalizado del modelo, el sentido y el divisor de velocidad, en unidades del programa por tick. | [player_actor.c](../decomp/src/gameplay/player_actor.c), `_playerActorSetForwardVelocity`, `playerActorStepMovement` |
| Combate | La selección de enemigos usa ángulos relativos, distancias y oclusión geométrica. Retícula y números flotantes se proyectan a pantalla por separado. | [world_targets.c](../decomp/src/gameplay/world_targets.c), `_worldTargetScanLockNodes` |
| Cámara | Cada `ViewCamera` tiene matriz de rotación, origen 3D y distancia de proyección en píxeles. Se aplica con `gte_SetGeomScreen` y origen de pantalla centrado. | [view.h](../decomp/include/gameplay/view.h), [hud_sprites.c](../decomp/src/gameplay/hud_sprites.c), `_viewWriteCameraState` |
| Transiciones | La cámara cambia al cruzar límites físicos de la habitación con cierta dirección de movimiento. Los recursos de cada vista incluyen límites, activadores y oclusores. | [collision_grid.c](../decomp/src/gameplay/collision_grid.c), `worldCollisionTestViewBoundarySphere`; [sprite_link.c](../decomp/src/gameplay/sprite_link.c), `_worldCollisionBindCurrentRoomResources` |
| Pantalla | 320 × 240, con dos búferes separados 272 filas en VRAM. El presentador impone 4:3 incluso en ventanas panorámicas. | [display.h](../decomp/include/main/display.h), [displaymode.c](../decomp/src/main/displaymode.c), [present.rs](../crates/pe2-host/src/present.rs), `viewport` |
| VRAM | El espacio lógico de 1024 × 512 guarda también texturas, CLUT, subtítulos y capturas temporales. Hay recursos desde las columnas X=320 y X=384. | [vram.rs](../crates/pe2-host/src/runtime/gpu/vram.rs), [mist_parking_shop.c](../decomp/src/stages/akropolis/rooms/mist_parking/mist_parking_shop.c), [captions.c](../decomp/src/gameplay/captions.c), [planar_reflection.inc.c](../decomp/src/shared/room/planar_reflection.inc.c) |
| Oclusiones | Las vistas tienen sprites de profundidad y rectángulos de recorte específicos. Las máscaras dinámicas obtienen sus texturas de los fondos originales y modificados de cada cámara. | [sprites.h](../decomp/include/gameplay/sprites.h), [sprite_link.c](../decomp/src/gameplay/sprite_link.c), `_spriteQueueViewDrawAreas`; [dynamic_masks.rs](../crates/pe2-host/src/mods/dynamic_masks.rs), [kit.rs](../crates/pe2-host/src/mods/kit.rs) |

Física y movimiento pueden mantener unidades, dimensiones y velocidades. Hay que revisar la visibilidad, la activación de actores y el encuadre de cada escenario; su comportamiento conjunto requiere un prototipo.

Cambiar `DISPLAY_SCREEN_WIDTH` a 426 o ensanchar los búferes originales arriesga sobrescribir texturas y capturas de la VRAM. La adaptación debe conservar la semántica de las operaciones internas sobre esa memoria.

## Técnicas

- Comprimir horizontalmente la proyección GTE por 0,75 y presentar ampliado. Exige corregir primitivas 2D, anclar el HUD y ajustar recortes.
- Renderizar en una superficie auxiliar del host, con las unidades de proyección originales. La zona central conserva el encuadre 4:3 y se habilitan márgenes. El recorte auxiliar se amplía solo al dibujar el búfer activo, y los efectos de pantalla completa se extienden a los nuevos bordes.

Se propone la segunda: requiere superficies auxiliares, correcciones de recorte, anclaje del HUD y regreso a 4:3 cuando un fondo 2D finito no tenga cobertura lateral.

También puede haber geometría que aparezca o desaparezca antes de tiempo por comparaciones de pantalla o visibilidad previas a la proyección. Revisar cada condición original antes de modificarla, y mantener las pruebas de profundidad, la orientación de polígonos y los límites de las listas de primitivas.

## Arquitectura propuesta

La GTE por software y `pgxp.c` ya conservan posiciones subpíxel y profundidad. El renderizador puede registrar operaciones y repetirlas para la interpolación de fotogramas, base aprovechable para el modo panorámico.

```mermaid
flowchart TD
    A["Programa y cámaras"] --> B["GTE y paquetes gráficos"]
    B --> C["VRAM y renderizado original 4:3"]
    B --> D["Superficie panorámica del host"]
    C --> E["Lecturas, texturas y capturas internas"]
    D --> F["Presentación 16:9"]
```

Con la misma distancia de proyección y una región de dibujo más ancha se ve un 33,33 % más de anchura a escala vertical constante: X pasa de [-160, 160) a [-213,33, 213,33), unos 53,33 píxeles lógicos más por lado.

A 8×, la zona central sigue en 2560 × 1920 y la superficie panorámica mide teóricamente 3413,33 px de ancho; se redondea a un entero conservando 16:9 y la alineación central. Una superficie RGBA8 de 3414 × 1920 ocupa unos 25 MiB; presupuestar también los búferes alternos, temporales e interpolados.

### Puntos de integración

| Archivo o función | Trabajo |
|---|---|
| [runtime/gpu/mod.rs](../crates/pe2-host/src/runtime/gpu/mod.rs), `Gpu::polygon`, `rect` y ejecución de listas OT | Conservar los vértices originales, identificar destino y clase de operación, separar las órdenes que van a la superficie panorámica. |
| [runtime/gpu/hw.rs](../crates/pe2-host/src/runtime/gpu/hw.rs), `Op`, `Chunk`, `push_draw`, `scissor`, `run`, `flush` | Registrar los datos antes del recorte canónico; crear la superficie y ejecutar las primitivas con su traslación y recorte, respetando orden y transparencia. |
| `pcrt_PutDrawEnv`, `pcrt_PutDispEnv` y `latch` en GPU | Identificar el búfer de dibujo y el mostrado, reproducir el intercambio y publicar la textura correcta. Mantener los tamaños lógicos y los modos de pantalla originales. |
| [present.rs](../crates/pe2-host/src/present.rs), `viewport` | Presentar con la relación de aspecto del modo activo, conservar el escalado entero cuando corresponda y ajustar la salida. |
| [hasm.c](../decomp/src/main/pc/hasm.c), [gte.c](../port/src/gte.c), [pgxp.c](../port/src/pgxp.c) | Auditar el descarte de geometría previo a la GPU. Los caminos TMD examinados comprueban flags de proyección y orientación con NCLIP; localizar con trazas las pruebas de extensión horizontal que afecten a la zona nueva. |
| [sprite_link.c](../decomp/src/gameplay/sprite_link.c) | Ampliar solo las restauraciones de recorte de pantalla completa; conservar geometría y profundidad de los clips de oclusión. Auditar los sprites de cada vista. |
| [backgrounds.rs](../crates/pe2-host/src/mods/backgrounds.rs), [dynamic_masks.rs](../crates/pe2-host/src/mods/dynamic_masks.rs), [kit.rs](../crates/pe2-host/src/mods/kit.rs) | Usar la identidad original de fondos y cámaras; mantener la correspondencia de texeles en la zona central; definir cobertura lateral y tratamiento de máscaras en vistas ampliadas. |
| [hw.rs](../crates/pe2-host/src/runtime/gpu/hw.rs), `upload_picture`, `copy`; [gpu/mod.rs](../crates/pe2-host/src/runtime/gpu/mod.rs), `pc_movie_present_staged` | Preservar las sustituciones de video y los movimientos de imagen. Revisar copias, negativos, capturas y efectos que leen el framebuffer durante el dibujo. |
| [hud_sprites.c](../decomp/src/gameplay/hud_sprites.c), [world_targets.c](../decomp/src/gameplay/world_targets.c), [room_effects.c](../decomp/src/gameplay/room_effects.c), [ui.c](../decomp/src/main/ui.c) | Anclar cada elemento del HUD y los menús según su función; retículas y números sobre sus objetivos proyectados; fundidos, flash y tintes globales hasta los márgenes reales. |
| [interp.rs](../crates/pe2-host/src/runtime/gpu/interp.rs), `draw_between` en hw.rs | Adaptar la repetición de operaciones y el origen de los vértices a los búferes panorámicos, conservando el comportamiento ante cortes de cámara, fondos animados y cambios de escena. |

El replay registra operaciones, vértices, actualizaciones de VRAM y cargas; el shader y las copias de textura asumen las dimensiones de la capa VRAM. Repetir sobre una textura de otro tamaño no basta: hay que trasladar coordenadas, distinguir recortes de render y de textura, y conservar las fuentes de lectura y el orden de mezcla. Considerar también los flush parciales previos al fin de fotograma.

Control inicial: opción experimental (por ejemplo `PE2_WIDESCREEN=1`, aún no existe), con 4:3 por defecto. El nombre final y la configuración quedan pendientes.

## Plan y estado

En [ROADMAP.md](../../ROADMAP.md).
