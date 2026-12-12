#define _DARWIN_C_SOURCE
#include "agentic_shm.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/mman.h>
#include <sys/event.h>
#include <sys/stat.h>

static int read_exact(int fd, void *buf, size_t n) {
    uint8_t *p = (uint8_t *)buf;
    size_t got = 0;
    while (got < n) {
        ssize_t r = read(fd, p + got, n - got);
        if (r < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        if (r == 0) return -1;
        got += (size_t)r;
    }
    return 0;
}

static int write_exact(int fd, const void *buf, size_t n) {
    const uint8_t *p = (const uint8_t *)buf;
    size_t sent = 0;
    while (sent < n) {
        ssize_t w = write(fd, p + sent, n - sent);
        if (w < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        sent += (size_t)w;
    }
    return 0;
}

static void send_reply(int fd, uint16_t opcode, uint16_t status, const void *payload, uint32_t len) {
    AgenticMsgHeader hdr;
    hdr.magic       = AGENTIC_IPC_MAGIC;
    hdr.opcode      = opcode;
    hdr.status      = status;
    hdr.payload_len = len;
    hdr.reserved    = 0;
    if (write_exact(fd, &hdr, sizeof(hdr)) == 0 && len > 0 && payload != NULL) {
        write_exact(fd, payload, len);
    }
}

static void handle_client(int cfd, AgenticSharedState *shm) {
    AgenticMsgHeader req;
    if (read_exact(cfd, &req, sizeof(req)) != 0) return;

    if (req.magic != AGENTIC_IPC_MAGIC || req.payload_len > AGENTIC_MAX_PAYLOAD) {
        const char *msg = "invalid_header";
        send_reply(cfd, req.opcode, STATUS_ERR_BAD_REQ, msg, (uint32_t)strlen(msg));
        return;
    }

    uint8_t *payload = NULL;
    if (req.payload_len > 0) {
        payload = (uint8_t *)malloc(req.payload_len + 1);
        if (!payload) {
            send_reply(cfd, req.opcode, STATUS_ERR_INTERNAL, NULL, 0);
            return;
        }
        if (read_exact(cfd, payload, req.payload_len) != 0) {
            free(payload);
            return;
        }
        payload[req.payload_len] = '\0';
    }

    switch (req.opcode) {
        case OP_PING: {
            const char *pong = "PONG:L1-macOS-arm64";
            send_reply(cfd, OP_PING, STATUS_OK, pong, (uint32_t)strlen(pong));
            break;
        }
        case OP_GET_TOKENS: {
            telemetry_refresh(shm);
            send_reply(cfd, OP_GET_TOKENS, STATUS_OK, shm->token_stream, (uint32_t)strlen(shm->token_stream));
            break;
        }
        case OP_GET_STATE: {
            telemetry_refresh(shm);
            send_reply(cfd, OP_GET_STATE, STATUS_OK, shm, (uint32_t)sizeof(*shm));
            break;
        }
        case OP_LIST_WINDOWS: {
            char buf[8192];
            int st = ui_list_windows(buf, sizeof(buf));
            send_reply(cfd, OP_LIST_WINDOWS, (uint16_t)st, buf, (uint32_t)strlen(buf));
            break;
        }
        case OP_MEM_READ: {
            if (req.payload_len != sizeof(AgenticMemReadReq) || !payload) {
                const char *err = "bad_mem_read_req";
                send_reply(cfd, OP_MEM_READ, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            AgenticMemReadReq mreq;
            memcpy(&mreq, payload, sizeof(mreq));
            uint8_t out[4096];
            char err[256] = {0};
            if (mreq.size > sizeof(out)) {
                const char *e = "max_mem_read_4096";
                send_reply(cfd, OP_MEM_READ, STATUS_ERR_BAD_REQ, e, (uint32_t)strlen(e));
                break;
            }
            int st = mach_vm_read_bytes(mreq.pid, mreq.address, out, mreq.size, err, sizeof(err));
            if (st == STATUS_OK) {
                send_reply(cfd, OP_MEM_READ, STATUS_OK, out, mreq.size);
            } else {
                send_reply(cfd, OP_MEM_READ, (uint16_t)st, err, (uint32_t)strlen(err));
            }
            break;
        }
        case OP_JIT_EXEC: {
            if (!payload || req.payload_len == 0) {
                const char *err = "empty_jit_source";
                send_reply(cfd, OP_JIT_EXEC, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            char jit_out[4096];
            char reply[4608];
            uint64_t compile_us = 0, exec_us = 0;
            int st = jit_compile_and_run((const char *)payload, req.payload_len, jit_out, sizeof(jit_out), &compile_us, &exec_us);
            if (st == STATUS_OK) {
                shm->jit_exec_count++;
                snprintf(reply, sizeof(reply), "compile_us=%llu|exec_us=%llu|out=%s",
                         (unsigned long long)compile_us, (unsigned long long)exec_us, jit_out);
                send_reply(cfd, OP_JIT_EXEC, STATUS_OK, reply, (uint32_t)strlen(reply));
            } else {
                send_reply(cfd, OP_JIT_EXEC, (uint16_t)st, jit_out, (uint32_t)strlen(jit_out));
            }
            break;
        }
        case OP_SHUTDOWN: {
            const char *ack = "SHUTDOWN_ACK";
            send_reply(cfd, OP_SHUTDOWN, STATUS_OK, ack, (uint32_t)strlen(ack));
            agentic_shutdown_request();
            break;
        }
        default: {
            const char *err = "unknown_opcode";
            send_reply(cfd, req.opcode, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
            break;
        }
    }

    free(payload);
}

int main(void) {
    agentic_shutdown_init();

    /* 1. Create zero-copy mmap shared state page */
    int shm_fd = open(AGENTIC_SHM_PATH, O_RDWR | O_CREAT | O_TRUNC, 0644);
    if (shm_fd < 0) {
        perror("open shm");
        return 1;
    }
    if (ftruncate(shm_fd, (off_t)sizeof(AgenticSharedState)) != 0) {
        perror("ftruncate shm");
        close(shm_fd);
        return 1;
    }
    AgenticSharedState *shm = (AgenticSharedState *)mmap(
        NULL, sizeof(AgenticSharedState), PROT_READ | PROT_WRITE, MAP_SHARED, shm_fd, 0
    );
    close(shm_fd);
    if (shm == MAP_FAILED) {
        perror("mmap shm");
        return 1;
    }
    telemetry_init(shm);

    /* 2. Bind Unix domain socket (Zero-MCP binary IPC) */
    unlink(AGENTIC_SOCK_PATH);
    int sfd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (sfd < 0) {
        perror("socket");
        return 1;
    }
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    strncpy(addr.sun_path, AGENTIC_SOCK_PATH, sizeof(addr.sun_path) - 1);
    if (bind(sfd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        perror("bind");
        close(sfd);
        return 1;
    }
    chmod(AGENTIC_SOCK_PATH, 0666);
    if (listen(sfd, 16) != 0) {
        perror("listen");
        close(sfd);
        return 1;
    }

    /* 3. Native Darwin kqueue event loop (socket accept + 250ms telemetry timer) */
    int kq = kqueue();
    if (kq < 0) {
        perror("kqueue");
        close(sfd);
        return 1;
    }

    struct kevent evs[2];
    EV_SET(&evs[0], sfd, EVFILT_READ, EV_ADD | EV_ENABLE, 0, 0, NULL);
    EV_SET(&evs[1], 1, EVFILT_TIMER, EV_ADD | EV_ENABLE, 0, 250, NULL); /* 250ms */
    if (kevent(kq, evs, 2, NULL, 0, NULL) < 0) {
        perror("kevent register");
        close(kq);
        close(sfd);
        return 1;
    }

    fprintf(stdout, "[agenticd] L1 macOS arm64 daemon online (pid=%d, sock=%s, shm=%s)\n",
            (int)getpid(), AGENTIC_SOCK_PATH, AGENTIC_SHM_PATH);
    fflush(stdout);

    struct kevent out_evs[4];
    while (!agentic_shutdown_requested()) {
        struct timespec timeout = { .tv_sec = 0, .tv_nsec = 250000000 };
        int n = kevent(kq, NULL, 0, out_evs, 4, &timeout);
        if (n < 0) {
            if (errno == EINTR) continue;
            perror("kevent wait");
            break;
        }
        for (int i = 0; i < n; i++) {
            if ((int)out_evs[i].ident == sfd && out_evs[i].filter == EVFILT_READ) {
                int cfd = accept(sfd, NULL, NULL);
                if (cfd >= 0) {
                    handle_client(cfd, shm);
                    close(cfd);
                }
            } else if (out_evs[i].filter == EVFILT_TIMER) {
                telemetry_refresh(shm);
            }
        }
    }

    telemetry_refresh(shm);
    close(kq);
    close(sfd);
    unlink(AGENTIC_SOCK_PATH);
    munmap(shm, sizeof(AgenticSharedState));
    fprintf(stdout, "[agenticd] Shutdown complete.\n");
    return 0;
}
