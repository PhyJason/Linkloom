// Desktop Duplication metadata/timing. The optional live probe must be
// started locally for an explicitly chosen monitor. Never map a texture,
// copy its pixels to RAM, write a picture, display it, or send it anywhere.
#define NOMINMAX
#include <windows.h>
#include <d3d11.h>
#include <dxgi1_2.h>
#include <wrl/client.h>
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cwchar>
#include <functional>
#include <limits>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

using Microsoft::WRL::ComPtr;
using Clock = std::chrono::steady_clock;

enum class Result { ok, timeout, needs_consent, unavailable, unexpected };
static constexpr Result classify(HRESULT hr) {
    if (SUCCEEDED(hr)) return Result::ok;
    switch (hr) {
        case DXGI_ERROR_WAIT_TIMEOUT: return Result::timeout;
        case DXGI_ERROR_ACCESS_LOST:
        case DXGI_ERROR_SESSION_DISCONNECTED:
        case E_ACCESSDENIED: return Result::needs_consent;
        case DXGI_ERROR_DEVICE_REMOVED:
        case DXGI_ERROR_DEVICE_RESET:
        case DXGI_ERROR_UNSUPPORTED:
        case DXGI_ERROR_NOT_CURRENTLY_AVAILABLE: return Result::unavailable;
        default: return Result::unexpected;
    }
}

struct Failure : std::runtime_error {
    HRESULT hr;
    Failure(const char* operation, HRESULT value) : std::runtime_error(operation), hr(value) {}
};
static void check(HRESULT hr, const char* operation) {
    if (FAILED(hr)) throw Failure(operation, hr);
}
static void require(bool condition, const char* reason) {
    if (!condition) throw std::runtime_error(reason);
}

struct Bounds {
    LONG w;
    LONG h;
    bool valid(RECT r) const {
        return r.left >= 0 && r.top >= 0 && r.right > r.left && r.bottom > r.top && r.right <= w && r.bottom <= h;
    }
    bool valid(const DXGI_OUTDUPL_MOVE_RECT& r) const {
        if (!valid(r.DestinationRect) || r.SourcePoint.x < 0 || r.SourcePoint.y < 0) return false;
        const LONG width = r.DestinationRect.right - r.DestinationRect.left;
        const LONG height = r.DestinationRect.bottom - r.DestinationRect.top;
        return r.SourcePoint.x <= w - width && r.SourcePoint.y <= h - height;
    }
};
static std::uint64_t area(RECT rect) {
    return static_cast<std::uint64_t>(rect.right - rect.left) * (rect.bottom - rect.top);
}

struct Metadata {
    std::vector<RECT> dirty;
    std::vector<DXGI_OUTDUPL_MOVE_RECT> moves;
    std::uint64_t dirtyCount = 0;
    std::uint64_t moveCount = 0;
    std::uint64_t dirtyArea = 0;
    std::uint64_t moveArea = 0;
    std::uint64_t invalid = 0;

    void record(Bounds bounds, const RECT* dirtyRects, size_t nDirty,
                const DXGI_OUTDUPL_MOVE_RECT* moveRects, size_t nMove) {
        for (size_t i = 0; i < nDirty; ++i) {
            const auto r = dirtyRects[i];
            if (!bounds.valid(r)) { ++invalid; continue; }
            ++dirtyCount;
            dirtyArea += area(r);
        }
        for (size_t i = 0; i < nMove; ++i) {
            const auto& m = moveRects[i];
            if (!bounds.valid(m)) { ++invalid; continue; }
            ++moveCount;
            moveArea += area(m.DestinationRect);
        }
    }

