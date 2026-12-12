#define _DARWIN_C_SOURCE
#include "agentic_shm.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <time.h>
#include <sys/sysctl.h>
#include <libproc.h>
#include <mach/mach.h>
#include <mach/mach_host.h>
#include <mach/processor_info.h>
#include <mach/vm_statistics.h>
#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOKitLib.h>
#include <IOKit/ps/IOPowerSources.h>
#include <IOKit/ps/IOPSKeys.h>

static uint64_t prev_user = 0, prev_sys = 0, prev_idle = 0, prev_nice = 0;
static int cpu_initialized = 0;

static uint64_t now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static void read_sysctl_str(const char *name, char *buf, size_t cap) {
    size_t len = cap - 1;
    if (sysctlbyname(name, buf, &len, NULL, 0) == 0) {
        buf[len] = '\0';
    } else {
        snprintf(buf, cap, "unknown");
    }
}

static void read_battery_info(int32_t *pct, int32_t *charging) {
    *pct = -1;
    *charging = -1;

    CFTypeRef blob = IOPSCopyPowerSourcesInfo();
    if (!blob) return;

    CFArrayRef sources = IOPSCopyPowerSourcesList(blob);
    if (sources) {
        CFIndex count = CFArrayGetCount(sources);
        for (CFIndex i = 0; i < count; i++) {
            CFTypeRef ps = CFArrayGetValueAtIndex(sources, i);
            CFDictionaryRef desc = IOPSGetPowerSourceDescription(blob, ps);
            if (!desc) continue;

            CFNumberRef cur = CFDictionaryGetValue(desc, CFSTR(kIOPSCurrentCapacityKey));
            CFNumberRef max = CFDictionaryGetValue(desc, CFSTR(kIOPSMaxCapacityKey));
            if (cur && max) {
                int c = 0, m = 100;
                CFNumberGetValue(cur, kCFNumberIntType, &c);
                CFNumberGetValue(max, kCFNumberIntType, &m);
                if (m > 0) *pct = (c * 100) / m;
            }
            CFStringRef state = CFDictionaryGetValue(desc, CFSTR(kIOPSPowerSourceStateKey));
            if (state) {
                if (CFEqual(state, CFSTR(kIOPSACPowerValue))) {
                    *charging = 1;
                } else {
                    *charging = 0;
                }
            }
            break;
        }
        CFRelease(sources);
    }
    CFRelease(blob);
}

static void read_mach_cpu(double *user_pct, double *sys_pct, double *idle_pct) {
    natural_t num_cpus = 0;
    processor_info_array_t cpu_info = NULL;
    mach_msg_type_number_t num_cpu_info = 0;

    kern_return_t kr = host_processor_info(
        mach_host_self(),
        PROCESSOR_CPU_LOAD_INFO,
        &num_cpus,
        &cpu_info,
        &num_cpu_info
    );
    if (kr != KERN_SUCCESS) return;

    uint64_t user = 0, sys = 0, idle = 0, nice = 0;
    for (natural_t i = 0; i < num_cpus; i++) {
        user += (uint64_t)cpu_info[CPU_STATE_MAX * i + CPU_STATE_USER];
        sys  += (uint64_t)cpu_info[CPU_STATE_MAX * i + CPU_STATE_SYSTEM];
        idle += (uint64_t)cpu_info[CPU_STATE_MAX * i + CPU_STATE_IDLE];
        nice += (uint64_t)cpu_info[CPU_STATE_MAX * i + CPU_STATE_NICE];
    }
    vm_deallocate(mach_task_self(), (vm_address_t)cpu_info, num_cpu_info * sizeof(integer_t));

    if (!cpu_initialized) {
        prev_user = user; prev_sys = sys; prev_idle = idle; prev_nice = nice;
        cpu_initialized = 1;
        *user_pct = 0.0; *sys_pct = 0.0; *idle_pct = 100.0;
        return;
    }

    uint64_t du = user - prev_user;
    uint64_t ds = sys  - prev_sys;
    uint64_t di = idle - prev_idle;
    uint64_t dn = nice - prev_nice;
    uint64_t total = du + ds + di + dn;

    prev_user = user; prev_sys = sys; prev_idle = idle; prev_nice = nice;

    if (total > 0) {
        *user_pct = (double)(du + dn) * 100.0 / (double)total;
        *sys_pct  = (double)ds * 100.0 / (double)total;
        *idle_pct = (double)di * 100.0 / (double)total;
    }
}

