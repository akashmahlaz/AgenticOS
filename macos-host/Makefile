CC      := /usr/bin/clang
SWIFTC  := /usr/bin/swiftc
CFLAGS  := -std=c11 -O2 -Wall -Wextra -Werror -Iinclude
LDFLAGS := -framework CoreFoundation -framework IOKit -framework CoreGraphics -framework ApplicationServices -framework IOSurface

COMMON_SRC := src/mach_iokit_telemetry.c src/mach_vm_bridge.c src/jit_engine.c src/hid_ui_bridge.c src/iosurface_bridge.c src/shutdown.c
SWIFT_SRC  := ui/AgenticIPC.swift ui/AgenticBrain.swift ui/AgenticIntents.swift ui/AgenticHUD.swift

.PHONY: all app clean test

all: bin/agenticd bin/agenticctl bin/test_l1_native app

bin:
	mkdir -p bin

bin/agenticd: bin src/agenticd.c $(COMMON_SRC) include/agentic_shm.h
	$(CC) $(CFLAGS) src/agenticd.c $(COMMON_SRC) -o $@ $(LDFLAGS)

bin/agenticctl: bin src/agenticctl.c include/agentic_shm.h
	$(CC) $(CFLAGS) src/agenticctl.c -o $@

bin/test_l1_native: bin tests/test_l1_native.c $(COMMON_SRC) include/agentic_shm.h
	$(CC) $(CFLAGS) tests/test_l1_native.c $(COMMON_SRC) -o $@ $(LDFLAGS)

app: bin/AgenticOS.app/Contents/MacOS/AgenticHUD

bin/AgenticOS.app/Contents/MacOS/AgenticHUD: $(SWIFT_SRC) ui/Info.plist
	mkdir -p bin/AgenticOS.app/Contents/MacOS
	cp ui/Info.plist bin/AgenticOS.app/Contents/Info.plist
	$(SWIFTC) -O $(SWIFT_SRC) -o $@ -framework Cocoa -framework AVFoundation -framework Speech -framework ScreenCaptureKit -framework Vision -framework CoreServices -framework AppIntents -framework CoreVideo -framework CoreMedia -framework IOSurface -framework Security -framework Carbon -framework FoundationModels

test: all
	./bin/test_l1_native

clean:
	rm -rf bin /tmp/agenticos.sock /tmp/agenticos_state.mmap /tmp/agenticos_jit
