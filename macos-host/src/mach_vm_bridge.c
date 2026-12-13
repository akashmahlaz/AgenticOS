#include "agentic_shm.h"

#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <mach/mach.h>
#include <mach/mach_vm.h>

static int acquire_task(int32_t pid, mach_port_t *out_task, char *err_buf, size_t err_cap) {
    if (pid == 0 || pid == (int32_t)getpid()) {
        *out_task = mach_task_self();
        return STATUS_OK;
    }
    kern_return_t kr = task_for_pid(mach_task_self(), (int)pid, out_task);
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
    return STATUS_OK;
}

static void release_task(mach_port_t task) {
    if (task != MACH_PORT_NULL && task != mach_task_self()) {
        mach_port_deallocate(mach_task_self(), task);
    }
}

int mach_vm_read_bytes(int32_t pid, uint64_t addr, void *out_buf, uint32_t size, char *err_buf, size_t err_cap) {
    if (!out_buf || size == 0 || size > AGENTIC_MAX_PAYLOAD) {
        snprintf(err_buf, err_cap, "invalid read size %u", size);
        return STATUS_ERR_BAD_REQ;
    }

    mach_port_t task = MACH_PORT_NULL;
    int rc = acquire_task(pid, &task, err_buf, err_cap);
    if (rc != STATUS_OK) return rc;

    mach_vm_size_t out_size = 0;
    kern_return_t kr = mach_vm_read_overwrite(
        task,
        (mach_vm_address_t)addr,
        (mach_vm_size_t)size,
        (mach_vm_address_t)out_buf,
        &out_size
    );
    release_task(task);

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

int mach_vm_write_bytes(int32_t pid, uint64_t addr, const void *in_buf, uint32_t size, char *err_buf, size_t err_cap) {
    if (!in_buf || size == 0 || size > AGENTIC_MAX_PAYLOAD) {
        snprintf(err_buf, err_cap, "invalid write size %u", size);
        return STATUS_ERR_BAD_REQ;
    }

    mach_port_t task = MACH_PORT_NULL;
    int rc = acquire_task(pid, &task, err_buf, err_cap);
    if (rc != STATUS_OK) return rc;

    kern_return_t kr = mach_vm_write(
        task,
        (mach_vm_address_t)addr,
        (vm_offset_t)in_buf,
        (mach_msg_type_number_t)size
    );
    release_task(task);

    if (kr != KERN_SUCCESS) {
        snprintf(
            err_buf,
            err_cap,
            "mach_vm_write(pid=%d, addr=0x%llx, size=%u) failed: %s (kr=%d)",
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

int mach_vm_list_regions(int32_t pid, uint32_t max_regions, char *out_buf, size_t out_cap) {
    if (!out_buf || out_cap == 0) return STATUS_ERR_BAD_REQ;
    if (max_regions == 0 || max_regions > 256) max_regions = 64;

    mach_port_t task = MACH_PORT_NULL;
    int rc = acquire_task(pid, &task, out_buf, out_cap);
    if (rc != STATUS_OK) return rc;

    mach_vm_address_t addr = 0;
    mach_vm_size_t size = 0;
    natural_t depth = 1;
    uint32_t count = 0;
    size_t off = 0;
    out_buf[0] = '\0';

    while (count < max_regions && off + 96 < out_cap) {
        vm_region_submap_info_data_64_t info;
        mach_msg_type_number_t info_count = VM_REGION_SUBMAP_INFO_COUNT_64;
        kern_return_t kr = mach_vm_region_recurse(
            task,
            &addr,
            &size,
            &depth,
            (vm_region_recurse_info_t)&info,
            &info_count
        );
        if (kr != KERN_SUCCESS) break;

        if (info.is_submap) {
            depth++;
            continue;
        }

        char perm[4] = {
            (info.protection & VM_PROT_READ)    ? 'r' : '-',
            (info.protection & VM_PROT_WRITE)   ? 'w' : '-',
            (info.protection & VM_PROT_EXECUTE) ? 'x' : '-',
            '\0'
        };

        int n = snprintf(
            out_buf + off,
            out_cap - off,
            "0x%016llx-0x%016llx|%s|size=%llu|tag=%u\n",
            (unsigned long long)addr,
            (unsigned long long)(addr + size),
            perm,
            (unsigned long long)size,
            (unsigned)info.user_tag
        );
        if (n <= 0 || (size_t)n >= out_cap - off) break;
        off += (size_t)n;
        count++;

        if (addr + size < addr) break; /* overflow guard */
        addr += size;
    }

    release_task(task);
    if (off == 0) {
        snprintf(out_buf, out_cap, "no_regions\n");
    }
    return STATUS_OK;
}