    void collect(IDXGIOutputDuplication& src, UINT bytes, Bounds bounds) {
        if (!bytes) return;
        require(bytes <= 1024 * 1024, "DXGI metadata exceeded 1 MiB");
        dirty.resize((bytes + sizeof(RECT) - 1) / sizeof(RECT));
        moves.resize((bytes + sizeof(DXGI_OUTDUPL_MOVE_RECT) - 1) / sizeof(DXGI_OUTDUPL_MOVE_RECT));
        UINT md = 0;
        UINT dd = 0;
        check(src.GetFrameMoveRects(bytes, moves.data(), &md), "GetFrameMoveRects");
        check(src.GetFrameDirtyRects(bytes, dirty.data(), &dd), "GetFrameDirtyRects");
        require(md % sizeof(DXGI_OUTDUPL_MOVE_RECT) == 0 && dd % sizeof(RECT) == 0 && md <= bytes && dd <= bytes,
                "DXGI returned invalid metadata byte counts");
        record(bounds, dirty.data(), dd / sizeof(RECT), moves.data(), md / sizeof(DXGI_OUTDUPL_MOVE_RECT));
    }
};

static void selfTest() {
    static_assert(classify(S_OK) == Result::ok);
    static_assert(classify(DXGI_ERROR_WAIT_TIMEOUT) == Result::timeout);
    static_assert(classify(DXGI_ERROR_ACCESS_LOST) == Result::needs_consent);
    static_assert(classify(DXGI_ERROR_SESSION_DISCONNECTED) == Result::needs_consent);
    static_assert(classify(E_ACCESSDENIED) == Result::needs_consent);
    static_assert(classify(DXGI_ERROR_DEVICE_REMOVED) == Result::unavailable);
    static_assert(classify(DXGI_ERROR_UNSUPPORTED) == Result::unavailable);
    static_assert(classify(DXGI_ERROR_INVALID_CALL) == Result::unexpected);
    const Bounds b{1920, 1080};
    const RECT dirty[] = {{0, 0, 20, 10}, {1919, 1079, 1920, 1080}, {-1, 0, 6, 4}, {1, 2, 1, 8}};
    const DXGI_OUTDUPL_MOVE_RECT moves[] = {
        {{1900, 1070}, {4, 5, 24, 15}},
        {{1901, 1070}, {4, 5, 24, 15}},
        {{-10, 20}, {4, 5, 24, 15}},
        {{0, 0}, {0, 0, 1921, 1080}},
    };
    Metadata m;
    m.record(b, dirty, 4, moves, 4);
    require(m.dirtyCount == 2 && m.dirtyArea == 201 && m.moveCount == 1 && m.moveArea == 200 && m.invalid == 5,
            "rectangle bounds or aggregate area failed");
    std::puts("synthetic DXGI metadata and error policy passed; no live desktop opened");
}

static void visitOutputs(const std::function<bool(IDXGIAdapter1&, IDXGIOutput&, const DXGI_OUTPUT_DESC&)>& visitor) {
    ComPtr<IDXGIFactory1> factory;
    check(CreateDXGIFactory1(IID_PPV_ARGS(&factory)), "CreateDXGIFactory1");
    for (UINT i = 0; ; ++i) {
        ComPtr<IDXGIAdapter1> adapter;
        const HRESULT selected = factory->EnumAdapters1(i, &adapter);
        if (selected == DXGI_ERROR_NOT_FOUND) return;
        check(selected, "EnumAdapters1");
        for (UINT j = 0; ; ++j) {
            ComPtr<IDXGIOutput> output;
            const HRESULT enumerated = adapter->EnumOutputs(j, &output);
            if (enumerated == DXGI_ERROR_NOT_FOUND) break;
            check(enumerated, "EnumOutputs");
            DXGI_OUTPUT_DESC desc{};
            check(output->GetDesc(&desc), "GetDesc");
            if (desc.AttachedToDesktop && visitor(*adapter.Get(), *output.Get(), desc)) return;
        }
    }
}

// RAII ownership begins only after AcquireNextFrame succeeds. There is no
// second acquire while still holding the OS-owned desktop surface.
class Frame {
    IDXGIOutputDuplication& source;
    bool held = false;
  public:
    DXGI_OUTDUPL_FRAME_INFO info{};
    ComPtr<IDXGIResource> resource;
    explicit Frame(IDXGIOutputDuplication& source) : source(source) {}
    Frame(const Frame&) = delete;
    Frame& operator=(const Frame&) = delete;
    ~Frame() { if (held) source.ReleaseFrame(); }
    HRESULT acquire(UINT timeout) {
        const HRESULT code = source.AcquireNextFrame(timeout, &info, &resource);
        held = SUCCEEDED(code);
        return code;
    }
    void release() {
        resource.Reset();
        held = false;
        check(source.ReleaseFrame(), "ReleaseFrame");
    }
};

