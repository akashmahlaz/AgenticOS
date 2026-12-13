#include "agentic_shm.h"

#include <stdio.h>
#include <string.h>
#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>
#include <IOSurface/IOSurface.h>

static IOSurfaceRef g_shared_surface = NULL;

static void dict_set_i32(CFMutableDictionaryRef dict, CFStringRef key, int32_t value) {
    CFNumberRef num = CFNumberCreate(kCFAllocatorDefault, kCFNumberSInt32Type, &value);
    if (num) {
        CFDictionarySetValue(dict, key, num);
        CFRelease(num);
    }
}

int iosurface_init_shared_frame(AgenticSurfaceInfo *info, char *err_buf, size_t err_cap) {
    if (!info) return STATUS_ERR_BAD_REQ;
    memset(info, 0, sizeof(*info));

    /* Query primary Apple Silicon display geometry */
    CGDirectDisplayID main_disp = CGMainDisplayID();
    CGRect bounds = CGDisplayBounds(main_disp);
    uint32_t width  = (bounds.size.width  > 0) ? (uint32_t)bounds.size.width  : 1440;
    uint32_t height = (bounds.size.height > 0) ? (uint32_t)bounds.size.height : 900;
    double hz = 60.0;

    CGDisplayModeRef mode = CGDisplayCopyDisplayMode(main_disp);
    if (mode) {
        double r = CGDisplayModeGetRefreshRate(mode);
        if (r > 0.0) hz = r;
        CGDisplayModeRelease(mode);
    }

    if (g_shared_surface) {
        CFRelease(g_shared_surface);
        g_shared_surface = NULL;
    }

    /* Allocate a globally shareable zero-copy BGRA8 IOSurface in unified Apple Silicon memory */
    uint32_t bpp = 4;
    uint32_t bpr = ((width * bpp) + 63U) & ~63U; /* 64-byte cache-line aligned */
    uint32_t alloc_sz = bpr * height;

    CFMutableDictionaryRef props = CFDictionaryCreateMutable(
        kCFAllocatorDefault, 8, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks
    );
    if (!props) {
        snprintf(err_buf, err_cap, "CFDictionaryCreateMutable failed");
        return STATUS_ERR_INTERNAL;
    }

    dict_set_i32(props, kIOSurfaceWidth,          (int32_t)width);
    dict_set_i32(props, kIOSurfaceHeight,         (int32_t)height);
    dict_set_i32(props, kIOSurfaceBytesPerElement,(int32_t)bpp);
    dict_set_i32(props, kIOSurfaceBytesPerRow,    (int32_t)bpr);
    dict_set_i32(props, kIOSurfaceAllocSize,      (int32_t)alloc_sz);
    dict_set_i32(props, kIOSurfacePixelFormat,    (int32_t)0x42475241); /* 'BGRA' */

    g_shared_surface = IOSurfaceCreate(props);
    CFRelease(props);

    if (!g_shared_surface) {
        snprintf(err_buf, err_cap, "IOSurfaceCreate(%ux%u) failed", width, height);
        return STATUS_ERR_INTERNAL;
    }

    /* Stamp header canary pixel for zero-copy verification */
    if (IOSurfaceLock(g_shared_surface, 0, NULL) == kIOReturnSuccess) {
        uint32_t *base = (uint32_t *)IOSurfaceGetBaseAddress(g_shared_surface);
        if (base) {
            base[0] = 0xA6E17C05U;
        }
        IOSurfaceUnlock(g_shared_surface, 0, NULL);
    }

    info->surface_id    = (uint32_t)IOSurfaceGetID(g_shared_surface);
    info->width         = (uint32_t)IOSurfaceGetWidth(g_shared_surface);
    info->height        = (uint32_t)IOSurfaceGetHeight(g_shared_surface);
    info->bytes_per_row = (uint32_t)IOSurfaceGetBytesPerRow(g_shared_surface);
    info->refresh_hz    = hz;
    return STATUS_OK;
}

int iosurface_verify_zero_copy(uint32_t surface_id, uint32_t expected_magic, char *err_buf, size_t err_cap) {
    IOSurfaceRef ref = IOSurfaceLookup((IOSurfaceID)surface_id);
    if (!ref) {
        snprintf(err_buf, err_cap, "IOSurfaceLookup(%u) failed", surface_id);
        return STATUS_ERR_INTERNAL;
    }
    uint32_t got = 0;
    if (IOSurfaceLock(ref, kIOSurfaceLockReadOnly, NULL) == kIOReturnSuccess) {
        const uint32_t *base = (const uint32_t *)IOSurfaceGetBaseAddress(ref);
        if (base) got = base[0];
        IOSurfaceUnlock(ref, kIOSurfaceLockReadOnly, NULL);
    }
    CFRelease(ref);

    if (got != expected_magic) {
        snprintf(err_buf, err_cap, "IOSurface zero-copy mismatch: got 0x%x != 0x%x", got, expected_magic);
        return STATUS_ERR_INTERNAL;
    }
    return STATUS_OK;
}

void iosurface_cleanup(void) {
    if (g_shared_surface) {
        CFRelease(g_shared_surface);
        g_shared_surface = NULL;
    }
}
