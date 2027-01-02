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

uint32_t pc_call_words(uint32_t addr, const uint32_t* args, size_t count);

static uint32_t port_fn(uint32_t value) { return value * 2; }

void pilot_port(void)
{
    static const uint8_t first_init[] = {1, 2, 3, 4};
    static const uint8_t second_init[] = {9, 8, 7, 6, 5, 4, 3, 2};
    static const PcThunk thunks[] = {{0x80800004, (PcNative)port_fn, "u32_u32"}};
    static const PcPortData data[] = {
        {0x80810000, first_init, sizeof(first_init)},
        {0x80810010, second_init, sizeof(second_init)},
    };
    static const PcPort good = {thunks, 1, data, 2};
    static const PcPortData overlap[] = {{0x80810000, first_init, 4}, {0x80810002, second_init, 8}};
    static const PcPortData outside[] = {{0x80ffffff, first_init, 2}};
    static const PcPortData empty[] = {{0x80810000, first_init, 0}};
    static const PcThunk misaligned[] = {{0x80800006, (PcNative)port_fn, "u32_u32"}};
    static const PcThunk unsigned_sig[] = {{0x80800008, (PcNative)port_fn, NULL}};
    static const PcThunk out_of_keys[] = {{0x80810000, (PcNative)port_fn, "u32_u32"}};
    static const PcPort bad[] = {
        {thunks, 1, overlap, 2},
        {thunks, 1, outside, 1},
        {thunks, 1, empty, 1},
        {misaligned, 1, data, 2},
        {unsigned_sig, 1, data, 2},
        {out_of_keys, 1, data, 2},
    };
    uint32_t arg = 21;
    assert(pc_install_port(&good) == 3);
    assert(!memcmp(pc_ptr(0x80810000), first_init, 4) && !memcmp(pc_ptr(0x80810010), second_init, 8));
    assert(pc_lookup_call(0x80800004, "u32_u32") == (PcNative)port_fn && !pc_lookup_call(0x80800004, "v"));
    assert(pc_call_words(0x80800004, &arg, 1) == 42);
    pc_clear_thunks(PC_PSX_RAM_BASE, PC_PSX_RAM_SIZE);
    assert(pc_lookup_call(0x80800004, "u32_u32"));
    assert(pc_addr(pc_ptr(0x80810000)) == 0x80810000);
    *(uint8_t*)pc_ptr(0x80810000) = 0x55;
    for (unsigned i = 0; i < sizeof(bad) / sizeof(bad[0]); i++)
        assert(pc_install_port(&bad[i]) == -1);
    assert(*(uint8_t*)pc_ptr(0x80810000) == 0x55);
    assert(pc_lookup_call(0x80800004, "u32_u32") == (PcNative)port_fn);
    assert(!pc_lookup_call(0x80800008, "u32_u32"));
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
