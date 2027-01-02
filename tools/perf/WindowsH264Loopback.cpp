// Real, in-memory Media Foundation H.264 encode/decode with synthetic NV12.
// No screen, audio device, network, renderer or driver installation.
#define NOMINMAX
#include <windows.h>
#include <mfapi.h>
#include <mferror.h>
#include <mfidl.h>
#include <mftransform.h>
#include <codecapi.h>
#include <wmcodecdsp.h>
#include <strmif.h>
#include <wrl/client.h>
#include <algorithm>
#include <charconv>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

using Microsoft::WRL::ComPtr;
using Clock = std::chrono::steady_clock;
using Sample = ComPtr<IMFSample>;

static void check(HRESULT hr, const char* op) {
    if (FAILED(hr)) {
        char code[16];
        std::snprintf(code, sizeof(code), "0x%08lX", static_cast<unsigned long>(hr));
        throw std::runtime_error(std::string(op) + " " + code);
    }
}
static void require(bool yes, const char* reason) {
    if (!yes) throw std::runtime_error(reason);
}

class Foundation {
  public:
    Foundation() {
        check(CoInitializeEx(nullptr, COINIT_MULTITHREADED), "CoInitializeEx");
        const HRESULT hr = MFStartup(MF_VERSION, MFSTARTUP_FULL);
        if (FAILED(hr)) CoUninitialize();
        check(hr, "MFStartup");
    }
    ~Foundation() {
        MFShutdown();
        CoUninitialize();
    }
};

struct Config {
    bool hardware;
    UINT32 width;
    UINT32 height;
    UINT32 fps;
    UINT32 bitrate; // bits/s
    UINT32 frames;
};

static ComPtr<IMFMediaType> videoType(const Config& c, REFGUID subtype) {
    ComPtr<IMFMediaType> type;
    check(MFCreateMediaType(&type), "MFCreateMediaType");
    check(type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video), "major type");
    check(type->SetGUID(MF_MT_SUBTYPE, subtype), "subtype");
    check(MFSetAttributeSize(type.Get(), MF_MT_FRAME_SIZE, c.width, c.height), "frame size");
    check(MFSetAttributeRatio(type.Get(), MF_MT_FRAME_RATE, c.fps, 1), "frame rate");
    check(MFSetAttributeRatio(type.Get(), MF_MT_PIXEL_ASPECT_RATIO, 1, 1), "aspect");
    check(type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive), "interlace");
    return type;
}

struct Activations {
    IMFActivate** items = nullptr;
    UINT32 count = 0;
    ~Activations() {
        for (UINT32 i = 0; i < count; ++i) items[i]->Release();
        CoTaskMemFree(items);
    }
};

class Codec {
    ComPtr<IMFTransform> mft;
    ComPtr<IMFActivate> activation;
    ComPtr<IMFMediaEventGenerator> events;
    DWORD inId = 0;
    DWORD outId = 0;
    bool decoder;
    bool inputCredit = false;
    bool started = false;

    void reviseOutput() {
        for (DWORD i = 0; ; ++i) {
            ComPtr<IMFMediaType> type;
            check(mft->GetOutputAvailableType(outId, i, &type), "decoder NV12 output type");
            GUID subtype{};
            if (SUCCEEDED(type->GetGUID(MF_MT_SUBTYPE, &subtype)) && subtype == MFVideoFormat_NV12) {
                check(mft->SetOutputType(outId, type.Get(), 0), "decoder SetOutputType(NV12)");
                return;
            }
        }
    }