static volatile LONG stop = 0;
static BOOL WINAPI cancel(DWORD event) {
    if (event != CTRL_C_EVENT && event != CTRL_BREAK_EVENT) return FALSE;
    InterlockedExchange(&stop, 1);
    return TRUE;
}
static bool stopped() { return InterlockedCompareExchange(&stop, 0, 0) != 0; }
class CancelScope {
  public:
    CancelScope() { require(SetConsoleCtrlHandler(cancel, TRUE), "could not set console cancel handler"); }
    ~CancelScope() { SetConsoleCtrlHandler(cancel, FALSE); }
};

static double ms(Clock::duration value) { return std::chrono::duration<double, std::milli>(value).count(); }
static double sampleP95(std::vector<double>& sorted) {
    if (sorted.empty()) return std::numeric_limits<double>::quiet_NaN();
    std::sort(sorted.begin(), sorted.end());
    return sorted[(95 * sorted.size() + 99) / 100 - 1];
}

static void capture(LPCWSTR requested, unsigned seconds) {
    CancelScope cancelScope;
    ComPtr<IDXGIAdapter1> adapter;
    ComPtr<IDXGIOutput1> selected;
    visitOutputs([&](IDXGIAdapter1& a, IDXGIOutput& out, const DXGI_OUTPUT_DESC& desc) {
        if (_wcsicmp(desc.DeviceName, requested) != 0) return false;
        check(out.QueryInterface(IID_PPV_ARGS(&selected)), "IDXGIOutput1");
        adapter = &a;
        return true;
    });
    require(selected != nullptr, "no exact attached output matched; use --list");
    ComPtr<ID3D11Device> device;
    check(D3D11CreateDevice(adapter.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                            nullptr, 0, D3D11_SDK_VERSION, &device, nullptr, nullptr), "D3D11CreateDevice");
    ComPtr<IDXGIOutputDuplication> source;
    check(selected->DuplicateOutput(device.Get(), &source), "DuplicateOutput");
    DXGI_OUTDUPL_DESC mode{};
    source->GetDesc(&mode);
    LARGE_INTEGER freq{};
    require(QueryPerformanceFrequency(&freq) && freq.QuadPart > 0, "QueryPerformanceFrequency");
    Metadata metadata;
    unsigned desktop = 0, mouseOnly = 0, masked = 0, timeout = 0, coalesced = 0;
    std::uint64_t combined = 0;
    std::vector<double> imageWaitMs, metadataMs, ageMs;
    const auto start = Clock::now();
    const auto until = start + std::chrono::seconds(seconds);
    while (!stopped() && Clock::now() < until) {
        Frame frame(*source.Get());
        const auto before = Clock::now();
        const HRESULT code = frame.acquire(16);
        if (classify(code) == Result::timeout) { ++timeout; continue; }
        check(code, "AcquireNextFrame");
        const auto acquired = Clock::now();
        const auto& info = frame.info;
        if (info.ProtectedContentMaskedOut) {
            ++masked;
        } else if (info.LastPresentTime.QuadPart) {
            ++desktop;
            combined += static_cast<std::uint64_t>(info.AccumulatedFrames > 0 ? info.AccumulatedFrames - 1 : 0);
            coalesced += info.RectsCoalesced != FALSE;
            imageWaitMs.push_back(ms(acquired - before));
            LARGE_INTEGER qpc{};
            if (QueryPerformanceCounter(&qpc) && qpc.QuadPart >= info.LastPresentTime.QuadPart) {
                ageMs.push_back(1000.0 * static_cast<double>(qpc.QuadPart - info.LastPresentTime.QuadPart)
                                        / static_cast<double>(freq.QuadPart));
            }
            // Query size/format only. No CopyResource, Map, GetDC or CPU readback.
            ComPtr<ID3D11Texture2D> texture;
            check(frame.resource.As(&texture), "desktop source texture");
            D3D11_TEXTURE2D_DESC desc{};
            texture->GetDesc(&desc);
            require(desc.Width && desc.Height && desc.Width <= 32768 && desc.Height <= 32768,
                    "invalid source dimensions");
            require(desc.Format == DXGI_FORMAT_B8G8R8A8_UNORM, "unexpected source pixel format");
            metadata.collect(*source.Get(), info.TotalMetadataBufferSize,
                             {static_cast<LONG>(desc.Width), static_cast<LONG>(desc.Height)});
            metadataMs.push_back(ms(Clock::now() - acquired));
        } else if (info.LastMouseUpdateTime.QuadPart) {
            ++mouseOnly;
        }
        frame.release();
    }
    const double elapsed = std::chrono::duration<double>(Clock::now() - start).count();
    std::printf("%ux%u rotation=%d: %.3f s desktop=%u pointer_only=%u protected_skipped=%u timeout=%u ",
                mode.ModeDesc.Width, mode.ModeDesc.Height, static_cast<int>(mode.Rotation),
                elapsed, desktop, mouseOnly, masked, timeout);
    std::printf("coalesced=%u accumulated_extra=%llu\n", coalesced, static_cast<unsigned long long>(combined));
    if (desktop) {
        std::printf("observed_update_rate=%.1f/s p95_ms present_age=%.3f (samples=%zu) acquire_wait=%.3f metadata=%.3f\n",
                    desktop / elapsed, sampleP95(ageMs), ageMs.size(), sampleP95(imageWaitMs), sampleP95(metadataMs));
    } else {
        std::puts("no unmasked desktop updates; capture speed is not measured");
    }
    std::printf("dirty_count=%llu dirty_area_sum=%llu move_count=%llu move_area_sum=%llu invalid_rects=%llu\n",
                static_cast<unsigned long long>(metadata.dirtyCount), static_cast<unsigned long long>(metadata.dirtyArea),
                static_cast<unsigned long long>(metadata.moveCount), static_cast<unsigned long long>(metadata.moveArea),
                static_cast<unsigned long long>(metadata.invalid));
}

