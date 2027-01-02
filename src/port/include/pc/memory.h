/* i686 uses identity mapping. Native 64-bit data addresses are window offsets. */
#ifndef PC_MEMORY_H
#define PC_MEMORY_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define PC_PSX_RAM_BASE   0x80000000u
#define PC_PSX_RAM_SIZE   0x00200000u
#define PC_PSX_KSEG1_BASE 0xA0000000u
#define PC_PSX_SPAD_BASE  0x1F800000u
#define PC_PSX_SPAD_SIZE  0x00000400u
#define PC_PORT_BASE      0x80800000u
#define PC_PORT_CODE_SIZE 0x00010000u
#define PC_PORT_DATA_BASE 0x80810000u
#define PC_PORT_DATA_SIZE 0x007F0000u

/* Bits of pc_memory_mirrors: which RAM mirrors could be mapped. */
#define PC_MIRROR_KSEG1 0x1u /* 0xA0000000 */
#define PC_MIRROR_KUSEG 0x2u /* 0x00010000 and up (below 64 KiB is emulated) */
extern unsigned pc_memory_mirrors;

/* Maps RAM (read/write/execute, for thunks) with its mirrors, and the
 * scratchpad. Returns 0 on success, or a negative value if a required
 * address range is unavailable. */
int pc_memory_init(void);

#if UINTPTR_MAX > UINT32_MAX
/* Bind only a fully mapped reservation, with all users stopped. Zero detaches it.
 * Raw translations preserve the mirror and do not validate a dereference.
 * Use pc_span for checked RAM/scratchpad accesses. */
int pc_bind_window(uintptr_t base);
void* pc_ptr(uint32_t addr);
void* pc_span(uint32_t addr, __SIZE_TYPE__ length, __SIZE_TYPE__ alignment, int optional);
int pc_try_addr(const void* ptr, uint32_t* out);
uint32_t pc_addr_at(const void* ptr, const char* file, int line);
#define pc_addr(ptr) pc_addr_at((ptr), __FILE__, __LINE__)
#else
static inline void* pc_ptr(uint32_t addr) { return (void*)(uintptr_t)addr; }
static inline uint32_t pc_addr(const void* ptr) { return (uint32_t)(uintptr_t)ptr; }
#endif

static inline void* pc_psx_ptr(uint32_t addr) { return pc_ptr(addr); }
static inline uint32_t pc_low(const void* ptr) { return (uint32_t)(uintptr_t)ptr; }
static inline uint32_t pc_post_add(uint32_t* slot, int32_t delta)
{
    uint32_t original = *slot;
    *slot = original + (uint32_t)delta;
    return original;
}

#ifdef __cplusplus
}
#endif

#endif /* PC_MEMORY_H */
