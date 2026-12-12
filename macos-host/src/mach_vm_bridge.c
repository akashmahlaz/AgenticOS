#include "agentic_shm.h"

#include <stdio.h>
#include <unistd.h>
#include <mach/mach.h>
#include <mach/mach_vm.h>

int mach_vm_read_bytes(int32_t pid, uint64_t addr, void *out_buf, uint32_t size, char *err_buf, size_t err_cap) {
    if (!out_buf || size == 0 || size > AGENTIC_MAX_PAYLOAD) {
        snprintf(err_buf, err_cap, "invalid read size %u", size);
        return STATUS_ERR_BAD_REQ;
    }

    mach_port_t task = MACH_PORT_NULL;
    kern_return_t kr = KERN_SUCCESS;

    if (pid == 0 || pid == (int32_t)getpid()) {
        task = mach_task_self();
    } else {
        kr = task_for_pid(mach_task_self(), (int)pid, &task);
        if (kr != KERN_SUCCESS) {
            snprintf(
                err_buf,
                err_cap,
                "task_for_pid(%d) failed: %s (kr=%d). Requires root + SIP disabled (csrutil disable) for foreign PIDs",
                pid,
                mach_error_string(kr),
                kr
            );
            return STATUS_ERR_DENIED;
        }
    }

    mach_vm_size_t out_size = 0;
    kr = mach_vm_read_overwrite(
        task,
        (mach_vm_address_t)addr,
        (mach_vm_size_t)size,
        (mach_vm_address_t)out_buf,
        &out_size
    );

    if (task != mach_task_self()) {
        mach_port_deallocate(mach_task_self(), task);
    }

    if (kr != KERN_SUCCESS || out_size != (mach_vm_size_t)size) {
        snprintf(
            err_buf,
            err_cap,
            "mach_vm_read_overwrite(pid=%d, addr=0x%llx, size=%u) failed: %s (kr=%d)",
            pid,
            (unsigned long long)addr,
            size,
            mach_error_string(kr),
            kr
        );
        return STATUS_ERR_MACH;
    }

    return STATUS_OK;
}
