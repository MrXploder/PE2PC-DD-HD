#include <assert.h>
#include <string.h>
#include "pc/memory.h"
#include "pc/thunks.h"
#include "pilot_images.h"

static unsigned sequence;

static int32_t poll_a(void* ptr)
{
    uint32_t* entry = ptr;
    assert(pc_addr(ptr) == 0x80004000 && entry[1] == 123);
    sequence = sequence * 10 + 1;
    return entry[0]++ ? -7 : 0;
}

static int32_t poll_b(void* ptr)
{
    assert(pc_addr(ptr) == 0x80004000);
    return 42;
}

static void done(void)
{
    sequence = sequence * 10 + 2;
}

static void cancel(void* ptr)
{
    assert(pc_addr(ptr) == 0x80004000);
    sequence = sequence * 10 + 3;
}

static const PcThunk a[] = {
    {LOAD + 16, (PcNative)poll_a, "i32_p"},
    {LOAD + 24, done, "v"},
    {LOAD + 32, (PcNative)cancel, "v_p"},
};
static const PcThunk b[] = {{LOAD + 16, (PcNative)poll_b, "i32_p"}};

const PcImageThunks pc_image_thunks[] = {IMAGE_A, IMAGE_B};
const unsigned pc_image_thunk_count = 2;

void pilot_image(int stage)
{
    unsigned char* data = pc_ptr(LOAD);
    if (!stage) {
        sequence = 0;
        memset(data, 1, 64);
        assert(pc_scan_images() == 1 && pc_scan_images() == 0);
        assert(!pc_lookup_call(LOAD + 16, "v_p") && !pc_lookup_call(LOAD + 17, "i32_p"));
    } else if (stage == 1) {
        assert(sequence == 1123132);
        memset(data, 2, 32);
        assert(pc_scan_images() == 0 && !pc_lookup_call(LOAD + 16, "i32_p"));
    } else {
        memset(data, 2, 64);
        assert(pc_scan_images() == 1 && !pc_lookup_call(LOAD + 24, "v"));
    }
    for (unsigned i = 0; i < 64; i++)
        assert(data[i] == (stage == 0 || (stage == 1 && i >= 32) ? 1 : 2));
}
