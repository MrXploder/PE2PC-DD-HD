#include "pc/memory.h"

#if UINTPTR_MAX > UINT32_MAX
#include <stdio.h>
#include <stdlib.h>

static uintptr_t window;

int pc_bind_window(uintptr_t base)
{
    if ((base & UINT32_MAX) || (base && window))
        return 0;
    window = base;
    return 1;
}

void* pc_ptr(uint32_t addr)
{
    return window ? (void*)(window | addr) : NULL;
}

void* pc_span(uint32_t addr, size_t length, size_t alignment, int optional)
{
    if (!length || !alignment || alignment > UINT32_MAX || (alignment & (alignment - 1)) ||
        (addr & (alignment - 1)) || (optional && !addr))
        return NULL;
    uint32_t offset = addr, size = PC_PSX_RAM_SIZE;
    if (addr >= PC_PSX_KSEG1_BASE)
        offset -= PC_PSX_KSEG1_BASE;
    else if (addr >= PC_PORT_DATA_BASE) {
        offset -= PC_PORT_DATA_BASE;
        size = PC_PORT_DATA_SIZE;
    } else if (addr >= PC_PSX_RAM_BASE)
        offset -= PC_PSX_RAM_BASE;
    else if (addr >= PC_PSX_SPAD_BASE) {
        offset -= PC_PSX_SPAD_BASE;
        size = PC_PSX_SPAD_SIZE;
    }
    return offset < size && length <= size - offset ? pc_ptr(addr) : NULL;
}

int pc_try_addr(const void* ptr, uint32_t* out)
{
    uintptr_t address = (uintptr_t)ptr;
    if (ptr && (!window || (address & ~(uintptr_t)UINT32_MAX) != window))
        return 0;
    *out = (uint32_t)address;
    return 1;
}

uint32_t pc_addr_at(const void* ptr, const char* file, int line)
{
    uint32_t addr;
    if (!pc_try_addr(ptr, &addr)) {
        fprintf(stderr, "%s:%d: pointer %p outside active window\n", file, line, ptr);
        abort();
    }
    return addr;
}
#endif
