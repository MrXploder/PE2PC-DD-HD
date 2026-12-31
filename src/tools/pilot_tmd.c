#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "pc/memory.h"

static uint32_t heap;
static uint32_t heap_end;
static uint32_t created;
static uint32_t last_size;
static uint32_t last_aux;
static uint32_t freed;
static uint32_t calls;

void* tmdCreateModel(void* source, int32_t flags);
int32_t tmdAllocPrimitiveBuffer(void* model);
void tmdFreePrimitiveBuffer(void* model);

void* memCalloc(uint32_t size, _Bool aux)
{
    uint32_t start = (heap + 15) & ~15u;
    void* block = pc_span(start, size, 16, 0);
    if (!block || start + size > heap_end) {
        fprintf(stderr, "memCalloc(%u): outside the pilot heap\n", size);
        abort();
    }
    memset(block, 0, size);
    heap = start + size;
    last_size = size;
    last_aux = aux;
    calls++;
    return block;
}

void memFreeFromHeap(void* block, _Bool aux)
{
    last_aux = aux;
    freed = pc_addr(block);
    calls++;
}

void pc_model_created(uint32_t object)
{
    created = object;
}

void pilot_tmd_reset(uint32_t start, uint32_t end)
{
    heap = start;
    heap_end = end;
    created = last_size = last_aux = freed = calls = 0;
}

uint32_t pilot_tmd_create(uint32_t source, int32_t flags)
{
    return pc_addr(tmdCreateModel(pc_ptr(source), flags));
}

int32_t pilot_tmd_alloc(uint32_t model)
{
    return tmdAllocPrimitiveBuffer(pc_ptr(model));
}

void pilot_tmd_free(uint32_t model)
{
    tmdFreePrimitiveBuffer(pc_ptr(model));
}

uint32_t pilot_tmd_created(void) { return created; }
uint32_t pilot_tmd_last_size(void) { return last_size; }
uint32_t pilot_tmd_last_aux(void) { return last_aux; }
uint32_t pilot_tmd_freed(void) { return freed; }
uint32_t pilot_tmd_calls(void) { return calls; }
uint32_t pilot_tmd_heap(void) { return heap; }

#define UNEXPECTED(name)                                         \
    void name(void)                                              \
    {                                                            \
        fprintf(stderr, "unexpected call to " #name "\n");       \
        abort();                                                 \
    }

UNEXPECTED(ResetGraph)
UNEXPECTED(cdCmdReservePlaybackBuffers)
UNEXPECTED(gpuClearFrameOrderingTable)
UNEXPECTED(memInitAuxHeap)
UNEXPECTED(pc_call_p_p_i32_p)
UNEXPECTED(pc_call_v_p)
UNEXPECTED(pcgte_op)
UNEXPECTED(pcgte_read_data)
UNEXPECTED(pcgte_write_ctrl)
UNEXPECTED(pcgte_write_data)
UNEXPECTED(taskKill)
UNEXPECTED(tmdDrawModelStream)
