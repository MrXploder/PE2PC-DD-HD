#include <mach/mach.h>
#include <mach/mach_vm.h>
#include <pc/memory.h>

#define WINDOW (1ULL << 32)

static kern_return_t reserve(mach_vm_address_t *base, mach_vm_size_t size,
                             mach_vm_offset_t mask, int flags) {
    return mach_vm_map(mach_task_self(), base, size, mask, flags, MEMORY_OBJECT_NULL,
                       0, FALSE, VM_PROT_NONE, VM_PROT_ALL, VM_INHERIT_NONE);
}

kern_return_t reserve_window(mach_vm_address_t *base) {
    return reserve(base, WINDOW, WINDOW - 1, VM_FLAGS_ANYWHERE);
}

static kern_return_t map_data(mach_vm_address_t address, mach_vm_size_t size) {
    const vm_prot_t rw = VM_PROT_READ | VM_PROT_WRITE;
    return mach_vm_map(mach_task_self(), &address, size, 0, VM_FLAGS_FIXED | VM_FLAGS_OVERWRITE,
                       MEMORY_OBJECT_NULL, 0, FALSE, rw, rw, VM_INHERIT_NONE);
}

static kern_return_t mirror_ram(mach_vm_address_t address, mach_vm_address_t ram) {
    vm_prot_t current, maximum;
    return mach_vm_remap(mach_task_self(), &address, PC_PSX_RAM_SIZE, 0,
                         VM_FLAGS_FIXED | VM_FLAGS_OVERWRITE, mach_task_self(), ram,
                         FALSE, &current, &maximum, VM_INHERIT_NONE);
}

// The caller owns the entire reservation, including on partial failure.
kern_return_t map_window(mach_vm_address_t base) {
    if (base < WINDOW || base % WINDOW != 0)
        return KERN_INVALID_ADDRESS;

    const mach_vm_address_t ram = base + PC_PSX_RAM_BASE;
    kern_return_t result = map_data(ram, PC_PSX_RAM_SIZE);
    if (result != KERN_SUCCESS)
        return result;
    result = mirror_ram(base + PC_PSX_KSEG1_BASE, ram);
    if (result != KERN_SUCCESS)
        return result;
    result = mirror_ram(base, ram);
    if (result != KERN_SUCCESS)
        return result;

    // Mach rounds the scratchpad up to a page. Access checks use the logical size.
    result = map_data(base + PC_PSX_SPAD_BASE, PC_PSX_SPAD_SIZE);
    if (result != KERN_SUCCESS)
        return result;
    return map_data(base + PC_PORT_DATA_BASE, PC_PORT_DATA_SIZE);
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
