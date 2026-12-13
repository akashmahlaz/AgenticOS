#include "agentic_shm.h"

#include <stdio.h>
#include <string.h>
#include <unistd.h>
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
        if (layer != 0) continue;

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

static void ax_copy_str_attr(AXUIElementRef el, CFStringRef attr, char *buf, size_t cap) {
    buf[0] = '\0';
    CFTypeRef val = NULL;
    if (AXUIElementCopyAttributeValue(el, attr, &val) == kAXErrorSuccess && val) {
        if (CFGetTypeID(val) == CFStringGetTypeID()) {
            cfstr_to_cstr((CFStringRef)val, buf, cap);
        }
        CFRelease(val);
    }
}

static void ax_walk(AXUIElementRef el, uint32_t depth, uint32_t max_depth, char *out_buf, size_t out_cap, size_t *off, uint32_t *nodes) {
    if (!el || depth > max_depth || *off + 160 >= out_cap || *nodes >= 200) return;

    char role[64] = {0};
    char title[96] = {0};
    char desc[96] = {0};
    ax_copy_str_attr(el, kAXRoleAttribute, role, sizeof(role));
    ax_copy_str_attr(el, kAXTitleAttribute, title, sizeof(title));
    ax_copy_str_attr(el, kAXDescriptionAttribute, desc, sizeof(desc));

    CGPoint pos = CGPointZero;
    CGSize sz = CGSizeZero;
    CFTypeRef pos_val = NULL, sz_val = NULL;
    if (AXUIElementCopyAttributeValue(el, kAXPositionAttribute, &pos_val) == kAXErrorSuccess && pos_val) {
        AXValueGetValue((AXValueRef)pos_val, kAXValueTypeCGPoint, &pos);
        CFRelease(pos_val);
    }
    if (AXUIElementCopyAttributeValue(el, kAXSizeAttribute, &sz_val) == kAXErrorSuccess && sz_val) {
        AXValueGetValue((AXValueRef)sz_val, kAXValueTypeCGSize, &sz);
        CFRelease(sz_val);
    }

    int n = snprintf(
        out_buf + *off,
        out_cap - *off,
        "d=%u|role=%s|title=%s|desc=%s|rect=%.0f,%.0f,%.0fx%.0f\n",
        depth, role, title, desc, pos.x, pos.y, sz.width, sz.height
    );
    if (n > 0 && (size_t)n < out_cap - *off) {
        *off += (size_t)n;
        (*nodes)++;
    } else {
        return;
    }

    if (depth == max_depth) return;

    CFTypeRef children = NULL;
    if (AXUIElementCopyAttributeValue(el, kAXChildrenAttribute, &children) == kAXErrorSuccess && children) {
        if (CFGetTypeID(children) == CFArrayGetTypeID()) {
            CFArrayRef arr = (CFArrayRef)children;
            CFIndex cnt = CFArrayGetCount(arr);
            for (CFIndex i = 0; i < cnt && *off + 160 < out_cap && *nodes < 200; i++) {
                AXUIElementRef child = (AXUIElementRef)CFArrayGetValueAtIndex(arr, i);
                ax_walk(child, depth + 1, max_depth, out_buf, out_cap, off, nodes);
            }
        }
        CFRelease(children);
    }
}

int ui_dump_ax_tree(int32_t pid, uint32_t max_depth, char *out_buf, size_t out_cap) {
    if (!out_buf || out_cap == 0) return STATUS_ERR_BAD_REQ;
    if (!ui_check_ax_trusted()) {
        snprintf(out_buf, out_cap, "AX_NOT_TRUSTED: Grant Accessibility permission to Terminal/agenticd in System Settings -> Privacy & Security -> Accessibility\n");
        return STATUS_ERR_DENIED;
    }
    if (max_depth == 0 || max_depth > 8) max_depth = 3;

    AXUIElementRef app = AXUIElementCreateApplication((pid_t)pid);
    if (!app) {
        snprintf(out_buf, out_cap, "failed to create AXUIElement for pid=%d\n", pid);
        return STATUS_ERR_INTERNAL;
    }

    size_t off = 0;
    uint32_t nodes = 0;
    out_buf[0] = '\0';
    ax_walk(app, 0, max_depth, out_buf, out_cap, &off, &nodes);
    CFRelease(app);

    if (off == 0) {
        snprintf(out_buf, out_cap, "empty_ax_tree(pid=%d)\n", pid);
    }
    return STATUS_OK;
}

