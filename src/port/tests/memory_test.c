#include "pc/memory.h"
#include "main/tmd_types.h"

#include <string.h>

int pc_test_memory_write(uint32_t addr, uint32_t len, int optional, uint8_t value)
{
    if (optional && addr == 0)
        return 0;

    uint32_t offset = addr;
    uint32_t size = PC_PSX_RAM_SIZE;
    unsigned required = 0;
    if (addr >= PC_PSX_KSEG1_BASE) {
        offset -= PC_PSX_KSEG1_BASE;
        required = PC_MIRROR_KSEG1;
    } else if (addr >= PC_PSX_RAM_BASE) {
        offset -= PC_PSX_RAM_BASE;
    } else if (addr >= PC_PSX_SPAD_BASE) {
        offset -= PC_PSX_SPAD_BASE;
        size = PC_PSX_SPAD_SIZE;
    } else if (addr < 0x10000) {
        addr += PC_PSX_RAM_BASE;
        if (len > 0x10000 - offset)
            required = PC_MIRROR_KUSEG;
    } else {
        required = PC_MIRROR_KUSEG;
    }

    if (offset >= size || len == 0 || len > size - offset)
        return 0;
    int mapped = !required || (pc_memory_mirrors & required);
    uint8_t* bytes = pc_psx_ptr(mapped ? addr : PC_PSX_RAM_BASE + offset);
    bytes[0] = value;
    bytes[len - 1] = value;
    return mapped ? 1 : 2;
}

void pc_test_tmd_source(const void* data, uint32_t fields[9])
{
    TmdSource source;
    memcpy(&source, data, sizeof(source));
    fields[0] = source.handlersResolved;
    fields[1] = source.bufferHalfBytes;
    fields[2] = source.preXformRegionBytes;
    fields[3] = source.partCount;
    fields[4] = (uint32_t)(uintptr_t)source.partVertexCounts;
    fields[5] = (uint32_t)(uintptr_t)source.verts;
    fields[6] = (uint32_t)(uintptr_t)source.normals;
    fields[7] = (uint32_t)(uintptr_t)source.skeleton;
    fields[8] = (uint32_t)(uintptr_t)source.stream;
}
