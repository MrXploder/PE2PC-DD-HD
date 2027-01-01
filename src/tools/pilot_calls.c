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

static uint32_t first(uint32_t value) { return value + 1; }
static uint32_t second(uint32_t value) { return value - 1; }

static const PcThunk read_1[] = {{0x801f0014, (PcNative)first, "u32_u32"}};
static const PcThunk read_2[] = {{0x801f0014, (PcNative)second, "u32_u32"}};

const PcImageThunks pc_image_thunks[] = {IMAGE_A, IMAGE_B, READ_1, READ_2};
const unsigned pc_image_thunk_count = sizeof(pc_image_thunks) / sizeof(pc_image_thunks[0]);

void pilot_ready(uint8_t status, void* result);

void pilot_install_ready(void)
{
    static const PcThunk ready[] = {{0x801f0030, (PcNative)pilot_ready, "v_u8_p"}};
    static const PcImageThunks resident = {"ready", ready, 1, 0x801f0030, 8};
    assert(pc_install_image_thunks(&resident) == 1);
}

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
