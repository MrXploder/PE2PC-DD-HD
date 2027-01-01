#include "pc/memory.h"
#include "pc/thunks.h"

#if UINTPTR_MAX > UINT32_MAX
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const PcThunk* active[PC_PSX_RAM_SIZE / 4];

void pc_clear_thunks(uint32_t start, uint32_t size)
{
    uint32_t offset = start - PC_PSX_RAM_BASE;
    if ((offset & 3) || offset >= PC_PSX_RAM_SIZE || size > PC_PSX_RAM_SIZE - offset)
        abort();
    memset(active + offset / 4, 0, ((size + 3) / 4) * sizeof(*active));
}

int pc_install_image_thunks(const PcImageThunks* image)
{
    uint32_t offset = image->load - PC_PSX_RAM_BASE;
    if ((offset & 3) || offset >= PC_PSX_RAM_SIZE || image->size > PC_PSX_RAM_SIZE - offset)
        return -1;
    for (unsigned i = 0; i < image->count; i++) {
        const PcThunk* f = &image->thunks[i];
        if (!f->native || !f->signature || (f->psx_addr & 3) || f->psx_addr - image->load >= image->size ||
            (i && image->thunks[i - 1].psx_addr >= f->psx_addr))
            return -1;
    }
    pc_clear_thunks(image->load, image->size);
    for (unsigned i = 0; i < image->count; i++) {
        const PcThunk* f = &image->thunks[i];
        active[(f->psx_addr - PC_PSX_RAM_BASE) / 4] = f;
    }
    return (int)image->count;
}

static const PcThunk* lookup(uint32_t addr)
{
    uint32_t offset = addr - PC_PSX_RAM_BASE;
    return offset < PC_PSX_RAM_SIZE && !(offset & 3) ? active[offset / 4] : NULL;
}

PcNative pc_lookup_call(uint32_t addr, const char* signature)
{
    const PcThunk* f = lookup(addr);
    return f && !strcmp(signature, f->signature) ? f->native : NULL;
}

PcNative pc_resolve_call(uint32_t addr, const char* signature)
{
    PcNative target = pc_lookup_call(addr, signature);
    if (!target) {
        const PcThunk* f = lookup(addr);
        fprintf(stderr, "native call 0x%08X: requested %s, active %s\n", addr, signature, f ? f->signature : "none");
        abort();
    }
    return target;
}

uint32_t pc_call_words(uint32_t addr, const uint32_t* args, size_t count)
{
    const PcThunk* f = lookup(addr);
    if (f && count == 0 && !strcmp(f->signature, "v")) {
        f->native();
        return 0;
    }
    if (f && count == 1) {
        if (!strcmp(f->signature, "i32_p"))
            return ((int32_t (*)(void*))f->native)(pc_ptr(args[0]));
        if (!strcmp(f->signature, "v_p")) {
            ((void (*)(void*))f->native)(pc_ptr(args[0]));
            return 0;
        }
        if (!strcmp(f->signature, "u32_u32"))
            return ((uint32_t (*)(uint32_t))f->native)(args[0]);
    }
    if (f && count == 2 && !strcmp(f->signature, "v_u8_p")) {
        ((void (*)(uint8_t, void*))f->native)(args[0], pc_ptr(args[1]));
        return 0;
    }
    fprintf(stderr, "native call 0x%08X: %zu words, active %s\n", addr, count, f ? f->signature : "none");
    abort();
}
#endif