static void read_mach_vm(AgenticSharedState *st) {
    vm_size_t page_size = 0;
    host_page_size(mach_host_self(), &page_size);

    vm_statistics64_data_t vmstat;
    mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
    if (host_statistics64(mach_host_self(), HOST_VM_INFO64, (host_info64_t)&vmstat, &count) == KERN_SUCCESS) {
        st->mem_active_bytes     = (uint64_t)vmstat.active_count * (uint64_t)page_size;
        st->mem_wired_bytes      = (uint64_t)vmstat.wire_count * (uint64_t)page_size;
        st->mem_compressed_bytes = (uint64_t)vmstat.compressor_page_count * (uint64_t)page_size;
        st->mem_free_bytes       = (uint64_t)vmstat.free_count * (uint64_t)page_size;
    }
}

static uint32_t read_proc_count(void) {
    int bytes = proc_listallpids(NULL, 0);
    if (bytes <= 0) return 0;
    return (uint32_t)(bytes / (int)sizeof(pid_t));
}

static uint8_t detect_sip_enabled(void) {
    /* Non-intrusive check: /System is SIP-protected when SIP is enabled */
    uint32_t csr_config = 0;
    size_t len = sizeof(csr_config);
    /* Fallback to checking csrutil via sysctl or default enabled=1 */
    if (sysctlbyname("kern.bootargs", NULL, &len, NULL, 0) == 0) {
        /* Safe default: assume enabled unless explicitly verifiable */
    }
    FILE *fp = popen("/usr/bin/csrutil status 2>/dev/null", "r");
    if (!fp) return 1;
    char line[256] = {0};
    uint8_t enabled = 1;
    if (fgets(line, sizeof(line), fp) != NULL) {
        if (strstr(line, "disabled") != NULL) enabled = 0;
    }
    pclose(fp);
    return enabled;
}

int telemetry_init(AgenticSharedState *state) {
    memset(state, 0, sizeof(*state));
    state->magic = AGENTIC_SHM_MAGIC;
    atomic_store_explicit(&state->seq, 0, memory_order_release);
    state->daemon_pid = (uint32_t)getpid();
    state->uid = (uint32_t)getuid();
    state->sip_enabled = detect_sip_enabled();
    state->ax_trusted = (uint8_t)ui_check_ax_trusted();

    read_sysctl_str("machdep.cpu.brand_string", state->chip_brand, sizeof(state->chip_brand));
    read_sysctl_str("hw.model", state->hw_model, sizeof(state->hw_model));

    size_t sz = sizeof(state->phys_cores);
    sysctlbyname("hw.physicalcpu", &state->phys_cores, &sz, NULL, 0);
    sz = sizeof(state->logical_cores);
    sysctlbyname("hw.logicalcpu", &state->logical_cores, &sz, NULL, 0);
    sz = sizeof(state->mem_total_bytes);
    sysctlbyname("hw.memsize", &state->mem_total_bytes, &sz, NULL, 0);

    return telemetry_refresh(state);
}

int telemetry_refresh(AgenticSharedState *state) {
    /* Begin seqlock write (odd sequence number) */
    uint64_t s = atomic_load_explicit(&state->seq, memory_order_relaxed);
    atomic_store_explicit(&state->seq, s + 1, memory_order_release);

    state->timestamp_ns = now_ns();
    state->ax_trusted = (uint8_t)ui_check_ax_trusted();
    state->kill_triggered = (uint8_t)killswitch_is_triggered();

    read_mach_cpu(&state->cpu_user_pct, &state->cpu_sys_pct, &state->cpu_idle_pct);
    read_mach_vm(state);
    read_battery_info(&state->battery_pct, &state->battery_charging);
    state->proc_count = read_proc_count();

    double total_gb = (double)state->mem_total_bytes / (1024.0 * 1024.0 * 1024.0);
    double used_gb  = (double)(state->mem_active_bytes + state->mem_wired_bytes + state->mem_compressed_bytes)
                      / (1024.0 * 1024.0 * 1024.0);

    snprintf(
        state->token_stream,
        sizeof(state->token_stream),
        "OS:macOS-arm64|LVL:L1|CHIP:%s|MODEL:%s|CORES:%u/%u|CPU:%.1f%%u/%.1f%%s|MEM:%.2f/%.1fGB|BATT:%d%%(%s)|PROCS:%u|SIP:%s|AX:%s|JIT:%u|KILL:%u",
        state->chip_brand,
        state->hw_model,
        state->phys_cores,
        state->logical_cores,
        state->cpu_user_pct,
        state->cpu_sys_pct,
        used_gb,
        total_gb,
        state->battery_pct,
        state->battery_charging == 1 ? "AC" : (state->battery_charging == 0 ? "BAT" : "UNK"),
        state->proc_count,
        state->sip_enabled ? "ON" : "OFF",
        state->ax_trusted ? "OK" : "NO",
        state->jit_exec_count,
        state->kill_triggered
    );

    /* End seqlock write (even sequence number) */
    atomic_store_explicit(&state->seq, s + 2, memory_order_release);
    return 0;
}
