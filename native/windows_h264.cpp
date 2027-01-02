#include "windows_h264.h"
#include "windows_h264_mf.h"
#include "windows_bgra_nv12.h"
#include <array>
#include <cstring>
#include <deque>
#include <limits>

using namespace linkloom_mf;
namespace {
thread_local std::array<char, 256> error{};
constexpr size_t kQueueLimit = 4;
constexpr size_t kParameterLimit = 8 * 1024;
void report(const char* message) noexcept {
    std::snprintf(error.data(), error.size(), "%s", message);
}
struct AccessUnit {
    ll_h264_unit info{};
    std::vector<uint8_t> bytes;
};
struct Start { size_t offset, size; };
Start startCode(const BYTE* bytes, size_t n, size_t from) {
    for (size_t pos = from; pos + 2 < n; ++pos) {
        if (bytes[pos] != 0 || bytes[pos+1] != 0) continue;
        if (bytes[pos+2] == 1) return {pos, 3};
        if (pos+3 < n && bytes[pos+2] == 0 && bytes[pos+3] == 1) return {pos, 4};
    }
    return {n, 0};
}
void parameterSet(std::vector<BYTE>& target, const BYTE* first, const BYTE* end) {
    const auto bytes = static_cast<size_t>(end - first);
    require(bytes > 1 && bytes <= kParameterLimit, "invalid H.264 parameter set length");
    target.assign({0, 0, 0, 1});
    target.insert(target.end(), first, end);
}
}

struct ll_h264_encoder {
    Foundation platform;
    Config config;
    Codec codec;
    DWORD thread = GetCurrentThreadId();
    bool failed = false;
    bool force = false;
    UINT32 submitted = 0;
    std::deque<AccessUnit> queue;
    std::vector<BYTE> sps, pps;
    uint32_t profile = 0;
    explicit ll_h264_encoder(const ll_h264_config& c)
        : config{c.hardware != 0, c.width, c.height, c.fps, c.bitrate, 0}, codec(config, false) {
        codec.start();
    }
    void parsed(IMFSample* s) {
        require(queue.size() < kQueueLimit, "H.264 output queue filled");
        ComPtr<IMFMediaBuffer> buffer;
        BYTE* data = nullptr;
        DWORD size = 0;
        check(s->GetTotalLength(&size), "H.264 output size");
        require(size > 4 && size <= LL_H264_MAX_UNIT, "H.264 access unit exceeded bounds");
        check(s->ConvertToContiguousBuffer(&buffer), "H.264 output buffer");
        check(buffer->Lock(&data, nullptr, nullptr), "lock H.264 output");
        struct ScopedUnlock {
            IMFMediaBuffer* buffer;
            ~ScopedUnlock() { buffer->Unlock(); }
        } unlock{buffer.Get()};
        auto start = startCode(data, size, 0);
        require(start.offset <= 3 && std::all_of(data, data + start.offset, [](BYTE b){ return b == 0; }),
                "backend did not produce Annex B");
        bool hasSps = false, hasPps = false, vcl = false, idr = false;
        while (start.size) {
            const auto header = start.offset + start.size;
            require(header < size && (data[header] & 0x80) == 0, "invalid H.264 NAL header");
            const auto next = startCode(data, size, header + 1);
            const auto type = data[header] & 0x1f;
            if (type == 7) {
                require(next.offset - header >= 4, "invalid H.264 SPS");
                parameterSet(sps, data + header, data + next.offset);
                profile = (static_cast<uint32_t>(data[header+1]) << 16) |
                          (static_cast<uint32_t>(data[header+2]) << 8) | data[header+3];
                hasSps = true;
            } else if (type == 8) {
                parameterSet(pps, data + header, data + next.offset);
                hasPps = true;
            } else if (type >= 1 && type <= 5) {
                vcl = true;
                idr |= type == 5;
            }
            start = next;
        }
        if (!vcl) return; // Cache configuration but don't send a zero-picture access unit.
        AccessUnit unit;
        if (idr) {
            require(!sps.empty() && !pps.empty(), "backend omitted H.264 SPS/PPS on IDR");
            // Send complete configuration with every keyframe. If a vendor
            // repeats just one set, repeat both before its access unit.
            if (!hasSps || !hasPps) {
                require(sps.size() + pps.size() <= LL_H264_MAX_UNIT - size, "H.264 access unit exceeded bounds");
                unit.bytes.insert(unit.bytes.end(), sps.begin(), sps.end());
                unit.bytes.insert(unit.bytes.end(), pps.begin(), pps.end());
            }
        }
        unit.bytes.insert(unit.bytes.end(), data, data + size);
        unit.info.length = unit.bytes.size();
        check(s->GetSampleTime(&unit.info.pts_100ns), "H.264 timestamp");
        // Some MFTs don't transfer sample duration. The configured cadence
        // defines the timestamp sequence, so reconstruct it when omitted.
        if (FAILED(s->GetSampleDuration(&unit.info.duration_100ns)) || unit.info.duration_100ns <= 0)
            unit.info.duration_100ns = 10'000'000 / config.fps;
        unit.info.keyframe = idr;
        unit.info.profile_level_id = profile;
        queue.push_back(std::move(unit));
    }
};