    Sample allocateOutput() {
        MFT_OUTPUT_STREAM_INFO info{};
        check(mft->GetOutputStreamInfo(outId, &info), "GetOutputStreamInfo");
        if (info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES)) {
            return {};
        }
        require(info.cbSize > 0 && info.cbSize <= 32u * 1024 * 1024, "invalid output allocation");
        ComPtr<IMFMediaBuffer> buffer;
        // MFCreateAlignedMemoryBuffer uses alignment-1, like MFT stream info.
        check(MFCreateAlignedMemoryBuffer(info.cbSize, info.cbAlignment, &buffer), "allocate output buffer");
        Sample sample;
        check(MFCreateSample(&sample), "allocate output sample");
        check(sample->AddBuffer(buffer.Get()), "attach output data");
        return sample;
    }

    using Receive = std::function<void(IMFSample*)>;
    bool output(const Receive& receive) {
        Sample caller = allocateOutput();
        MFT_OUTPUT_DATA_BUFFER data{};
        data.dwStreamID = outId;
        data.pSample = caller.Get();
        DWORD status = 0;
        const HRESULT hr = mft->ProcessOutput(0, 1, &data, &status);
        if (data.pEvents) data.pEvents->Release();
        Sample result;
        if (data.pSample != caller.Get()) result.Attach(data.pSample);
        else result = std::move(caller);
        if (hr == MF_E_TRANSFORM_NEED_MORE_INPUT) return false;
        if (hr == MF_E_TRANSFORM_STREAM_CHANGE && decoder) {
            reviseOutput();
            return true;
        }
        check(hr, decoder ? "decode ProcessOutput" : "encode ProcessOutput");
        if (result) receive(result.Get());
        return true;
    }

    MediaEventType event() {
        const auto expiry = Clock::now() + std::chrono::seconds(5);
        while (Clock::now() < expiry) {
            ComPtr<IMFMediaEvent> item;
            const HRESULT hr = events->GetEvent(MF_EVENT_FLAG_NO_WAIT, &item);
            if (hr == MF_E_NO_EVENTS_AVAILABLE) {
                SwitchToThread();
                continue;
            }
            check(hr, "MFT GetEvent");
            HRESULT eventResult = S_OK;
            check(item->GetStatus(&eventResult), "event GetStatus");
            check(eventResult, "MFT event status");
            MediaEventType type{};
            check(item->GetType(&type), "event GetType");
            return type;
        }
        throw std::runtime_error("MFT timed out waiting for input or output (5 s)");
    }

    HRESULT property(REFGUID key, VARIANT value) {
        ComPtr<ICodecAPI> api;
        const HRESULT hr = mft.As(&api);
        return FAILED(hr) ? hr : api->SetValue(&key, &value);
    }

  public:
    bool lowLatency = false;
    bool noBFrames = false;
    bool cbr = false;
    std::wstring hardwareName;
    void requestKeyframe() {
        VARIANT value{};
        value.vt = VT_UI4;
        value.ulVal = 1;
        check(property(CODECAPI_AVEncVideoForceKeyFrame, value), "request keyframe");
    }

    Codec(const Config& c, bool decoder) : decoder(decoder) {
        if (!decoder && c.hardware) {
            MFT_REGISTER_TYPE_INFO output{MFMediaType_Video, MFVideoFormat_H264};
            Activations available;
            check(MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
                           nullptr, &output, &available.items, &available.count), "MFTEnumEx(H264/hardware)");
            require(available.count != 0, "no hardware H.264 encoder registered");
            // Never silently substitute the Microsoft software encoder for a hardware request.
            activation = available.items[0];
            WCHAR* label = nullptr;
            UINT32 count = 0;
            if (SUCCEEDED(activation->GetAllocatedString(MFT_FRIENDLY_NAME_Attribute, &label, &count))) {
                hardwareName.assign(label, count);
                CoTaskMemFree(label);
            }
            check(activation->ActivateObject(IID_PPV_ARGS(&mft)), "activate hardware H.264 encoder");
        } else {
            check(CoCreateInstance(decoder ? __uuidof(CMSH264DecoderMFT) : __uuidof(CMSH264EncoderMFT),
                                   nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&mft)),
                  decoder ? "create Microsoft H.264 decoder" : "create Microsoft H.264 encoder");
        }
        ComPtr<IMFAttributes> attrs;
        bool latencyAttribute = false;
        if (SUCCEEDED(mft->GetAttributes(&attrs))) {
            latencyAttribute = SUCCEEDED(attrs->SetUINT32(MF_LOW_LATENCY, TRUE));
            UINT32 async = 0;
            if (SUCCEEDED(attrs->GetUINT32(MF_TRANSFORM_ASYNC, &async)) && async) {
                check(attrs->SetUINT32(MF_TRANSFORM_ASYNC_UNLOCK, TRUE), "unlock asynchronous MFT");
                check(mft.As(&events), "query asynchronous events");
            }
        }
        const HRESULT streams = mft->GetStreamIDs(1, &inId, 1, &outId);
        if (streams != E_NOTIMPL) check(streams, "GetStreamIDs");
        VARIANT low{};
        low.vt = VT_BOOL;
        low.boolVal = VARIANT_TRUE;
        const bool latencyProperty = SUCCEEDED(property(CODECAPI_AVLowLatencyMode, low));
        lowLatency = decoder ? latencyAttribute : latencyProperty;
        auto encoded = videoType(c, MFVideoFormat_H264);
        if (decoder) {
            check(mft->SetInputType(inId, encoded.Get(), 0), "decoder set H.264 input");
            reviseOutput();
        } else {
            VARIANT b{};
            b.vt = VT_UI4;
            b.ulVal = 0;
            noBFrames = SUCCEEDED(property(CODECAPI_AVEncMPVDefaultBPictureCount, b));
            VARIANT mode{};
            mode.vt = VT_UI4;
            mode.ulVal = eAVEncCommonRateControlMode_CBR;
            cbr = SUCCEEDED(property(CODECAPI_AVEncCommonRateControlMode, mode));
            check(encoded->SetUINT32(MF_MT_AVG_BITRATE, c.bitrate), "bitrate");
            check(encoded->SetUINT32(MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base), "H.264 Baseline");
            check(mft->SetOutputType(outId, encoded.Get(), 0), "encoder set H.264 output");
            auto raw = videoType(c, MFVideoFormat_NV12);
            check(mft->SetInputType(inId, raw.Get(), 0), "encoder set NV12 input");
        }
    }

    ~Codec() {
        if (started) mft->ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        if (activation) activation->ShutdownObject();
    }

    void start() {
        check(mft->ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0), "begin streaming");
        check(mft->ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0), "start stream");
        started = true;
    }

    void process(IMFSample* input, const Receive& receive) {
        if (events) {
            while (!inputCredit) {
                switch (event()) {
                    case METransformNeedInput: inputCredit = true; break;
                    case METransformHaveOutput: output(receive); break;
                    default: break;
                }
            }
        }
        HRESULT hr = mft->ProcessInput(inId, input, 0);
        if (hr == MF_E_NOTACCEPTING && !events) {
            while (output(receive)) {}
            hr = mft->ProcessInput(inId, input, 0);
        }
        check(hr, decoder ? "decode ProcessInput" : "encode ProcessInput");
        inputCredit = false;
        if (!events) while (output(receive)) {}
    }

    void drain(const Receive& receive) {
        check(mft->ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, inId), "end stream");
        check(mft->ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0), "drain");
        if (!events) {
            while (output(receive)) {}
            return;
        }
        for (;;) {
            switch (event()) {
                case METransformHaveOutput: output(receive); break;
                case METransformDrainComplete: return;
                default: break;
            }
        }
    }
};

