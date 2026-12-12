#include "agentic_shm.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/mman.h>

static int ipc_call(uint16_t opcode, const void *payload, uint32_t len, uint16_t *out_status, char *out_buf, size_t out_cap) {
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

    AgenticMsgHeader hdr = {
        .magic = AGENTIC_IPC_MAGIC,
        .opcode = opcode,
        .status = 0,
        .payload_len = len,
        .reserved = 0
    };
    if (write(fd, &hdr, sizeof(hdr)) != (ssize_t)sizeof(hdr)) {
        close(fd);
        return -1;
    }
    if (len > 0 && payload && write(fd, payload, len) != (ssize_t)len) {
        close(fd);
        return -1;
    }

    AgenticMsgHeader rep;
    if (read(fd, &rep, sizeof(rep)) != (ssize_t)sizeof(rep)) {
        close(fd);
        return -1;
    }
    if (out_status) *out_status = rep.status;

    size_t to_read = rep.payload_len < (out_cap - 1) ? rep.payload_len : (out_cap - 1);
    size_t got = 0;
    while (got < to_read) {
        ssize_t r = read(fd, out_buf + got, to_read - got);
        if (r <= 0) break;
        got += (size_t)r;
    }
    out_buf[got] = '\0';
    close(fd);
    return 0;
}

static int read_shm_tokens(void) {
    int fd = open(AGENTIC_SHM_PATH, O_RDONLY);
    if (fd < 0) {
        perror("open shm");
        return 1;
    }
    const AgenticSharedState *shm = (const AgenticSharedState *)mmap(
        NULL, sizeof(AgenticSharedState), PROT_READ, MAP_SHARED, fd, 0
    );
    close(fd);
    if (shm == MAP_FAILED) {
        perror("mmap");
        return 1;
    }

    AgenticSharedState snap;
    for (int tries = 0; tries < 100; tries++) {
        uint64_t s1 = atomic_load_explicit(&shm->seq, memory_order_acquire);
        if (s1 & 1ULL) continue;
        memcpy(&snap, shm, sizeof(snap));
        uint64_t s2 = atomic_load_explicit(&shm->seq, memory_order_acquire);
        if (s1 == s2) break;
    }

    printf("%s\n", snap.token_stream);
    munmap((void *)shm, sizeof(AgenticSharedState));
    return 0;
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "Usage: %s <ping|tokens|shm|windows|jit <c_code>|shutdown>\n", argv[0]);
        return 1;
    }

    char buf[8192];
    uint16_t st = 0;

    if (strcmp(argv[1], "shm") == 0) {
        return read_shm_tokens();
    } else if (strcmp(argv[1], "ping") == 0) {
        if (ipc_call(OP_PING, NULL, 0, &st, buf, sizeof(buf)) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else if (strcmp(argv[1], "tokens") == 0) {
        if (ipc_call(OP_GET_TOKENS, NULL, 0, &st, buf, sizeof(buf)) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else if (strcmp(argv[1], "windows") == 0) {
        if (ipc_call(OP_LIST_WINDOWS, NULL, 0, &st, buf, sizeof(buf)) != 0) return 1;
        printf("%s", buf);
    } else if (strcmp(argv[1], "jit") == 0 && argc >= 3) {
        if (ipc_call(OP_JIT_EXEC, argv[2], (uint32_t)strlen(argv[2]), &st, buf, sizeof(buf)) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else if (strcmp(argv[1], "shutdown") == 0) {
        if (ipc_call(OP_SHUTDOWN, NULL, 0, &st, buf, sizeof(buf)) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else {
        fprintf(stderr, "Unknown command: %s\n", argv[1]);
        return 1;
    }
    return 0;
}