static int str_contains_ci(const char *hay, const char *needle) {
    if (!hay || !needle || !needle[0]) return 0;
    size_t nlen = strlen(needle);
    for (const char *p = hay; *p; p++) {
        if (strncasecmp(p, needle, nlen) == 0) return 1;
    }
    return 0;
}

static AXUIElementRef ax_find_element(AXUIElementRef el, const char *target, uint32_t depth, uint32_t *visited) {
    if (!el || depth > 8 || *visited > 400) return NULL;
    (*visited)++;

    char title[128] = {0}, desc[128] = {0}, role[64] = {0};
    ax_copy_str_attr(el, kAXTitleAttribute, title, sizeof(title));
    ax_copy_str_attr(el, kAXDescriptionAttribute, desc, sizeof(desc));
    ax_copy_str_attr(el, kAXRoleAttribute, role, sizeof(role));

    if (str_contains_ci(title, target) || str_contains_ci(desc, target) || str_contains_ci(role, target)) {
        CFRetain(el);
        return el;
    }

    CFTypeRef children = NULL;
    if (AXUIElementCopyAttributeValue(el, kAXChildrenAttribute, &children) == kAXErrorSuccess && children) {
        if (CFGetTypeID(children) == CFArrayGetTypeID()) {
            CFArrayRef arr = (CFArrayRef)children;
            CFIndex cnt = CFArrayGetCount(arr);
            for (CFIndex i = 0; i < cnt && *visited <= 400; i++) {
                AXUIElementRef child = (AXUIElementRef)CFArrayGetValueAtIndex(arr, i);
                AXUIElementRef found = ax_find_element(child, target, depth + 1, visited);
                if (found) {
                    CFRelease(children);
                    return found;
                }
            }
        }
        CFRelease(children);
    }
    return NULL;
}

int ui_ax_press(int32_t pid, const char *target, char *out_buf, size_t out_cap) {
    if (!ui_check_ax_trusted()) {
        snprintf(out_buf, out_cap, "AX_NOT_TRUSTED");
        return STATUS_ERR_DENIED;
    }
    AXUIElementRef app = AXUIElementCreateApplication((pid_t)pid);
    if (!app) {
        snprintf(out_buf, out_cap, "failed to attach AXUIElement for pid=%d", pid);
        return STATUS_ERR_INTERNAL;
    }
    uint32_t visited = 0;
    AXUIElementRef found = ax_find_element(app, target, 0, &visited);
    CFRelease(app);
    if (!found) {
        snprintf(out_buf, out_cap, "element '%s' not found in pid=%d (scanned %u nodes)", target, pid, visited);
        return STATUS_ERR_BAD_REQ;
    }
    AXError err = AXUIElementPerformAction(found, kAXPressAction);
    CFRelease(found);
    if (err != kAXErrorSuccess) {
        snprintf(out_buf, out_cap, "AXPress failed (err=%d) on '%s'", (int)err, target);
        return STATUS_ERR_INTERNAL;
    }
    snprintf(out_buf, out_cap, "HEADLESS_PRESS_OK(pid=%d, target=%s)", pid, target);
    return STATUS_OK;
}

int ui_ax_set_value(int32_t pid, const char *target, const char *value, char *out_buf, size_t out_cap) {
    if (!ui_check_ax_trusted()) {
        snprintf(out_buf, out_cap, "AX_NOT_TRUSTED");
        return STATUS_ERR_DENIED;
    }
    AXUIElementRef app = AXUIElementCreateApplication((pid_t)pid);
    if (!app) {
        snprintf(out_buf, out_cap, "failed to attach AXUIElement for pid=%d", pid);
        return STATUS_ERR_INTERNAL;
    }
    uint32_t visited = 0;
    AXUIElementRef found = ax_find_element(app, target, 0, &visited);
    CFRelease(app);
    if (!found) {
        snprintf(out_buf, out_cap, "element '%s' not found in pid=%d (scanned %u nodes)", target, pid, visited);
        return STATUS_ERR_BAD_REQ;
    }
    CFStringRef cf_val = CFStringCreateWithCString(kCFAllocatorDefault, value, kCFStringEncodingUTF8);
    AXError err = cf_val ? AXUIElementSetAttributeValue(found, kAXValueAttribute, cf_val) : kAXErrorFailure;
    if (cf_val) CFRelease(cf_val);
    CFRelease(found);
    if (err != kAXErrorSuccess) {
        snprintf(out_buf, out_cap, "AXSetValue failed (err=%d) on '%s'", (int)err, target);
        return STATUS_ERR_INTERNAL;
    }
    snprintf(out_buf, out_cap, "HEADLESS_SET_VALUE_OK(pid=%d, target=%s)", pid, target);
    return STATUS_OK;
}

