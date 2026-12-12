#include "agentic_shm.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <assert.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/mman.h>
#include <sys/wait.h>

static int can_bind_unix_socket(void) {
    int s = socket(AF_UNIX, SOCK_STREAM, 0);
    if (s < 0) return 0;
    struct sockaddr_un a;
    memset(&a, 0, sizeof(a));
    a.sun_family = AF_UNIX;
    strncpy(a.sun_path, "/tmp/agenticos_probe.sock", sizeof(a.sun_path) - 1);
    unlink(a.sun_path);
    int ok = (bind(s, (struct sockaddr *)&a, sizeof(a)) == 0);
    unlink(a.sun_path);
    close(s);
    return ok;
}

static int ipc_request(uint16_t opcode, const void *payload, uint32_t len, uint16_t *out_status, void *out_buf, size_t out_cap, uint32_t *out_len) {
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;

    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    strncpy(addr.sun_path, AGENTIC_SOCK_PATH, sizeof(addr.sun_path) - 1);

    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }

    AgenticMsgHeader hdr = { AGENTIC_IPC_MAGIC, opcode, 0, len, 0 };
    if (write(fd, &hdr, sizeof(hdr)) != (ssize_t)sizeof(hdr)) { close(fd); return -1; }
    if (len > 0 && payload && write(fd, payload, len) != (ssize_t)len) { close(fd); return -1; }

    AgenticMsgHeader rep;
    if (read(fd, &rep, sizeof(rep)) != (ssize_t)sizeof(rep)) { close(fd); return -1; }
    if (out_status) *out_status = rep.status;
    if (out_len) *out_len = rep.payload_len;

    size_t to_read = rep.payload_len < out_cap ? rep.payload_len : out_cap;
    size_t got = 0;
    while (got < to_read) {
        ssize_t r = read(fd, (uint8_t *)out_buf + got, to_read - got);
        if (r <= 0) break;
        got += (size_t)r;
    }
    if (got < out_cap) ((char *)out_buf)[got] = '\0';
    close(fd);
    return 0;
}