static LONGLONG pts(const Config& c, UINT32 index) {
    return static_cast<LONGLONG>(index) * 10'000'000 / c.fps;
}

// High-contrast moving tiles with varying chroma, not a static image.
static BYTE luma(UINT32 x, UINT32 y, UINT32 frame) {
    return ((x / 64 + y / 64 + frame / 2) & 1) ? 192 : 48;
}

static Sample makeInput(const Config& c, UINT32 index) {
    const DWORD pixels = c.width * c.height;
    const DWORD size = pixels + pixels / 2;
    ComPtr<IMFMediaBuffer> buffer;
    check(MFCreateMemoryBuffer(size, &buffer), "allocate input NV12");
    BYTE* bytes = nullptr;
    check(buffer->Lock(&bytes, nullptr, nullptr), "lock input buffer");
    for (UINT32 y = 0; y < c.height; ++y) {
        for (UINT32 x = 0; x < c.width; ++x) bytes[y * c.width + x] = luma(x, y, index);
    }
    for (DWORD i = pixels; i < size; i += 2) {
        bytes[i] = static_cast<BYTE>(88 + index % 20);
        bytes[i + 1] = static_cast<BYTE>(166 - index % 20);
    }
    check(buffer->Unlock(), "unlock input buffer");
    check(buffer->SetCurrentLength(size), "set input buffer length");
    Sample sample;
    check(MFCreateSample(&sample), "create input sample");
    check(sample->AddBuffer(buffer.Get()), "attach input NV12");
    check(sample->SetSampleTime(pts(c, index)), "input timestamp");
    check(sample->SetSampleDuration(pts(c, index + 1) - pts(c, index)), "input duration");
    return sample;
}