int hid_mouse_actuate(uint32_t action, double x, double y, int dry_run, char *err_buf, size_t err_cap) {
    CGPoint pt = CGPointMake(x, y);
    CGEventRef ev1 = NULL, ev2 = NULL;

    switch (action) {
        case HID_MOUSE_MOVE:
            ev1 = CGEventCreateMouseEvent(NULL, kCGEventMouseMoved, pt, kCGMouseButtonLeft);
            break;
        case HID_MOUSE_LEFT_CLICK:
        case HID_MOUSE_DBL_CLICK:
            ev1 = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseDown, pt, kCGMouseButtonLeft);
            ev2 = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseUp,   pt, kCGMouseButtonLeft);
            break;
        case HID_MOUSE_RIGHT_CLICK:
            ev1 = CGEventCreateMouseEvent(NULL, kCGEventRightMouseDown, pt, kCGMouseButtonRight);
            ev2 = CGEventCreateMouseEvent(NULL, kCGEventRightMouseUp,   pt, kCGMouseButtonRight);
            break;
        default:
            snprintf(err_buf, err_cap, "unknown_mouse_action=%u", action);
            return STATUS_ERR_BAD_REQ;
    }

    if (!ev1) {
        snprintf(err_buf, err_cap, "CGEventCreateMouseEvent failed");
        return STATUS_ERR_INTERNAL;
    }

    if (!dry_run) {
        if (action == HID_MOUSE_DBL_CLICK && ev2) {
            CGEventSetIntegerValueField(ev1, kCGMouseEventClickState, 2);
            CGEventSetIntegerValueField(ev2, kCGMouseEventClickState, 2);
        }
        CGEventPost(kCGHIDEventTap, ev1);
        if (ev2) {
            usleep(15000);
            CGEventPost(kCGHIDEventTap, ev2);
        }
    }

    CFRelease(ev1);
    if (ev2) CFRelease(ev2);
    return STATUS_OK;
}

int hid_key_actuate(uint16_t keycode, uint64_t flags, const char *utf8_text, uint16_t text_len, int dry_run, char *err_buf, size_t err_cap) {
    CGEventRef down = CGEventCreateKeyboardEvent(NULL, (CGKeyCode)keycode, true);
    CGEventRef up   = CGEventCreateKeyboardEvent(NULL, (CGKeyCode)keycode, false);
    if (!down || !up) {
        if (down) CFRelease(down);
        if (up)   CFRelease(up);
        snprintf(err_buf, err_cap, "CGEventCreateKeyboardEvent failed");
        return STATUS_ERR_INTERNAL;
    }

    if (flags != 0) {
        CGEventSetFlags(down, (CGEventFlags)flags);
        CGEventSetFlags(up,   (CGEventFlags)flags);
    }

    if (utf8_text && text_len > 0) {
        UniChar uni[128];
        size_t n = text_len < 128 ? text_len : 128;
        for (size_t i = 0; i < n; i++) {
            uni[i] = (UniChar)(unsigned char)utf8_text[i];
        }
        CGEventKeyboardSetUnicodeString(down, (UniCharCount)n, uni);
        CGEventKeyboardSetUnicodeString(up,   (UniCharCount)n, uni);
    }

    if (!dry_run) {
        CGEventPost(kCGHIDEventTap, down);
        usleep(10000);
        CGEventPost(kCGHIDEventTap, up);
    }

    CFRelease(down);
    CFRelease(up);
    return STATUS_OK;
}
