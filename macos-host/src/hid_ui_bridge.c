#include "agentic_shm.h"

#include <stdio.h>
#include <string.h>
#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>
#include <ApplicationServices/ApplicationServices.h>

int ui_check_ax_trusted(void) {
    return AXIsProcessTrusted() ? 1 : 0;
}

static void cfstr_to_cstr(CFStringRef s, char *buf, size_t cap) {
    if (!s || !CFStringGetCString(s, buf, (CFIndex)cap, kCFStringEncodingUTF8)) {
        snprintf(buf, cap, "");
    }
}

int ui_list_windows(char *out_buf, size_t out_cap) {
    if (!out_buf || out_cap == 0) return STATUS_ERR_BAD_REQ;
    out_buf[0] = '\0';

    CFArrayRef list = CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
        kCGNullWindowID
    );
    if (!list) {
        snprintf(out_buf, out_cap, "no_windows");
        return STATUS_OK;
    }

    CFIndex count = CFArrayGetCount(list);
    size_t off = 0;

    for (CFIndex i = 0; i < count && off + 128 < out_cap; i++) {
        CFDictionaryRef win = (CFDictionaryRef)CFArrayGetValueAtIndex(list, i);
        if (!win) continue;

        CFNumberRef layer_ref = CFDictionaryGetValue(win, kCGWindowLayer);
        int layer = 0;
        if (layer_ref) CFNumberGetValue(layer_ref, kCFNumberIntType, &layer);
        if (layer != 0) continue; /* Normal app windows only */

        CFNumberRef pid_ref = CFDictionaryGetValue(win, kCGWindowOwnerPID);
        CFNumberRef wid_ref = CFDictionaryGetValue(win, kCGWindowNumber);
        CFStringRef owner_ref = CFDictionaryGetValue(win, kCGWindowOwnerName);
        CFStringRef name_ref  = CFDictionaryGetValue(win, kCGWindowName);
        CFDictionaryRef bounds_ref = CFDictionaryGetValue(win, kCGWindowBounds);

        int pid = 0, wid = 0;
        if (pid_ref) CFNumberGetValue(pid_ref, kCFNumberIntType, &pid);
        if (wid_ref) CFNumberGetValue(wid_ref, kCFNumberIntType, &wid);

        char owner[128] = {0};
        char title[128] = {0};
        cfstr_to_cstr(owner_ref, owner, sizeof(owner));
        cfstr_to_cstr(name_ref, title, sizeof(title));

        CGRect rect = CGRectZero;
        if (bounds_ref) CGRectMakeWithDictionaryRepresentation(bounds_ref, &rect);

        int n = snprintf(
            out_buf + off,
            out_cap - off,
            "wid=%d|pid=%d|app=%s|title=%s|rect=%.0f,%.0f,%.0fx%.0f\n",
            wid,
            pid,
            owner,
            title,
            rect.origin.x,
            rect.origin.y,
            rect.size.width,
            rect.size.height
        );
        if (n > 0 && (size_t)n < out_cap - off) {
            off += (size_t)n;
        } else {
            break;
        }
    }

    CFRelease(list);
    if (off == 0) {
        snprintf(out_buf, out_cap, "no_visible_layer0_windows\n");
    }
    return STATUS_OK;
}
