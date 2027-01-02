#ifndef PC_MESSAGE_H
#define PC_MESSAGE_H

#include <stdint.h>

#if defined(PC_ADDR32) || UINTPTR_MAX > UINT32_MAX
/* The pointer mask marks synchronous borrows. Stored arguments remain words. */
int32_t pc_call_message(uint32_t addr, void* receiver, int32_t id, int32_t first, int32_t second,
                        const void* firstPtr, const void* secondPtr, unsigned pointerMask);
#endif

#endif
