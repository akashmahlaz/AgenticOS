#ifndef AGENTIC_ANDROID_LLMD_ABI_H
#define AGENTIC_ANDROID_LLMD_ABI_H

#include <stdint.h>
#include <stddef.h>
#include <stdatomic.h>

#define LLMD_SHM_MAGIC      0x41474E54414E4433ULL /* "AGNTAND3" */
#define LLMD_IPC_MAGIC      0x41474950U           /* "AGIP" (shared with macos-host) */
#define LLMD_SOCK_PATH      "/data/local/tmp/agentic_llmd.sock"
#define LLMD_SHM_PATH       "/data/local/tmp/agentic_llmd.mmap"
#define LLMD_MAX_TOKENS     1024
#define LLMD_MAX_PAYLOAD    (64 * 1024)

/* Wire-compatible binary opcodes (Zero JSON-RPC / Zero MCP) */
typedef enum {
    LLMD_OP_PING        = 0x01,
    LLMD_OP_GET_STATE   = 0x02,
    LLMD_OP_GET_TOKENS  = 0x03,
    LLMD_OP_MEM_READ    = 0x05,
    LLMD_OP_MEM_WRITE   = 0x07,
    LLMD_OP_MEM_MAPS    = 0x08,
    LLMD_OP_UINPUT_TAP  = 0x10,
    LLMD_OP_UINPUT_SWIPE= 0x11,
    LLMD_OP_UINPUT_KEY  = 0x12,
    LLMD_OP_DMABUF_GRAB = 0x13,
    LLMD_OP_SHUTDOWN    = 0xFF
} LlmdOpcode;

typedef struct __attribute__((packed)) {
    uint32_t magic;
    uint16_t opcode;
    uint16_t status;
    uint32_t payload_len;
    uint32_t reserved;
} LlmdMsgHeader;

typedef struct __attribute__((packed)) {
    int32_t  x;
    int32_t  y;
    uint32_t duration_ms;
} LlmdTapReq;

typedef struct __attribute__((packed)) {
    int32_t  x1;
    int32_t  y1;
    int32_t  x2;
    int32_t  y2;
    uint32_t duration_ms;
} LlmdSwipeReq;

typedef struct {
    uint64_t         magic;
    _Atomic uint64_t seq;
    uint64_t         timestamp_ns;
    uint32_t         daemon_pid;
    uint32_t         uid;
    uint8_t          selinux_enforcing;
    uint8_t          uinput_ready;
    uint8_t          zygisk_loaded;
    uint8_t          reserved0;

    uint32_t         cpu_cores;
    double           cpu_load_1m;
    uint64_t         mem_total_kb;
    uint64_t         mem_avail_kb;
    int32_t          battery_pct;
    int32_t          thermal_mc;        /* millidegrees Celsius */
    uint32_t         screen_w;
    uint32_t         screen_h;

    char             token_stream[LLMD_MAX_TOKENS];
} LlmdSharedState;

#endif /* AGENTIC_ANDROID_LLMD_ABI_H */