static BYTE decodedPixel(IMFSample* sample) {
    ComPtr<IMFMediaBuffer> buffer;
    check(sample->GetBufferByIndex(0, &buffer), "get decoded buffer");
    ComPtr<IMF2DBuffer> two;
    if (SUCCEEDED(buffer.As(&two))) {
        BYTE* row = nullptr;
        LONG stride = 0;
        check(two->Lock2D(&row, &stride), "lock decoded 2D frame");
        const BYTE pixel = row[24 * stride + 24];
        check(two->Unlock2D(), "unlock decoded 2D frame");
        return pixel;
    }
    // The Microsoft decoder normally returns IMF2DBuffer. Top-left luma
    // also works on a contiguous NV12 sample without using implicit pitch.
    BYTE* bytes = nullptr;
    DWORD length = 0;
    check(buffer->Lock(&bytes, nullptr, &length), "lock decoded NV12");
    const BYTE pixel = length ? bytes[0] : 0;
    check(buffer->Unlock(), "unlock decoded NV12");
    require(length != 0, "invalid decoded NV12 sample");
    return pixel;
}

static unsigned idrs(IMFSample* sample, DWORD& bytes, HANDLE dump) {
    ComPtr<IMFMediaBuffer> buffer;
    check(sample->ConvertToContiguousBuffer(&buffer), "contiguous H.264 buffer");
    BYTE* data = nullptr;
    check(buffer->Lock(&data, nullptr, &bytes), "lock H.264 bytes");
    unsigned count = 0;
    // Both Annex B three- and four-byte start codes share this suffix.
    for (DWORD i = 2; i + 1 < bytes; ++i) {
        if (data[i - 2] == 0 && data[i - 1] == 0 && data[i] == 1 && (data[i + 1] & 31) == 5) ++count;
    }
    DWORD written = 0;
    const bool saved = dump == INVALID_HANDLE_VALUE ||
                       (WriteFile(dump, data, bytes, &written, nullptr) && written == bytes);
    check(buffer->Unlock(), "unlock H.264 bytes");
    require(saved, "could not write complete synthetic H.264 sample");
    return count;
}

