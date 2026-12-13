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
#include <signal.h>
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
        case OP_MEM_WRITE: {
            if (!payload || req.payload_len <= sizeof(AgenticMemWriteReq)) {
                const char *err = "bad_mem_write_req";
                send_reply(cfd, OP_MEM_WRITE, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            AgenticMemWriteReq wreq;
            memcpy(&wreq, payload, sizeof(wreq));
            if (req.payload_len != sizeof(AgenticMemWriteReq) + wreq.size) {
                const char *err = "mem_write_len_mismatch";
                send_reply(cfd, OP_MEM_WRITE, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            char err[256] = {0};
            int st = mach_vm_write_bytes(wreq.pid, wreq.address, payload + sizeof(AgenticMemWriteReq), wreq.size, err, sizeof(err));
            if (st == STATUS_OK) {
                const char *ok = "MEM_WRITE_OK";
                send_reply(cfd, OP_MEM_WRITE, STATUS_OK, ok, (uint32_t)strlen(ok));
            } else {
                send_reply(cfd, OP_MEM_WRITE, (uint16_t)st, err, (uint32_t)strlen(err));
            }
            break;
        }
        case OP_MEM_REGIONS: {
            if (req.payload_len != sizeof(AgenticMemRegionsReq) || !payload) {
                const char *err = "bad_mem_regions_req";
                send_reply(cfd, OP_MEM_REGIONS, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            AgenticMemRegionsReq rreq;
            memcpy(&rreq, payload, sizeof(rreq));
            char buf[16384];
            int st = mach_vm_list_regions(rreq.pid, rreq.max_regions, buf, sizeof(buf));
            send_reply(cfd, OP_MEM_REGIONS, (uint16_t)st, buf, (uint32_t)strlen(buf));
            break;
        }
        case OP_AX_TREE: {
            if (req.payload_len != sizeof(AgenticAxTreeReq) || !payload) {
                const char *err = "bad_ax_tree_req";
                send_reply(cfd, OP_AX_TREE, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            AgenticAxTreeReq areq;
            memcpy(&areq, payload, sizeof(areq));
            char buf[16384];
            int st = ui_dump_ax_tree(areq.pid, areq.max_depth, buf, sizeof(buf));
            send_reply(cfd, OP_AX_TREE, (uint16_t)st, buf, (uint32_t)strlen(buf));
            break;
        }
        case OP_AX_PRESS: {
            if (req.payload_len != sizeof(AgenticAxPressReq) || !payload) {
                const char *err = "bad_ax_press_req";
                send_reply(cfd, OP_AX_PRESS, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            AgenticAxPressReq preq;
            memcpy(&preq, payload, sizeof(preq));
            preq.target[sizeof(preq.target) - 1] = '\0';
            char buf[512];
            int st = ui_ax_press(preq.pid, preq.target, buf, sizeof(buf));
            send_reply(cfd, OP_AX_PRESS, (uint16_t)st, buf, (uint32_t)strlen(buf));
            break;
        }
        case OP_AX_SET_VAL: {
            if (req.payload_len != sizeof(AgenticAxSetValReq) || !payload) {
                const char *err = "bad_ax_set_val_req";
                send_reply(cfd, OP_AX_SET_VAL, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            AgenticAxSetValReq sreq;
            memcpy(&sreq, payload, sizeof(sreq));
            sreq.target[sizeof(sreq.target) - 1] = '\0';
            sreq.value[sizeof(sreq.value) - 1] = '\0';
            char buf[512];
            int st = ui_ax_set_value(sreq.pid, sreq.target, sreq.value, buf, sizeof(buf));
            send_reply(cfd, OP_AX_SET_VAL, (uint16_t)st, buf, (uint32_t)strlen(buf));
            break;
        }
        case OP_HID_MOUSE: {
            if (req.payload_len != sizeof(AgenticHidMouseReq) || !payload) {
                const char *err = "bad_hid_mouse_req";
                send_reply(cfd, OP_HID_MOUSE, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            AgenticHidMouseReq hreq;
            memcpy(&hreq, payload, sizeof(hreq));
            char err[256] = {0};
            int st = hid_mouse_actuate(hreq.action, hreq.x, hreq.y, 0, err, sizeof(err));
            if (st == STATUS_OK) {
                const char *ok = "HID_MOUSE_OK";
                send_reply(cfd, OP_HID_MOUSE, STATUS_OK, ok, (uint32_t)strlen(ok));
            } else {
                send_reply(cfd, OP_HID_MOUSE, (uint16_t)st, err, (uint32_t)strlen(err));
            }
            break;
        }
        case OP_HID_KEY: {
            if (!payload || req.payload_len < sizeof(AgenticHidKeyReq)) {
                const char *err = "bad_hid_key_req";
                send_reply(cfd, OP_HID_KEY, STATUS_ERR_BAD_REQ, err, (uint32_t)strlen(err));
                break;
            }
            AgenticHidKeyReq kreq;
            memcpy(&kreq, payload, sizeof(kreq));
            const char *txt = (kreq.text_len > 0 && req.payload_len >= sizeof(AgenticHidKeyReq) + kreq.text_len)
                              ? (const char *)(payload + sizeof(AgenticHidKeyReq))
                              : NULL;
            char err[256] = {0};
            int st = hid_key_actuate(kreq.keycode, kreq.flags, txt, kreq.text_len, 0, err, sizeof(err));
            if (st == STATUS_OK) {
                const char *ok = "HID_KEY_OK";
                send_reply(cfd, OP_HID_KEY, STATUS_OK, ok, (uint32_t)strlen(ok));
            } else {
                send_reply(cfd, OP_HID_KEY, (uint16_t)st, err, (uint32_t)strlen(err));
            }
            break;
        }
        case OP_DISPLAY_SURFACE: {
            AgenticSurfaceInfo sinfo;
            char err[256] = {0};
            int st = iosurface_init_shared_frame(&sinfo, err, sizeof(err));
            if (st == STATUS_OK) {
                send_reply(cfd, OP_DISPLAY_SURFACE, STATUS_OK, &sinfo, (uint32_t)sizeof(sinfo));
            } else {
                send_reply(cfd, OP_DISPLAY_SURFACE, (uint16_t)st, err, (uint32_t)strlen(err));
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
        case OP_KILL: {
            const char *ack = "SHUTDOWN_ACK";
            send_reply(cfd, OP_KILL, STATUS_OK, ack, (uint32_t)strlen(ack));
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
    signal(SIGPIPE, SIG_IGN);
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
    EV_SET(&evs[1], 1, EVFILT_TIMER, EV_ADD | EV_ENABLE, 0, 250, NULL);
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
    iosurface_cleanup();
    close(kq);
    close(sfd);
    unlink(AGENTIC_SOCK_PATH);
    munmap(shm, sizeof(AgenticSharedState));
    fprintf(stdout, "[agenticd] Clean shutdown.\n");
    return 0;
}
