#include "agentic_shm.h"

#include <signal.h>
#include <stdatomic.h>

static _Atomic int g_kill_flag = 0;

static void killswitch_sig_handler(int signo) {
    (void)signo;
    atomic_store_explicit(&g_kill_flag, 1, memory_order_release);
}

void killswitch_init(void) {
    atomic_store_explicit(&g_kill_flag, 0, memory_order_release);
    struct sigaction sa;
    sa.sa_handler = killswitch_sig_handler;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = 0;
    sigaction(SIGINT,  &sa, NULL);
    sigaction(SIGTERM, &sa, NULL);
    sigaction(SIGUSR1, &sa, NULL);
}

int killswitch_is_triggered(void) {
    return atomic_load_explicit(&g_kill_flag, memory_order_acquire);
}

void killswitch_trigger(void) {
    atomic_store_explicit(&g_kill_flag, 1, memory_order_release);
}
