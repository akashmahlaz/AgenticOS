#ifndef AGENTIC_SHM_H
#define AGENTIC_SHM_H

#include <stdint.h>
#include <stddef.h>
#include <stdatomic.h>

#define AGENTIC_SHM_MAGIC     0x41474E544F533031ULL /* "AGNTOS01" */
#define AGENTIC_IPC_MAGIC     0x41474950U           /* "AGIP" */
#define AGENTIC_SOCK_PATH     "/tmp/agenticos.sock"
#define AGENTIC_SHM_PATH      "/tmp/agenticos_state.mmap"
#define AGENTIC_MAX_TOKENS    1024
#define AGENTIC_MAX_PAYLOAD   (64 * 1024)

/* Binary IPC opcodes (Zero JSON-RPC / Zero MCP) */
typedef enum {
    OP_PING         = 0x01,
    OP_GET_STATE    = 0x02,
    OP_GET_TOKENS   = 0x03,
    OP_LIST_WINDOWS = 0x04,
    OP_MEM_READ     = 0x05,
    OP_JIT_EXEC     = 0x06,
    OP_SHUTDOWN     = 0xFF
} AgenticOpcode;

typedef enum {
    STATUS_OK           = 0,
    STATUS_ERR_BAD_REQ  = 1,
    STATUS_ERR_DENIED   = 2,
    STATUS_ERR_COMPILE  = 3,
    STATUS_ERR_DLOPEN   = 4,
    STATUS_ERR_MACH     = 5,
    STATUS_ERR_INTERNAL = 6
} AgenticStatus;

/* Fixed 16-byte binary IPC frame header */
typedef struct __attribute__((packed)) {
    uint32_t magic;
    uint16_t opcode;
    uint16_t status;
    uint32_t payload_len;
    uint32_t reserved;
} AgenticMsgHeader;

/* Request payload for OP_MEM_READ */
typedef struct __attribute__((packed)) {
    int32_t  pid;
    uint32_t size;
    uint64_t address;
} AgenticMemReadReq;

/* Lock-free seqlock shared memory state page (mmap'd at AGENTIC_SHM_PATH) */
typedef struct {
    uint64_t         magic;
    _Atomic uint64_t seq;           /* Even = consistent, Odd = writer active */
    uint64_t         timestamp_ns;
    uint32_t         daemon_pid;
    uint32_t         uid;
    uint8_t          sip_enabled;
    uint8_t          ax_trusted;
    uint8_t          reserved0;
    uint8_t          reserved1;

    /* Hardware & Mach Telemetry */
    char             chip_brand[64];
    char             hw_model[64];
    uint32_t         phys_cores;
    uint32_t         logical_cores;
    double           cpu_user_pct;
    double           cpu_sys_pct;
    double           cpu_idle_pct;

    uint64_t         mem_total_bytes;
    uint64_t         mem_active_bytes;
    uint64_t         mem_wired_bytes;
    uint64_t         mem_compressed_bytes;
    uint64_t         mem_free_bytes;

    int32_t          battery_pct;       /* -1 if unavailable */
    int32_t          battery_charging;  /* 1 = charging/AC, 0 = battery, -1 = unknown */
    uint32_t         proc_count;
    uint32_t         jit_exec_count;

    /* Compact machine-state token stream for direct LLM ingestion */
    char             token_stream[AGENTIC_MAX_TOKENS];
} AgenticSharedState;

/* Collector & Subsystem Prototypes */
int  telemetry_init(AgenticSharedState *state);
int  telemetry_refresh(AgenticSharedState *state);
int  mach_vm_read_bytes(int32_t pid, uint64_t addr, void *out_buf, uint32_t size, char *err_buf, size_t err_cap);
int  jit_compile_and_run(const char *c_source, size_t src_len, char *out_buf, size_t out_cap, uint64_t *compile_us, uint64_t *exec_us);
int  ui_list_windows(char *out_buf, size_t out_cap);
int  ui_check_ax_trusted(void);
void agentic_shutdown_init(void);
int  agentic_shutdown_requested(void);
void agentic_shutdown_request(void);

#endif /* AGENTIC_SHM_H */
