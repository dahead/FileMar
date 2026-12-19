// vptr – a virtual mouse for a wlroots compositor (sway), to drive filemar by script in a headless sway.
//
// A headless sway started with WLR_LIBINPUT_NO_DEVICES=1 has no input devices: `swaymsg seat … cursor` moves its
// cursor, but clients get no pointer events. vptr creates a virtual pointer (protocol
// wlr-virtual-pointer-unstable-v1), so the seat has a mouse while it runs, sends the commands and removes it again.
// Keys are sent with `wtype`.
//
// Build: make vptr (into target/tools/vptr; needs a C compiler, wayland-client and wayland-scanner).
//
// Usage: WAYLAND_DISPLAY=<test socket> vptr W H command...
//   W H              the output's size in pixels (the coordinates below are in output pixels)
//   move X Y         puts the pointer at X Y
//   click [l|r|m]    presses and releases a button (default l)
//   down [l|r|m]     presses a button (a drag: down, move…, up)
//   up [l|r|m]       releases it
//   scroll N         turns the wheel N notches (positive: down)
//   sleep MS         waits MS milliseconds
// Example: vptr 1600 1000 move 550 129 click sleep 400 move 610 388

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include "wlr-virtual-pointer-unstable-v1.h"

// Linux input event codes of the mouse buttons.
#define BTN_LEFT 0x110
#define BTN_RIGHT 0x111
#define BTN_MIDDLE 0x112
// Button states and the wheel's axis and source.
#define RELEASED 0
#define PRESSED 1
#define AXIS_VERTICAL 0
#define SOURCE_WHEEL 0
// How far one wheel notch scrolls (the usual 15 units of libinput).
#define NOTCH 15
// Pauses (microseconds): after creating the pointer, between press and release, after each command, before leaving.
#define SETTLE_US 100000
#define CLICK_US 60000
#define STEP_US 80000
#define LEAVE_US 150000

static struct zwlr_virtual_pointer_manager_v1 *manager;
static struct wl_seat *seat;

static void global(void *data, struct wl_registry *r, uint32_t name, const char *iface, uint32_t version) {
    (void)data;
    (void)version;
    if (!strcmp(iface, zwlr_virtual_pointer_manager_v1_interface.name))
        manager = wl_registry_bind(r, name, &zwlr_virtual_pointer_manager_v1_interface, 1);
    else if (!strcmp(iface, wl_seat_interface.name) && !seat)
        seat = wl_registry_bind(r, name, &wl_seat_interface, 1);
}

static void global_remove(void *data, struct wl_registry *r, uint32_t name) {
    (void)data;
    (void)r;
    (void)name;
}

static const struct wl_registry_listener registry_listener = {global, global_remove};

static uint32_t now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint32_t)(t.tv_sec * 1000 + t.tv_nsec / 1000000);
}

// The button an argument names ("l", "r" or "m"); 0 if it names none.
static uint32_t button_of(const char *arg) {
    if (!arg || arg[0] == 0 || arg[1] != 0)
        return 0;
    switch (arg[0]) {
    case 'l': return BTN_LEFT;
    case 'r': return BTN_RIGHT;
    case 'm': return BTN_MIDDLE;
    default: return 0;
    }
}

static int usage(void) {
    fprintf(stderr, "usage: vptr W H [move X Y | click|down|up [l|r|m] | scroll N | sleep MS]...\n");
    return 2;
}

int main(int argc, char **argv) {
    if (argc < 3)
        return usage();
    uint32_t width = (uint32_t)atoi(argv[1]), height = (uint32_t)atoi(argv[2]);
    if (width == 0 || height == 0)
        return usage();
    struct wl_display *display = wl_display_connect(NULL);
    if (!display) {
        fprintf(stderr, "vptr: cannot connect to the Wayland display\n");
        return 1;
    }
    struct wl_registry *registry = wl_display_get_registry(display);
    wl_registry_add_listener(registry, &registry_listener, NULL);
    wl_display_roundtrip(display);
    if (!manager) {
        fprintf(stderr, "vptr: the compositor offers no virtual pointers\n");
        return 1;
    }
    struct zwlr_virtual_pointer_v1 *p = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(manager, seat);
    wl_display_roundtrip(display);
    usleep(SETTLE_US);
    for (int i = 3; i < argc; i++) {
        const char *cmd = argv[i];
        const char *arg = i + 1 < argc ? argv[i + 1] : NULL;
        if (!strcmp(cmd, "move")) {
            if (i + 2 >= argc)
                return usage();
            uint32_t x = (uint32_t)atoi(argv[i + 1]), y = (uint32_t)atoi(argv[i + 2]);
            zwlr_virtual_pointer_v1_motion_absolute(p, now_ms(), x, y, width, height);
            i += 2;
        } else if (!strcmp(cmd, "click") || !strcmp(cmd, "down") || !strcmp(cmd, "up")) {
            uint32_t button = button_of(arg);
            if (button)
                i++;
            else
                button = BTN_LEFT;
            if (strcmp(cmd, "up")) {
                zwlr_virtual_pointer_v1_button(p, now_ms(), button, PRESSED);
                zwlr_virtual_pointer_v1_frame(p);
            }
            if (!strcmp(cmd, "click")) {
                wl_display_flush(display);
                usleep(CLICK_US);
            }
            if (strcmp(cmd, "down"))
                zwlr_virtual_pointer_v1_button(p, now_ms(), button, RELEASED);
        } else if (!strcmp(cmd, "scroll")) {
            if (!arg)
                return usage();
            int notches = atoi(arg);
            i++;
            zwlr_virtual_pointer_v1_axis_source(p, SOURCE_WHEEL);
            zwlr_virtual_pointer_v1_axis_discrete(p, now_ms(), AXIS_VERTICAL, wl_fixed_from_int(NOTCH * notches),
                                                  notches);
        } else if (!strcmp(cmd, "sleep")) {
            if (!arg)
                return usage();
            wl_display_flush(display);
            usleep((useconds_t)atoi(arg) * 1000);
            i++;
            continue;
        } else {
            fprintf(stderr, "vptr: unknown command %s\n", cmd);
            return usage();
        }
        zwlr_virtual_pointer_v1_frame(p);
        wl_display_flush(display);
        usleep(STEP_US);
    }
    wl_display_roundtrip(display);
    usleep(LEAVE_US);
    zwlr_virtual_pointer_v1_destroy(p);
    wl_display_roundtrip(display);
    wl_display_disconnect(display);
    return 0;
}
