#include "agentic_shm.h"

#include <signal.h>
#include <stdatomic.h>

static _Atomic int g_shutdown_flag = 0;

static void shutdown_sig_handler(int signo) {
    (void)signo;
    atomic_store_explicit(&g_shutdown_flag, 1, memory_order_release);
}

void agentic_shutdown_init(void) {
    atomic_store_explicit(&g_shutdown_flag, 0, memory_order_release);
    struct sigaction sa;
    sa.sa_handler = shutdown_sig_handler;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = 0;
    sigaction(SIGINT,  &sa, NULL);
    sigaction(SIGTERM, &sa, NULL);
    sigaction(SIGUSR1, &sa, NULL);
}

int agentic_shutdown_requested(void) {
    return atomic_load_explicit(&g_shutdown_flag, memory_order_acquire);
}

void agentic_shutdown_request(void) {
    atomic_store_explicit(&g_shutdown_flag, 1, memory_order_release);
}
