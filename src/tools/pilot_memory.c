#include "pc/memory.h"

uint32_t pilot_store(uint32_t address, uint32_t target)
{
    uint32_t* dst = pc_span(address, sizeof(*dst), _Alignof(uint32_t), 0);
    *dst = pc_addr(pc_psx_ptr(target));
    return pc_addr(dst);
}

uint32_t pilot_load(uint32_t address)
{
    return *(volatile uint32_t*)pc_psx_ptr(address);
}
