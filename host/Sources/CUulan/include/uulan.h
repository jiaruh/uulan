// C functions the Rust app (client/, which links UulanMac) exports for the Swift code.
// Implemented in client/src/mac/net_ffi.rs: the viewer's connection (uulan_core::net, shared
// with the Windows viewer), and in client/src/mac/mod.rs: the host's copied files. Strings are
// UTF-8; strings returned here are freed with uulan_free_string.
#ifndef UULAN_H
#define UULAN_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct UulanNet UulanNet;

enum {
    UULAN_EV_CURSOR_SHAPE = 1,  // a=id b=hot_x c=hot_y d=w e=h, data = straight-alpha BGRA
    UULAN_EV_CURSOR_SET = 2,    // a=id
    UULAN_EV_CLIPBOARD = 3,     // data = UTF-8 text
    UULAN_EV_PRIVACY = 4,       // a=state (P.privacyOff / On / Unsupported)
    UULAN_EV_STREAM_SIZE = 5,   // a=w b=h c=first frame id; sent right before that frame
    UULAN_EV_CLOSED = 6,        // data = reason (UTF-8); once, never after uulan_net_close
};

typedef void (*uulan_frame_cb)(void *ctx, const uint8_t *data, size_t len, uint32_t id, bool key);
typedef void (*uulan_event_cb)(void *ctx, uint32_t kind, uint32_t a, uint32_t b, uint32_t c, uint32_t d,
                               uint32_t e, const uint8_t *data, size_t len);
typedef void (*uulan_release_cb)(void *ctx);

void uulan_free_string(char *s);

/// Blocking connect. `params`: JSON {host, port, password, width, height, fps, kbps, hevc, audio,
/// clipboard, display_id, cursor_in_video, viewport_w, viewport_h}. NULL on failure, reason in *err.
UulanNet *uulan_net_connect(const char *params, char **err);
/// HelloAck as JSON (see net_ffi.rs).
char *uulan_net_info(const UulanNet *h);
/// Starts video; callbacks come from two threads until `release(ctx)`, which is called once.
/// `on_frame` runs on the receive thread: copy the frame, queue it and return.
void uulan_net_start(const UulanNet *h, void *ctx, uulan_frame_cb on_frame, uulan_event_cb on_event,
                     uulan_release_cb release);
/// Ends the session (no UULAN_EV_CLOSED follows). The handle stays valid until uulan_net_free.
void uulan_net_close(const UulanNet *h);
void uulan_net_free(UulanNet *h);

void uulan_net_key(const UulanNet *h, uint16_t scancode, bool down);
void uulan_net_mouse_move(const UulanNet *h, uint16_t x, uint16_t y);
void uulan_net_mouse_relative(const UulanNet *h, int32_t dx, int32_t dy);
void uulan_net_mouse_button(const UulanNet *h, uint8_t button, bool down, uint16_t x, uint16_t y, bool here);
void uulan_net_scroll(const UulanNet *h, int16_t dx, int16_t dy);
void uulan_net_release_all(const UulanNet *h);
void uulan_net_clipboard(const UulanNet *h, const char *text);
void uulan_net_viewport(const UulanNet *h, uint32_t w, uint32_t hgt);
void uulan_net_visible(const UulanNet *h, bool visible);
void uulan_net_privacy(const UulanNet *h, bool on);
void uulan_net_file_pull(const UulanNet *h);
void uulan_net_request_keyframe(const UulanNet *h, bool throttled);

void uulan_net_stats(const UulanNet *h, uint64_t *frames, uint64_t *bytes, uint64_t *rtt_us);
bool uulan_net_audio_format(const UulanNet *h, uint32_t *rate, uint16_t *channels);
/// Audio render thread: fills `n` interleaved samples, returns how many were real.
size_t uulan_net_audio_pop(const UulanNet *h, int16_t *out, size_t n, uint32_t prebuffer_ms);

#endif
