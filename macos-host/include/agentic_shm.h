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
    OP_PING            = 0x01,
    OP_GET_STATE       = 0x02,
    OP_GET_TOKENS      = 0x03,
    OP_LIST_WINDOWS    = 0x04,
    OP_MEM_READ        = 0x05,
    OP_JIT_EXEC        = 0x06,
    OP_MEM_WRITE       = 0x07,
    OP_MEM_REGIONS     = 0x08,
    OP_AX_TREE         = 0x09,
    OP_HID_MOUSE       = 0x0A,
    OP_HID_KEY         = 0x0B,
    OP_DISPLAY_SURFACE = 0x0C,
    OP_AX_PRESS        = 0x0D,
    OP_AX_SET_VAL      = 0x0E,
    OP_KILL            = 0xFF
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

typedef enum {
    HID_MOUSE_MOVE        = 1,
    HID_MOUSE_LEFT_CLICK  = 2,
    HID_MOUSE_RIGHT_CLICK = 3,
    HID_MOUSE_DBL_CLICK   = 4
} HidMouseAction;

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

/* Request payload for OP_MEM_WRITE (followed immediately by `size` raw bytes) */
typedef struct __attribute__((packed)) {
    int32_t  pid;
    uint32_t size;
    uint64_t address;
} AgenticMemWriteReq;

/* Request payload for OP_MEM_REGIONS */
typedef struct __attribute__((packed)) {
    int32_t  pid;
    uint32_t max_regions;
} AgenticMemRegionsReq;

/* Request payload for OP_AX_TREE */
typedef struct __attribute__((packed)) {
    int32_t  pid;
    uint32_t max_depth;
} AgenticAxTreeReq;

/* Request payload for OP_AX_PRESS (headless background button click) */
typedef struct __attribute__((packed)) {
    int32_t  pid;
    char     target[128];
} AgenticAxPressReq;

/* Request payload for OP_AX_SET_VAL (headless background text/value set) */
typedef struct __attribute__((packed)) {
    int32_t  pid;
    char     target[128];
    char     value[256];
} AgenticAxSetValReq;

/* Request payload for OP_HID_MOUSE */
typedef struct __attribute__((packed)) {
    uint32_t action;
    uint32_t reserved;
    double   x;
    double   y;
} AgenticHidMouseReq;

/* Request payload for OP_HID_KEY (followed optionally by UTF-8 bytes if text_len > 0) */
typedef struct __attribute__((packed)) {
    uint16_t keycode;
    uint16_t text_len;
    uint32_t reserved;
    uint64_t flags;
} AgenticHidKeyReq;

/* Zero-copy IOSurface descriptor returned by OP_DISPLAY_SURFACE */
typedef struct __attribute__((packed)) {
    uint32_t surface_id;
    uint32_t width;
    uint32_t height;
    uint32_t bytes_per_row;
    double   refresh_hz;
} AgenticSurfaceInfo;

/* Lock-free seqlock shared memory state page (mmap'd at AGENTIC_SHM_PATH) */
typedef struct {
    uint64_t         magic;
    _Atomic uint64_t seq;           /* Even = consistent, Odd = writer active */
    uint64_t         timestamp_ns;
    uint32_t         daemon_pid;
    uint32_t         uid;
    uint8_t          sip_enabled;
    uint8_t          ax_trusted;
    uint8_t          kill_triggered;
    uint8_t          reserved0;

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

/* Subsystem Prototypes */
int  telemetry_init(AgenticSharedState *state);
int  telemetry_refresh(AgenticSharedState *state);

int  mach_vm_read_bytes(int32_t pid, uint64_t addr, void *out_buf, uint32_t size, char *err_buf, size_t err_cap);
int  mach_vm_write_bytes(int32_t pid, uint64_t addr, const void *in_buf, uint32_t size, char *err_buf, size_t err_cap);
int  mach_vm_list_regions(int32_t pid, uint32_t max_regions, char *out_buf, size_t out_cap);

int  jit_compile_and_run(const char *c_source, size_t src_len, char *out_buf, size_t out_cap, uint64_t *compile_us, uint64_t *exec_us);

int  ui_list_windows(char *out_buf, size_t out_cap);
int  ui_check_ax_trusted(void);
int  ui_dump_ax_tree(int32_t pid, uint32_t max_depth, char *out_buf, size_t out_cap);
int  ui_ax_press(int32_t pid, const char *target, char *out_buf, size_t out_cap);
int  ui_ax_set_value(int32_t pid, const char *target, const char *value, char *out_buf, size_t out_cap);
int  hid_mouse_actuate(uint32_t action, double x, double y, int dry_run, char *err_buf, size_t err_cap);
int  hid_key_actuate(uint16_t keycode, uint64_t flags, const char *utf8_text, uint16_t text_len, int dry_run, char *err_buf, size_t err_cap);

int  iosurface_init_shared_frame(AgenticSurfaceInfo *info, char *err_buf, size_t err_cap);
int  iosurface_verify_zero_copy(uint32_t surface_id, uint32_t expected_magic, char *err_buf, size_t err_cap);
void iosurface_cleanup(void);

void agentic_shutdown_init(void);
int  agentic_shutdown_requested(void);
void agentic_shutdown_request(void);

#endif /* AGENTIC_SHM_H */
