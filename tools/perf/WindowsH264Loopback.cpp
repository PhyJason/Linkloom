// Real in-memory Media Foundation H.264 encode/decode with synthetic frames.
// Only the visibly opted-in --desktop mode samples one desktop output.
// That mode has no file, network, renderer or audio destination.
#define NOMINMAX
#include "../../native/windows_h264_mf.h"
#include "WindowsNv12Readback.h"
#include "WindowsDesktopNv12Source.h"

// Preserve existing MSVC acceptance-script link commands.
#pragma comment(lib, "d3d11.lib")
#pragma comment(lib, "dxgi.lib")

using namespace linkloom_mf;

// High-contrast moving tiles with varying chroma, not a static image.
static BYTE luma(UINT32 x, UINT32 y, UINT32 frame) {
    return ((x / 64 + y / 64 + frame / 2) & 1) ? 192 : 48;
}

struct SourceTexture {
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<ID3D11Texture2D> texture;
    std::unique_ptr<bgra_nv12::Readback> readback;
    std::vector<BYTE> bytes;
    std::size_t pitch = 0;

    explicit SourceTexture(const Config& c) {
        // Only synthetic graphics are submitted. No desktop duplication,
        // swap chain, display enumeration or read of the user's screen.
        check(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, nullptr, 0, D3D11_SDK_VERSION,
                                &device, nullptr, &context), "create synthetic D3D11 device");
        D3D11_TEXTURE2D_DESC desc{};
        desc.Width = c.width;
        desc.Height = c.height;
        desc.MipLevels = 1;
        desc.ArraySize = 1;
        desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
        desc.SampleDesc.Count = 1;
        desc.Usage = D3D11_USAGE_DEFAULT;
        check(device->CreateTexture2D(&desc, nullptr, &texture), "create synthetic BGRA texture");
        readback = std::make_unique<bgra_nv12::Readback>(*device.Get());
        pitch = static_cast<std::size_t>(c.width) * 4 + 32;
        bytes.resize(pitch * c.height);
    }

    static BYTE pixel(UINT32 x, UINT32 y, UINT32 index) {
        return luma(x, y, index) == 192 ? 230 : 32;
    }

    void load(const Config& c, UINT32 index) {
        for (UINT32 y = 0; y < c.height; ++y) {
            BYTE* row = bytes.data() + y * pitch;
            for (UINT32 x = 0; x < c.width; ++x, row += 4) {
                const BYTE component = pixel(x, y, index);
                row[0] = row[1] = row[2] = component;
                row[3] = 255;
            }
        }
        context->UpdateSubresource(texture.Get(), 0, nullptr, bytes.data(), static_cast<UINT>(pitch), 0);
    }
};

template<typename Fill>
static Sample makeSample(const Config& c, UINT32 index, Fill fill) {
    const DWORD pixels = c.width * c.height;
    const DWORD size = pixels + pixels / 2;
    ComPtr<IMFMediaBuffer> buffer;
    check(MFCreateMemoryBuffer(size, &buffer), "allocate input NV12");
    BYTE* bytes = nullptr;
    check(buffer->Lock(&bytes, nullptr, nullptr), "lock input buffer");
    bool ready = false;
    try {
        ready = fill(bytes, pixels, size);
    } catch (...) {
        buffer->Unlock();
        throw;
    }
    check(buffer->Unlock(), "unlock input buffer");
    if (!ready) return {};
    check(buffer->SetCurrentLength(size), "set input buffer length");
    Sample sample;
    check(MFCreateSample(&sample), "create input sample");
    check(sample->AddBuffer(buffer.Get()), "attach input NV12");
    check(sample->SetSampleTime(pts(c, index)), "input timestamp");
    check(sample->SetSampleDuration(pts(c, index + 1) - pts(c, index)), "input duration");
    return sample;
}

