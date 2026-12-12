CC      := /usr/bin/clang
CFLAGS  := -std=c11 -O2 -Wall -Wextra -Werror -Iinclude
LDFLAGS := -framework CoreFoundation -framework IOKit -framework CoreGraphics -framework ApplicationServices

COMMON_SRC := src/mach_iokit_telemetry.c src/mach_vm_bridge.c src/jit_engine.c src/hid_ui_bridge.c src/killswitch.c

.PHONY: all clean test

all: bin/agenticd bin/agenticctl bin/test_l1_native

bin:
	mkdir -p bin

bin/agenticd: bin src/agenticd.c $(COMMON_SRC) include/agentic_shm.h
	$(CC) $(CFLAGS) src/agenticd.c $(COMMON_SRC) -o $@ $(LDFLAGS)

bin/agenticctl: bin src/agenticctl.c include/agentic_shm.h
	$(CC) $(CFLAGS) src/agenticctl.c -o $@

bin/test_l1_native: bin tests/test_l1_native.c $(COMMON_SRC) include/agentic_shm.h
	$(CC) $(CFLAGS) tests/test_l1_native.c $(COMMON_SRC) -o $@ $(LDFLAGS)

test: all
	./bin/test_l1_native

clean:
	rm -rf bin /tmp/agenticos.sock /tmp/agenticos_state.mmap /tmp/agenticos_jit