int main(void) {
    printf("=== AgenticOS macOS L1 Native Test Suite (Pure C11, Zero Python) ===\n");

    /* 1. Direct Mach VM memory read */
    uint64_t canary = 0xDEADBEEFCAFEBABEULL;
    uint64_t read_back = 0;
    char err[256] = {0};
    int mv_rc = mach_vm_read_bytes((int32_t)getpid(), (uint64_t)(uintptr_t)&canary, &read_back, sizeof(read_back), err, sizeof(err));
    assert(mv_rc == STATUS_OK);
    assert(read_back == canary);
    printf("[PASS] 1. Mach VM direct memory read (0x%llx == 0x%llx)\n",
           (unsigned long long)read_back, (unsigned long long)canary);

    /* 2. Mach + IOKit hardware telemetry + zero-copy mmap seqlock */
    int shm_fd = open(AGENTIC_SHM_PATH, O_RDWR | O_CREAT | O_TRUNC, 0644);
    assert(shm_fd >= 0);
    assert(ftruncate(shm_fd, (off_t)sizeof(AgenticSharedState)) == 0);
    AgenticSharedState *shm = (AgenticSharedState *)mmap(
        NULL, sizeof(AgenticSharedState), PROT_READ | PROT_WRITE, MAP_SHARED, shm_fd, 0
    );
    close(shm_fd);
    assert(shm != MAP_FAILED);

    agentic_shutdown_init();
    assert(telemetry_init(shm) == 0);
    usleep(50000);
    assert(telemetry_refresh(shm) == 0);

    AgenticSharedState snap;
    for (int i = 0; i < 1000; i++) {
        uint64_t s1, s2;
        do {
            s1 = atomic_load_explicit(&shm->seq, memory_order_acquire);
            if (s1 & 1ULL) continue;
            memcpy(&snap, shm, sizeof(snap));
            s2 = atomic_load_explicit(&shm->seq, memory_order_acquire);
        } while (s1 != s2 || (s1 & 1ULL));
        assert(snap.magic == AGENTIC_SHM_MAGIC);
    }
    assert(snap.phys_cores > 0 && snap.mem_total_bytes > 0);
    printf("[PASS] 2. Mach/IOKit telemetry + zero-copy mmap seqlock (1000 reads)\n");
    printf("       Tokens: %s\n", snap.token_stream);
    munmap(shm, sizeof(AgenticSharedState));

    /* 3. Live arm64 JIT Code-as-Action (clang -> .dylib -> dlopen -> native exec) */
    const char *jit_code =
        "#include <stdio.h>\n"
        "#include <stddef.h>\n"
        "int agentic_action(char *out, size_t cap) {\n"
        "    long sum = 0;\n"
        "    for (long i = 1; i <= 1000; i++) sum += i;\n"
        "    snprintf(out, cap, \"arm64_jit_sum=%ld\", sum);\n"
        "    return 0;\n"
        "}\n";
    char jit_out[1024] = {0};
    uint64_t compile_us = 0, exec_us = 0;
    int jrc = jit_compile_and_run(jit_code, strlen(jit_code), jit_out, sizeof(jit_out), &compile_us, &exec_us);
    assert(jrc == STATUS_OK);
    assert(strstr(jit_out, "arm64_jit_sum=500500") != NULL);
    printf("[PASS] 3. Native arm64 JIT Code-as-Action -> %s (compile=%llu us, exec=%llu us)\n",
           jit_out, (unsigned long long)compile_us, (unsigned long long)exec_us);

    /* 4. CoreGraphics window enumeration */
    char win_buf[4096] = {0};
    assert(ui_list_windows(win_buf, sizeof(win_buf)) == STATUS_OK);
    assert(strlen(win_buf) > 0);
    printf("[PASS] 4. CoreGraphics window enumeration (%zu bytes, AX_trusted=%d)\n",
           strlen(win_buf), ui_check_ax_trusted());

    /* 5. Atomic shutdown signal */
    assert(agentic_shutdown_requested() == 0);
    agentic_shutdown_request();
    assert(agentic_shutdown_requested() == 1);
    printf("[PASS] 5. Atomic shutdown signal verified\n");

    /* 6. End-to-end agenticd daemon + binary AF_UNIX IPC (when permitted by OS sandbox) */
    if (can_bind_unix_socket()) {
        pid_t pid = fork();
        assert(pid >= 0);
        if (pid == 0) {
            execl("./bin/agenticd", "agenticd", (char *)NULL);
            _exit(127);
        }
        int ready = 0;
        for (int i = 0; i < 50; i++) {
            if (access(AGENTIC_SOCK_PATH, F_OK) == 0) { ready = 1; break; }
            usleep(50000);
        }
        assert(ready == 1);
        char buf[1024];
        uint16_t st = 0;
        uint32_t rlen = 0;
        assert(ipc_request(OP_PING, NULL, 0, &st, buf, sizeof(buf) - 1, &rlen) == 0);
        assert(st == STATUS_OK && strstr(buf, "PONG:L1-macOS-arm64") != NULL);
        assert(ipc_request(OP_SHUTDOWN, NULL, 0, &st, buf, sizeof(buf) - 1, &rlen) == 0);
        int wstatus = 0;
        waitpid(pid, &wstatus, 0);
        assert(WIFEXITED(wstatus) && WEXITSTATUS(wstatus) == 0);
        printf("[PASS] 6. Full agenticd kqueue daemon + binary AF_UNIX IPC\n");
    } else {
        printf("[INFO] 6. AF_UNIX bind restricted by sandbox; run ./bin/test_l1_native in local Terminal to exercise live daemon socket\n");
    }

    printf("=== NATIVE L1 VERIFICATION COMPLETE ===\n");
    return 0;
}