class OutputFile {
  public:
    HANDLE file = INVALID_HANDLE_VALUE;
    explicit OutputFile(const char* path) {
        if (!path) return;
        file = CreateFileA(path, GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
        require(file != INVALID_HANDLE_VALUE, "cannot create synthetic H.264 output (path must not exist)");
    }
    ~OutputFile() { if (file != INVALID_HANDLE_VALUE) CloseHandle(file); }
};

static void run(const Config& c, const char* path, bool recover) {
    Foundation mf;
    Codec encoder(c, false);
    Codec decoder(c, true);
    encoder.start();
    decoder.start();
    OutputFile dump(path);
    std::printf("encoder=%s ", c.hardware ? "hardware" : "Microsoft software");
    if (!encoder.hardwareName.empty()) std::printf("mft=%ls ", encoder.hardwareName.c_str());
    std::printf("decoder=Microsoft software NV12 low_latency(enc/dec)=%d/%d no_b_frames=%d cbr=%d\n",
                encoder.lowLatency, decoder.lowLatency, encoder.noBFrames, encoder.cbr);
    // Keep the benchmark's working set bounded at either test resolution.
    // Allocate a fresh sample only as it reaches the encoder; latency starts
    // after pattern generation, while overall throughput includes it.
    std::vector<Clock::time_point> submitted(c.frames);
    std::vector<bool> decoded(c.frames);
    std::vector<double> latency;
    latency.reserve(c.frames);
    UINT32 encoded = 0;
    std::uint64_t totalBytes = 0;
    unsigned keyframes = 0;
    const UINT32 resume = recover ? c.frames / 2 : 0;
    bool resumed = false;
    const auto receive = [&](IMFSample* s) {
        LONGLONG time = -1;
        check(s->GetSampleTime(&time), "decoded timestamp");
        require(time >= 0 && time <= pts(c, c.frames - 1), "decoded timestamp outside input");
        const auto index = static_cast<UINT32>((time * c.fps + 5'000'000) / 10'000'000);
        require(index < c.frames && !decoded[index], "duplicated decoded frame");
        const int pixel = decodedPixel(s);
        require(std::abs(pixel - luma(0, 0, index)) < 28, "decoded luma did not match source pattern");
        decoded[index] = true;
        latency.push_back(std::chrono::duration<double, std::milli>(Clock::now() - submitted[index]).count());
    };
    const auto forward = [&](IMFSample* s) {
        DWORD n = 0;
        const auto slices = idrs(s, n, dump.file);
        keyframes += slices;
        LONGLONG timestamp = -1;
        check(s->GetSampleTime(&timestamp), "encoded timestamp");
        require(n != 0, "empty H.264 output");
        totalBytes += n;
        ++encoded;
        if (recover && timestamp < pts(c, resume)) return;
        if (recover && !resumed) {
            require(timestamp == pts(c, resume) && slices != 0, "requested frame was not an IDR");
            resumed = true;
        }
        decoder.process(s, receive);
    };
    const auto start = Clock::now();
    for (UINT32 i = 0; i < c.frames; ++i) {
        if (recover && i == resume) encoder.requestKeyframe();
        const auto sample = makeInput(c, i);
        submitted[i] = Clock::now();
        encoder.process(sample.Get(), forward);
    }
    const size_t decodedBeforeDrain = latency.size();
    encoder.drain(forward);
    decoder.drain(receive);
    const double ms = std::chrono::duration<double, std::milli>(Clock::now() - start).count();
    require(encoded == c.frames && latency.size() == c.frames - resume && keyframes && (!recover || resumed), "incomplete H.264 round trip");
    if (recover) std::printf("recovery: skipped %u prior frames and decoded from forced IDR\n", resume);
    std::sort(latency.begin(), latency.end());
    const auto percentile = [&](size_t p) { return latency[(p * latency.size() + 99) / 100 - 1]; };
    std::printf("%ux%u @%u target %.3f Mb/s: encoded=%u decoded=%zu before_drain=%zu IDR_slices=%u\n",
                c.width, c.height, c.fps, c.bitrate / 1e6, encoded, latency.size(), decodedBeforeDrain, keyframes);
    std::printf("h264_payload=%llu B media_bitrate=%.3f Mb/s loopback_throughput=%.1f fps stats_ms[p50=%.2f p95=%.2f max=%.2f]\n",
                static_cast<unsigned long long>(totalBytes), totalBytes * 8.0 * c.fps / c.frames / 1e6,
                c.frames * 1000.0 / ms, percentile(50), percentile(95), latency.back());
}

static UINT32 number(const char* text, UINT32 min, UINT32 max) {
    const auto value = std::string_view(text);
    UINT32 v = 0;
    const auto parsed = std::from_chars(value.data(), value.data() + value.size(), v);
    require(parsed.ec == std::errc{} && parsed.ptr == value.data() + value.size() && v >= min && v <= max,
            "invalid numeric argument");
    return v;
}
int main(int argc, char** argv) {
    try {
        require(argc == 7 || argc == 8,
                "usage: WindowsH264Loopback.exe software|hardware WIDTH HEIGHT FPS KBPS FRAMES [new.h264|--recover]");
        const auto encoder = std::string_view(argv[1]);
        require(encoder == "software" || encoder == "hardware", "choose software or hardware encoder");
        const Config c{encoder == "hardware", number(argv[2], 128, 1920), number(argv[3], 128, 1080),
                       number(argv[4], 1, 120), number(argv[5], 128, 60'000) * 1000, number(argv[6], 2, 1800)};
        require(!(c.width % 2 || c.height % 2), "NV12 dimensions must be even");
        const bool recover = argc == 8 && std::string_view(argv[7]) == "--recover";
        run(c, argc == 8 && !recover ? argv[7] : nullptr, recover);
    } catch (const std::exception& e) {
        std::fprintf(stderr, "%s\n", e.what());
        return 1;
    }
}
