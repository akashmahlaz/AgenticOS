#define _DARWIN_C_SOURCE
#include "agentic_shm.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <dlfcn.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>

typedef int (*agentic_jit_fn)(char *out_buf, size_t out_cap);

static uint64_t mono_us(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ULL + (uint64_t)ts.tv_nsec / 1000ULL;
}

static uint64_t jit_seq = 0;

int jit_compile_and_run(
    const char *c_source,
    size_t src_len,
    char *out_buf,
    size_t out_cap,
    uint64_t *compile_us,
    uint64_t *exec_us
) {
    if (!c_source || src_len == 0 || !out_buf || out_cap == 0) {
        return STATUS_ERR_BAD_REQ;
    }

    const char *jit_dir = "/tmp/agenticos_jit";
    mkdir(jit_dir, 0700);

    uint64_t id = ++jit_seq;
    char src_path[256];
    char dylib_path[256];
    char err_path[256];

    snprintf(src_path, sizeof(src_path), "%s/act_%d_%llu.c", jit_dir, (int)getpid(), (unsigned long long)id);
    snprintf(dylib_path, sizeof(dylib_path), "%s/act_%d_%llu.dylib", jit_dir, (int)getpid(), (unsigned long long)id);
    snprintf(err_path, sizeof(err_path), "%s/act_%d_%llu.err", jit_dir, (int)getpid(), (unsigned long long)id);

    FILE *fp = fopen(src_path, "wb");
    if (!fp) {
        snprintf(out_buf, out_cap, "failed to create JIT source file");
        return STATUS_ERR_INTERNAL;
    }
    fwrite(c_source, 1, src_len, fp);
    fclose(fp);

    uint64_t t0 = mono_us();

    char cmd[1024];
    snprintf(
        cmd,
        sizeof(cmd),
        "/usr/bin/clang -std=c11 -O2 -shared -fPIC -arch arm64 \"%s\" -o \"%s\" 2>\"%s\"",
        src_path,
        dylib_path,
        err_path
    );
    int rc = system(cmd);
    uint64_t t1 = mono_us();
    if (compile_us) *compile_us = t1 - t0;

    if (rc != 0) {
        FILE *ef = fopen(err_path, "rb");
        if (ef) {
            size_t n = fread(out_buf, 1, out_cap - 1, ef);
            out_buf[n] = '\0';
            fclose(ef);
        } else {
            snprintf(out_buf, out_cap, "clang failed with exit code %d", rc);
        }
        unlink(src_path);
        unlink(err_path);
        return STATUS_ERR_COMPILE;
    }

    void *handle = dlopen(dylib_path, RTLD_NOW | RTLD_LOCAL);
    if (!handle) {
        snprintf(out_buf, out_cap, "dlopen failed: %s", dlerror());
        unlink(src_path);
        unlink(dylib_path);
        unlink(err_path);
        return STATUS_ERR_DLOPEN;
    }

    agentic_jit_fn fn = (agentic_jit_fn)dlsym(handle, "agentic_action");
    if (!fn) {
        snprintf(out_buf, out_cap, "symbol 'agentic_action' not found: %s", dlerror());
        dlclose(handle);
        unlink(src_path);
        unlink(dylib_path);
        unlink(err_path);
        return STATUS_ERR_DLOPEN;
    }

    out_buf[0] = '\0';
    uint64_t t2 = mono_us();
    int fn_rc = fn(out_buf, out_cap);
    uint64_t t3 = mono_us();
    if (exec_us) *exec_us = t3 - t2;

    dlclose(handle);
    unlink(src_path);
    unlink(dylib_path);
    unlink(err_path);

    return (fn_rc == 0) ? STATUS_OK : STATUS_ERR_INTERNAL;
}