static unsigned durationSeconds(LPCWSTR text) {
    const std::wstring_view view(text);
    require(!view.empty() && view.size() <= 2, "seconds must be 1..30");
    unsigned result = 0;
    for (wchar_t c : view) {
        require(c >= L'0' && c <= L'9', "seconds must be 1..30");
        result = result * 10 + static_cast<unsigned>(c - L'0');
    }
    require(result > 0 && result <= 30, "seconds must be 1..30");
    return result;
}

int wmain(int argc, wchar_t** argv) {
    try {
        if (argc == 2 && std::wstring_view(argv[1]) == L"--self-test") {
            selfTest();
        } else if (argc == 2 && std::wstring_view(argv[1]) == L"--list") {
            visitOutputs([](IDXGIAdapter1&, IDXGIOutput&, const DXGI_OUTPUT_DESC& desc) {
                std::printf("%ls\n", desc.DeviceName);
                return false;
            });
        } else if (argc == 4 && std::wstring_view(argv[1]) == L"--capture") {
            capture(argv[2], durationSeconds(argv[3]));
        } else {
            throw std::runtime_error("usage: WindowsDxgiCaptureProbe --self-test | --list | --capture OUTPUT SECONDS");
        }
    } catch (const Failure& e) {
        const auto result = classify(e.hr);
        std::fprintf(stderr, "%s failed (0x%08lX)\n", e.what(), static_cast<unsigned long>(e.hr));
        if (result == Result::needs_consent) {
            // Desktop, access or session changed: do not retry or switch
            // desktops/monitors from the existing capture request.
            std::fputs("capture ended; start again locally if this is still the intended display\n", stderr);
            return 2;
        }
        if (result == Result::unavailable) return 3;
        return 1;
    } catch (const std::exception& e) {
        std::fprintf(stderr, "%s\n", e.what());
        return 1;
    }
}