static Sample makeInput(const Config& c, UINT32 index, SourceTexture* source) {
    return makeSample(c, index, [&](BYTE* bytes, DWORD pixels, DWORD size) {
        if (source) {
            source->load(c, index);
            source->readback->convertTexture(*source->texture.Get(),
                {bytes, pixels, c.width}, {bytes + pixels, pixels / 2, c.width});
        } else {
            for (UINT32 y = 0; y < c.height; ++y) {
                for (UINT32 x = 0; x < c.width; ++x) bytes[y * c.width + x] = luma(x, y, index);
            }
            for (DWORD i = pixels; i < size; i += 2) {
                bytes[i] = static_cast<BYTE>(88 + index % 20);
                bytes[i + 1] = static_cast<BYTE>(166 - index % 20);
            }
        }
        return true;
    });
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

static void run(const Config& c, const char* path, bool recover, bool bgra) {
    Foundation mf;
    Codec encoder(c, false);
    Codec decoder(c, true);
    encoder.start();
    decoder.start();
    OutputFile dump(path);
    auto source = bgra ? std::make_unique<SourceTexture>(c) : nullptr;
    if (source) std::puts("input=synthetic D3D11 BGRA -> staging -> BT.709 NV12");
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
    double inputStageMs = 0;
    const UINT32 resume = recover ? c.frames / 2 : 0;
    bool resumed = false;
    const auto receive = [&](IMFSample* s) {
        LONGLONG time = -1;
        check(s->GetSampleTime(&time), "decoded timestamp");
        require(time >= 0 && time <= pts(c, c.frames - 1), "decoded timestamp outside input");
        const auto index = static_cast<UINT32>((time * c.fps + 5'000'000) / 10'000'000);
        require(index < c.frames && !decoded[index], "duplicated decoded frame");
        const int pixel = decodedPixel(s);
        const int channel = SourceTexture::pixel(0, 0, index);
        const int expected = source ? bgra_nv12::luma(channel, channel, channel) : luma(0, 0, index);
        require(std::abs(pixel - expected) < 28, "decoded luma did not match source pattern");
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
        const auto beforeInput = Clock::now();
        const auto sample = makeInput(c, i, source.get());
        submitted[i] = Clock::now();
        inputStageMs += std::chrono::duration<double, std::milli>(submitted[i] - beforeInput).count();
        encoder.process(sample.Get(), forward);
    }
    const size_t decodedBeforeDrain = latency.size();
    encoder.drain(forward);
    decoder.drain(receive);
    const double ms = std::chrono::duration<double, std::milli>(Clock::now() - start).count();
    require(encoded == c.frames && latency.size() == c.frames - resume && keyframes && (!recover || resumed), "incomplete H.264 round trip");
    if (recover) std::printf("recovery: skipped %u prior frames and decoded from forced IDR\n", resume);
    if (source) std::printf("synthetic input generation, upload, readback and color conversion mean=%.3f ms/frame\n",
                            inputStageMs / c.frames);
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

static void runDesktop(bool hardware, std::wstring name, UINT32 seconds, UINT32 fps, UINT32 bitrate) {
    Foundation mf;
    bgra_nv12::DesktopSource source(name.c_str());
    const Config c{hardware, source.width, source.height, fps, bitrate, fps * seconds};
    Codec encoder(c, false);
    Codec decoder(c, true);
    encoder.start();
    decoder.start();
    UINT32 captured = 0, encoded = 0, decoded = 0, keyframes = 0;
    std::uint64_t totalBytes = 0;
    const auto receive = [&](IMFSample*) { ++decoded; };
    const auto forward = [&](IMFSample* s) {
        DWORD count = 0;
        keyframes += idrs(s, count, INVALID_HANDLE_VALUE);
        totalBytes += count;
        ++encoded;
        decoder.process(s, receive);
    };
    std::printf("Local DXGI probe: %ls %ux%u; no images are saved or transmitted.\n",
                name.c_str(), c.width, c.height);
    const auto start = Clock::now();
    const auto until = start + std::chrono::seconds(seconds);
    auto next = start;
    while (Clock::now() < until && captured < c.frames) {
        if (const auto now = Clock::now(); now < next) {
            std::this_thread::sleep_until(std::min(next, until));
            continue;
        }
        auto sample = makeSample(c, captured, [&](BYTE* bytes, DWORD pixels, DWORD) {
            return source.read({bytes, pixels, c.width}, {bytes + pixels, pixels / 2, c.width});
        });
        if (!sample) continue;
        const auto acquired = Clock::now();
        encoder.process(sample.Get(), forward);
        ++captured;
        next = acquired + std::chrono::nanoseconds(1'000'000'000 / c.fps);
    }
    if (!captured) {
        std::puts("no qualifying desktop presents; codec not evaluated");
        return;
    }
    const auto beforeDrain = Clock::now();
    encoder.drain(forward);
    decoder.drain(receive);
    require(encoded == captured && decoded == captured && keyframes, "incomplete desktop H.264 roundtrip");
    const auto elapsed = std::chrono::duration<double>(beforeDrain - start).count();
    std::printf("desktop_updates=%u encoded=%u decoded=%u observed_update_rate=%.1f/s h264_payload=%llu B\n",
                captured, encoded, decoded, captured / elapsed, static_cast<unsigned long long>(totalBytes));
}

int main(int argc, char** argv) {
    try {
        if (argc == 7 && std::string_view(argv[1]) == "--desktop") {
            // Exact display names are simple ASCII. Never infer a default
            // screen or reuse a previous source if selection fails.
            const auto encoding = std::string_view(argv[2]);
            require(encoding == "software" || encoding == "hardware", "choose software or hardware encoder");
            const auto name = std::string_view(argv[3]);
            constexpr std::string_view pref = R"(\\.\DISPLAY)";
            const auto accepted = name.size() > pref.size() && name.size() <= pref.size() + 3 &&
                name.substr(0, pref.size()) == pref &&
                std::all_of(name.begin() + pref.size(), name.end(), [](char c){ return c >= '0' && c <= '9'; });
            require(accepted, "specify the exact Windows display name from --list");
            runDesktop(encoding == "hardware", std::wstring(name.begin(), name.end()),
                       number(argv[4], 1, 10), number(argv[5], 1, 120), number(argv[6], 128, 60'000) * 1000);
            return 0;
        }
        require(argc == 7 || argc == 8,
                "usage: WindowsH264Loopback.exe software|hardware WIDTH HEIGHT FPS KBPS FRAMES [new.h264|--recover|--bgra]");
        const auto encoder = std::string_view(argv[1]);
        require(encoder == "software" || encoder == "hardware", "choose software or hardware encoder");
        const Config c{encoder == "hardware", number(argv[2], 128, 1920), number(argv[3], 128, 1080),
                       number(argv[4], 1, 120), number(argv[5], 128, 60'000) * 1000, number(argv[6], 2, 1800)};
        require(!(c.width % 2 || c.height % 2), "NV12 dimensions must be even");
        const bool recover = argc == 8 && std::string_view(argv[7]) == "--recover";
        const bool bgra = argc == 8 && std::string_view(argv[7]) == "--bgra";
        run(c, argc == 8 && !recover && !bgra ? argv[7] : nullptr, recover, bgra);
    } catch (const std::exception& e) {
        std::fprintf(stderr, "%s\n", e.what());
        return 1;
    }
}
