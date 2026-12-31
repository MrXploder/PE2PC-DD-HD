#include <mach/mach.h>
#include <mach/mach_vm.h>

#define WINDOW (1ULL << 32)

static kern_return_t reserve(mach_vm_address_t *base, mach_vm_size_t size,
                             mach_vm_offset_t mask, int flags) {
    return mach_vm_map(mach_task_self(), base, size, mask, flags, MEMORY_OBJECT_NULL,
                       0, FALSE, VM_PROT_NONE, VM_PROT_ALL, VM_INHERIT_NONE);
}

kern_return_t reserve_window(mach_vm_address_t *base) {
    return reserve(base, WINDOW, WINDOW - 1, VM_FLAGS_ANYWHERE);
}

kern_return_t release_window(mach_vm_address_t base) {
    return mach_vm_deallocate(mach_task_self(), base, WINDOW);
}

// Fixed without OVERWRITE never replaces an existing mapping.
kern_return_t probe_page(mach_vm_address_t address) {
    kern_return_t result = reserve(&address, vm_page_size, 0, VM_FLAGS_FIXED);
    if (result == KERN_SUCCESS)
        mach_vm_deallocate(mach_task_self(), address, vm_page_size);
    return result;
}
