#pragma once
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#define LL_NOEXCEPT noexcept
#else
#define LL_NOEXCEPT
#endif

// All calls, including close, belong to the opening MTA thread. No UI,
// networking, file access, screen or input APIs. All supplied buffers are
// borrowed only for the duration of the call. Output is owned by the caller.
typedef struct ll_h264_encoder ll_h264_encoder;
typedef struct ll_h264_config {
    uint32_t width, height, fps, bitrate, hardware;
} ll_h264_config;
typedef struct ll_h264_unit {
    size_t length;
    int64_t pts_100ns, duration_100ns;
    uint32_t keyframe, profile_level_id;
} ll_h264_unit;

enum {
    LL_H264_OK = 0,
    LL_H264_PENDING = 1, // No input credit / no output currently available.
    LL_H264_SMALL = 2,   // Metadata returned; pass a >=length output buffer.
    LL_H264_INVALID = 3, // Malformed caller parameters; input not consumed.
    LL_H264_FAILED = 4,  // Backend failed; handle must be closed and rebuilt.
    LL_H264_IN_USE = 5,  // Called from a different thread.
    LL_H264_BGRA = 1,
    LL_H264_NV12 = 2,
    LL_H264_MAX_UNIT = 2 * 1024 * 1024
};

int ll_h264_open(const ll_h264_config*, ll_h264_encoder**) LL_NOEXCEPT;
int ll_h264_close(ll_h264_encoder*) LL_NOEXCEPT;
// BGRA uses the first plane (opaque alpha ignored); NV12 uses Y then UV.
// Timestamp increments by 1/fps only when a frame is accepted.
int ll_h264_submit(ll_h264_encoder*, uint32_t format,
    const uint8_t* first, size_t first_length, size_t first_pitch,
    const uint8_t* second, size_t second_length, size_t second_pitch) LL_NOEXCEPT;
int ll_h264_receive(ll_h264_encoder*, uint8_t* dst, size_t capacity, ll_h264_unit*) LL_NOEXCEPT;
// Coalesces requests. Runs before the next accepted input.
int ll_h264_keyframe(ll_h264_encoder*) LL_NOEXCEPT;
// UTF-8 ASCII description from the last backend failure on this thread.
size_t ll_h264_error(char* dst, size_t capacity) LL_NOEXCEPT;

#ifdef __cplusplus
}
#endif
#undef LL_NOEXCEPT
