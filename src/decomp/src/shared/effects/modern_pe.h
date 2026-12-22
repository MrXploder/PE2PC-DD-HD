/* PC-only visual metadata in the unused high texture-page bits and FT4 padding. */
#ifndef PE2_MODERN_PE_H
#define PE2_MODERN_PE_H
#ifdef PC_PORT
s32 pc_modern_pe_enabled(void);
#define PE_FX_TAG(quad, effect, phase) do { \
    if ((effect) != 0 && pc_modern_pe_enabled()) { \
        (quad)->tpage |= 0xF000; \
        (quad)->pad1 = (u16)(0xE200 | (effect)); \
        (quad)->pad2 = (u16)(phase); \
    } \
} while (0)
/* The two shared billboard drawers append at most one FT4 packet. Mark it
 * only when they actually emitted it, leaving other callers' effects alone. */
#define PE_FX_BILLBOARD(effect, phase, draw) do { \
    POLY_FT4* previous = gGpuPrimCursor; \
    draw; \
    if (gGpuPrimCursor == previous + 1) { \
        PE_FX_TAG(previous, effect, phase); \
    } \
} while (0)
/* F4 is shared with room effects. Its spawn argument's upper half is unused. */
#define PE_FX_ENERGYSHOT_SPAWN_FLAG 0x10000
#else
#define PE_FX_TAG(quad, effect, phase) ((void)0)
#define PE_FX_BILLBOARD(effect, phase, draw) do { draw; } while (0)
#define PE_FX_ENERGYSHOT_SPAWN_FLAG 0
#endif
#define PE_FX_FIREBALL 1
#define PE_FX_EMBER 2
#define PE_FX_FIRE_TRAIL 3
#define PE_FX_PLASMA 4
#define PE_FX_ANTIBODY_MOTE 5
#define PE_FX_ANTIBODY_STRIP 6
#define PE_FX_COMBUSTION 7
#define PE_FX_INFERNO 8
#define PE_FX_NECROSIS 9
#define PE_FX_APOBIOSIS_SHARD 10
#define PE_FX_APOBIOSIS_STRIP 11
#define PE_FX_METABOLISM 12
#define PE_FX_HEALING 13
#define PE_FX_LIFEDRAIN 14
#define PE_FX_ENERGYSHOT_BAND 15
#define PE_FX_ENERGYBALL_CORE 16
#define PE_FX_ENERGYBALL_BAND 17
#define PE_FX_ENERGYSHOT_SPARK 18
#endif
