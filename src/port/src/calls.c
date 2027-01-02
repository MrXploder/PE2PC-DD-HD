#include "pc/message.h"
#include "pc/memory.h"
#include "pc/thunks.h"

#if UINTPTR_MAX > UINT32_MAX
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const PcThunk* active[PC_PSX_RAM_SIZE / 4];
static const PcThunk* port_active[PC_PORT_CODE_SIZE / 4];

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
    if (offset & 3)
        return NULL;
    if (offset < PC_PSX_RAM_SIZE)
        return active[offset / 4];
    offset = addr - PC_PORT_BASE;
    return offset < PC_PORT_CODE_SIZE ? port_active[offset / 4] : NULL;
}

int pc_install_port(const PcPort* port)
{
    if (!pc_ptr(0))
        return -1;
    for (unsigned i = 0; i < port->thunk_count; i++) {
        const PcThunk* f = &port->thunks[i];
        if (!f->native || !f->signature || (f->psx_addr & 3) || f->psx_addr - PC_PORT_BASE >= PC_PORT_CODE_SIZE ||
            (i && port->thunks[i - 1].psx_addr >= f->psx_addr))
            return -1;
    }
    for (unsigned i = 0; i < port->data_count; i++) {
        const PcPortData* d = &port->data[i];
        if (!d->size || !d->init || !pc_span(d->psx_addr, d->size, 1, 0) ||
            (i && port->data[i - 1].psx_addr + port->data[i - 1].size > d->psx_addr))
            return -1;
    }
    memset(port_active, 0, sizeof(port_active));
    for (unsigned i = 0; i < port->thunk_count; i++)
        port_active[(port->thunks[i].psx_addr - PC_PORT_BASE) / 4] = &port->thunks[i];
    for (unsigned i = 0; i < port->data_count; i++)
        memcpy(pc_ptr(port->data[i].psx_addr), port->data[i].init, port->data[i].size);
    return (int)(port->thunk_count + port->data_count);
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

/* The receiver's signature determines which words are addresses. A borrowed
 * native pointer must never be truncated to satisfy an integer parameter. */
int32_t pc_call_message(uint32_t addr, void* receiver, int32_t id, int32_t first, int32_t second,
                        const void* firstPtr, const void* secondPtr, unsigned pointerMask)
{
    const PcThunk* f = lookup(addr);
    if (f && pointerMask <= 3) {
        const char* args = f->signature;
        int returnsWord = !strncmp(args, "i32_", 4);
        if (returnsWord || !strncmp(args, "v_", 2)) {
            args += returnsWord ? 4 : 2;
#define CALL_MESSAGE(signature, A, B, a, b)                                                  \
            if (!strcmp(args, signature)) {                                                 \
                if (returnsWord)                                                            \
                    return ((int32_t (*)(void*, int32_t, A, B))f->native)(receiver, id, a, b); \
                ((void (*)(void*, int32_t, A, B))f->native)(receiver, id, a, b);              \
                return 0;                                                                   \
            }
            // Convert only the arguments actually consumed by the selected handler.
#define WORD(bit, value, ptr) ((pointerMask & (bit)) ? (int32_t)pc_addr(ptr) : (value))
#define PTR(bit, value, ptr) ((pointerMask & (bit)) ? (void*)(ptr) : ((value) ? pc_ptr((uint32_t)(value)) : NULL))
            CALL_MESSAGE("p_i32_i32_i32", int32_t, int32_t, WORD(1, first, firstPtr), WORD(2, second, secondPtr))
            CALL_MESSAGE("p_i32_p_i32", void*, int32_t, PTR(1, first, firstPtr), WORD(2, second, secondPtr))
            CALL_MESSAGE("p_i32_i32_p", int32_t, void*, WORD(1, first, firstPtr), PTR(2, second, secondPtr))
            CALL_MESSAGE("p_i32_p_p", void*, void*, PTR(1, first, firstPtr), PTR(2, second, secondPtr))
#undef PTR
#undef WORD
#undef CALL_MESSAGE
        }
    }
    fprintf(stderr, "message 0x%08X: id %d, active %s\n", addr, id, f ? f->signature : "none");
    abort();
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
