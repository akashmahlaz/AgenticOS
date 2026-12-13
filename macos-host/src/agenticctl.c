#include "agentic_shm.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/mman.h>

static int ipc_call(uint16_t opcode, const void *payload, uint32_t len, uint16_t *out_status, void *out_buf, size_t out_cap, uint32_t *out_len) {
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
    if (out_len) *out_len = rep.payload_len;

    size_t to_read = rep.payload_len < (out_cap - 1) ? rep.payload_len : (out_cap - 1);
    size_t got = 0;
    while (got < to_read) {
        ssize_t r = read(fd, (uint8_t *)out_buf + got, to_read - got);
        if (r <= 0) break;
        got += (size_t)r;
    }
    ((char *)out_buf)[got] = '\0';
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
        fprintf(stderr, "Usage: %s <ping|tokens|shm|windows|regions <pid>|ax <pid> [depth]|mouse <move|click|rclick> <x> <y>|key <text>|surface|jit <c_code>|kill>\n", argv[0]);
        return 1;
    }

    char buf[16384];
    uint16_t st = 0;
    uint32_t rlen = 0;

    if (strcmp(argv[1], "shm") == 0) {
        return read_shm_tokens();
    } else if (strcmp(argv[1], "ping") == 0) {
        if (ipc_call(OP_PING, NULL, 0, &st, buf, sizeof(buf), &rlen) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else if (strcmp(argv[1], "tokens") == 0) {
        if (ipc_call(OP_GET_TOKENS, NULL, 0, &st, buf, sizeof(buf), &rlen) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else if (strcmp(argv[1], "windows") == 0) {
        if (ipc_call(OP_LIST_WINDOWS, NULL, 0, &st, buf, sizeof(buf), &rlen) != 0) return 1;
        printf("%s", buf);
    } else if (strcmp(argv[1], "regions") == 0 && argc >= 3) {
        AgenticMemRegionsReq req = { .pid = atoi(argv[2]), .max_regions = 32 };
        if (ipc_call(OP_MEM_REGIONS, &req, sizeof(req), &st, buf, sizeof(buf), &rlen) != 0) return 1;
        printf("%s", buf);
    } else if (strcmp(argv[1], "ax") == 0 && argc >= 3) {
        AgenticAxTreeReq req = { .pid = atoi(argv[2]), .max_depth = (argc >= 4 ? (uint32_t)atoi(argv[3]) : 3) };
        if (ipc_call(OP_AX_TREE, &req, sizeof(req), &st, buf, sizeof(buf), &rlen) != 0) return 1;
        printf("%s", buf);
    } else if (strcmp(argv[1], "mouse") == 0 && argc >= 5) {
        uint32_t act = HID_MOUSE_MOVE;
        if (strcmp(argv[2], "click") == 0) act = HID_MOUSE_LEFT_CLICK;
        else if (strcmp(argv[2], "rclick") == 0) act = HID_MOUSE_RIGHT_CLICK;
        AgenticHidMouseReq req = { .action = act, .reserved = 0, .x = atof(argv[3]), .y = atof(argv[4]) };
        if (ipc_call(OP_HID_MOUSE, &req, sizeof(req), &st, buf, sizeof(buf), &rlen) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else if (strcmp(argv[1], "key") == 0 && argc >= 3) {
        size_t tlen = strlen(argv[2]);
        uint8_t pkt[sizeof(AgenticHidKeyReq) + 128];
        if (tlen > 128) tlen = 128;
        AgenticHidKeyReq req = { .keycode = 0, .text_len = (uint16_t)tlen, .reserved = 0, .flags = 0 };
        memcpy(pkt, &req, sizeof(req));
        memcpy(pkt + sizeof(req), argv[2], tlen);
        if (ipc_call(OP_HID_KEY, pkt, (uint32_t)(sizeof(req) + tlen), &st, buf, sizeof(buf), &rlen) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else if (strcmp(argv[1], "surface") == 0) {
        if (ipc_call(OP_DISPLAY_SURFACE, NULL, 0, &st, buf, sizeof(buf), &rlen) != 0) return 1;
        if (st == STATUS_OK && rlen == sizeof(AgenticSurfaceInfo)) {
            AgenticSurfaceInfo info;
            memcpy(&info, buf, sizeof(info));
            printf("IOSurfaceID=%u|size=%ux%u|bpr=%u|hz=%.1f\n",
                   info.surface_id, info.width, info.height, info.bytes_per_row, info.refresh_hz);
        } else {
            printf("[%u] %s\n", st, buf);
        }
    } else if (strcmp(argv[1], "jit") == 0 && argc >= 3) {
        if (ipc_call(OP_JIT_EXEC, argv[2], (uint32_t)strlen(argv[2]), &st, buf, sizeof(buf), &rlen) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else if (strcmp(argv[1], "kill") == 0) {
        if (ipc_call(OP_KILL, NULL, 0, &st, buf, sizeof(buf), &rlen) != 0) return 1;
        printf("[%u] %s\n", st, buf);
    } else {
        fprintf(stderr, "Unknown command: %s\n", argv[1]);
        return 1;
    }
    return 0;
}