namespace {
int state(ll_h264_encoder* h) noexcept {
    if (!h) return LL_H264_INVALID;
    if (h->thread != GetCurrentThreadId()) return LL_H264_IN_USE;
    return h->failed ? LL_H264_FAILED : LL_H264_OK;
}
template<class Job>
int execute(ll_h264_encoder* h, Job job) noexcept {
    if (const auto status = state(h); status != LL_H264_OK) return status;
    try {
        return job();
    } catch (const std::exception& e) {
        report(e.what());
    } catch (...) {
        report("unexpected native H.264 error");
    }
    h->failed = true;
    h->queue.clear();
    return LL_H264_FAILED;
}
}

int ll_h264_open(const ll_h264_config* c, ll_h264_encoder** out) noexcept {
    if (!out) return LL_H264_INVALID;
    *out = nullptr;
    if (!c || c->width < 128 || c->width > 1920 || c->height < 128 || c->height > 1080 ||
        ((c->width | c->height) & 1) || c->fps < 1 || c->fps > 120 ||
        c->bitrate < 128'000 || c->bitrate > 60'000'000 || c->hardware > 1) return LL_H264_INVALID;
    try {
        *out = new ll_h264_encoder(*c);
        return LL_H264_OK;
    } catch (const std::exception& e) {
        report(e.what());
    } catch (...) {
        report("unexpected native H.264 startup error");
    }
    return LL_H264_FAILED;
}

int ll_h264_close(ll_h264_encoder* h) noexcept {
    if (!h || h->thread != GetCurrentThreadId()) return h ? LL_H264_IN_USE : LL_H264_INVALID;
    delete h;
    return LL_H264_OK;
}

int ll_h264_submit(ll_h264_encoder* h, uint32_t format,
                   const uint8_t* first, size_t n1, size_t p1,
                   const uint8_t* second, size_t n2, size_t p2) noexcept {
    return execute(h, [&]() -> int {
        const auto w = h->config.width, height = h->config.height;
        if (!first || (format != LL_H264_BGRA && format != LL_H264_NV12)) return LL_H264_INVALID;
        if (format == LL_H264_BGRA) {
            if (second || n2 || p2 || !bgra_nv12::shape(n1, p1, w * 4, height)) return LL_H264_INVALID;
        } else if (!second || !bgra_nv12::shape(n1, p1, w, height) || !bgra_nv12::shape(n2, p2, w, height / 2)) {
            return LL_H264_INVALID;
        }
        if (!h->queue.empty()) return LL_H264_PENDING;
        const auto receive = [h](IMFSample* s){ h->parsed(s); };
        h->codec.poll(receive);
        if (!h->queue.empty() || !h->codec.canSubmit()) return LL_H264_PENDING;
        require(h->submitted < (std::numeric_limits<UINT32>::max)(), "H.264 session reached timestamp limit");
        const auto pixels = w * height;
        const auto bytes = pixels + pixels / 2;
        ComPtr<IMFMediaBuffer> raw;
        check(MFCreateMemoryBuffer(bytes, &raw), "allocate NV12 input");
        BYTE* nv12 = nullptr;
        check(raw->Lock(&nv12, nullptr, nullptr), "lock NV12 input");
        bool valid = true;
        if (format == LL_H264_BGRA) {
            valid = bgra_nv12::convert({first, n1, p1}, {nv12, pixels, w},
                {nv12 + pixels, pixels / 2, w}, w, height);
        } else {
            for (size_t row = 0; row < height; ++row) std::memcpy(nv12 + row * w, first + row * p1, w);
            for (size_t row = 0; row < height / 2; ++row) std::memcpy(nv12 + pixels + row * w, second + row * p2, w);
        }
        check(raw->Unlock(), "unlock NV12 input");
        require(valid, "failed BGRA conversion");
        check(raw->SetCurrentLength(bytes), "length NV12 input");
        Sample sample;
        check(MFCreateSample(&sample), "create NV12 sample");
        check(sample->AddBuffer(raw.Get()), "attach NV12 input");
        const auto t = pts(h->config, h->submitted);
        check(sample->SetSampleTime(t), "H.264 input timestamp");
        check(sample->SetSampleDuration(pts(h->config, h->submitted + 1) - t), "H.264 input duration");
        h->codec.process(sample.Get(), receive, h->force);
        h->force = false;
        ++h->submitted;
        return LL_H264_OK;
    });
}

int ll_h264_receive(ll_h264_encoder* h, uint8_t* dst, size_t capacity, ll_h264_unit* out) noexcept {
    return execute(h, [&]() -> int {
        if (!out || (!dst && capacity)) return LL_H264_INVALID;
        *out = {};
        if (h->queue.empty()) h->codec.poll([h](IMFSample* s){ h->parsed(s); });
        if (h->queue.empty()) return LL_H264_PENDING;
        const auto& unit = h->queue.front();
        *out = unit.info;
        if (capacity < unit.bytes.size()) return LL_H264_SMALL;
        std::memcpy(dst, unit.bytes.data(), unit.bytes.size());
        h->queue.pop_front();
        return LL_H264_OK;
    });
}

int ll_h264_keyframe(ll_h264_encoder* h) noexcept {
    if (const auto status = state(h); status != LL_H264_OK) return status;
    h->force = true;
    return LL_H264_OK;
}

size_t ll_h264_error(char* dst, size_t capacity) noexcept {
    if (!dst || !capacity) return 0;
    const auto copied = (std::min)(capacity - 1, std::strlen(error.data()));
    std::memcpy(dst, error.data(), copied);
    dst[copied] = 0;
    return copied;
}
