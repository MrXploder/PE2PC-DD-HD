#include <assert.h>
#include <string.h>
#include "pc/memory.h"
#include "pc/message.h"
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

static int32_t message_words(void* receiver, int32_t id, int32_t first, int32_t second)
{
    assert(receiver == pc_ptr(0x80004000) && id == 9);
    assert((uint32_t)first == 0x80004000 && second == -5);
    return -17;
}

static void message_reply(void* receiver, int32_t id, int32_t value, void* output)
{
    assert(receiver == pc_ptr(0x80004000) && id == 10);
    *(int32_t*)output = value;
}

static int32_t message_nested(void* receiver, int32_t id, void* input, int32_t delta)
{
    int32_t reply = 0;
    assert(id == 11 && input != NULL);
    assert(pc_call_message(0x801f0044, receiver, 10, delta, 0, NULL, &reply, 2) == 0);
    return *(int32_t*)input + reply;
}

static int32_t message_alias(void* receiver, int32_t id, void* input, void* output)
{
    assert(id == 12 && input == output);
    if (!input)
        return -1;
    *(int32_t*)output = pc_call_message(0x801f0048, receiver, 11, 0, -3, input, NULL, 1);
    return *(int32_t*)input;
}

static void check_messages(void)
{
    static const PcThunk handlers[] = {
        {0x801f0040, (PcNative)message_words, "i32_p_i32_i32_i32"},
        {0x801f0044, (PcNative)message_reply, "v_p_i32_i32_p"},
        {0x801f0048, (PcNative)message_nested, "i32_p_i32_p_i32"},
        {0x801f004c, (PcNative)message_alias, "i32_p_i32_p_p"},
    };
    static const PcImageThunks image = {"messages", handlers, 4, 0x801f0040, 16};
    void* receiver = pc_ptr(0x80004000);
    int32_t local = 15;
    assert(pc_install_image_thunks(&image) == 4);
    assert(pc_call_message(0x801f0040, receiver, 9, 0, -5, receiver, NULL, 1) == -17);
    assert(pc_call_message(0x801f004c, receiver, 12, 0, 0, &local, &local, 3) == 12);
    assert(local == 12);
    assert(pc_call_message(0x801f004c, receiver, 12, 0, 0, NULL, NULL, 0) == -1);
    int32_t* word = pc_ptr(0x80004800);
    int32_t saved = *word;
    *word = 24;
    assert(pc_call_message(0x801f0048, receiver, 11, (int32_t)0x80004800u, 1, NULL, NULL, 0) == 25);
    *word = saved;
    pc_clear_thunks(image.load, image.size);
}

void pilot_image(int stage)
{
    unsigned char* data = pc_ptr(LOAD);
    if (!stage) {
        check_messages();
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
