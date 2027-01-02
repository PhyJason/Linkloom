#pragma once
// Opt-in diagnostic capture. Not linked into Linkloom. No output file,
// window or network destination. An access/session/display change ends it.
#include <dxgi1_6.h>
#include <cstdio>
#include <cwchar>
#include <memory>
#include <string>
#include "WindowsNv12Readback.h"

namespace bgra_nv12 {
class DesktopSource {
    Microsoft::WRL::ComPtr<IDXGIOutputDuplication> source_;
    std::unique_ptr<Readback> readback_;

    struct Selection {
        Microsoft::WRL::ComPtr<IDXGIAdapter1> adapter;
        Microsoft::WRL::ComPtr<IDXGIOutput1> output;
    };
    static void checked(HRESULT hr, const char* msg) {
        if (SUCCEEDED(hr)) return;
        if (hr == DXGI_ERROR_ACCESS_LOST || hr == DXGI_ERROR_SESSION_DISCONNECTED || hr == E_ACCESSDENIED)
            throw std::runtime_error("desktop permission or session changed; local restart required");
        char code[16];
        std::snprintf(code, sizeof(code), "0x%08lX", static_cast<unsigned long>(hr));
        throw std::runtime_error(std::string(msg) + " " + code);
    }
    static Selection select(LPCWSTR exactName) {
        Microsoft::WRL::ComPtr<IDXGIFactory1> factory;
        checked(CreateDXGIFactory1(IID_PPV_ARGS(&factory)), "CreateDXGIFactory1");
        for (UINT i = 0;; ++i) {
            Selection result;
            const auto adapter = factory->EnumAdapters1(i, &result.adapter);
            if (adapter == DXGI_ERROR_NOT_FOUND) break;
            checked(adapter, "EnumAdapters1");
            for (UINT j = 0;; ++j) {
                Microsoft::WRL::ComPtr<IDXGIOutput> output;
                const auto hr = result.adapter->EnumOutputs(j, &output);
                if (hr == DXGI_ERROR_NOT_FOUND) break;
                checked(hr, "EnumOutputs");
                DXGI_OUTPUT_DESC desc{};
                checked(output->GetDesc(&desc), "GetDesc");
                if (desc.AttachedToDesktop && _wcsicmp(exactName, desc.DeviceName) == 0) {
                    checked(output.As(&result.output), "Query DXGI output 1");
                    return result;
                }
            }
        }
        throw std::runtime_error("no matching attached display; consult DXGI capture probe --list");
    }

    struct Frame {
        IDXGIOutputDuplication* src;
        bool held = false;
        ~Frame() { if (held) src->ReleaseFrame(); }
        void release() {
            held = false;
            checked(src->ReleaseFrame(), "release source frame");
        }
    };

  public:
    UINT width = 0;
    UINT height = 0;

    explicit DesktopSource(LPCWSTR exactName) {
        auto selected = select(exactName);
        Microsoft::WRL::ComPtr<IDXGIOutput6> output6;
        checked(selected.output.As(&output6), "check DXGI output color space");
        DXGI_OUTPUT_DESC1 color{};
        checked(output6->GetDesc1(&color), "check display SDR mode");
        if (color.ColorSpace != DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709)
            throw std::runtime_error("desktop probe requires an SDR BT.709 display");
        Microsoft::WRL::ComPtr<ID3D11Device> device;
        checked(D3D11CreateDevice(selected.adapter.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr,
                                  D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0,
                                  D3D11_SDK_VERSION, &device, nullptr, nullptr), "create desktop D3D11 device");
        checked(selected.output->DuplicateOutput(device.Get(), &source_), "duplicate selected display");
        DXGI_OUTDUPL_DESC desc{};
        source_->GetDesc(&desc);
        width = desc.ModeDesc.Width;
        height = desc.ModeDesc.Height;
        if (desc.Rotation != DXGI_MODE_ROTATION_IDENTITY ||
            desc.ModeDesc.Format != DXGI_FORMAT_B8G8R8A8_UNORM ||
            width < height || width < 128 || height < 128 || width > 1920 || height > 1080 || (width & 1) || (height & 1))
            throw std::runtime_error("desktop probe requires landscape non-rotated, even-size BGRA 128x128 through 1920x1080");
        readback_ = std::make_unique<Readback>(*device.Get());
    }

    bool read(Plane y, Plane uv) {
        Frame lease{source_.Get()};
        DXGI_OUTDUPL_FRAME_INFO info{};
        {
            Microsoft::WRL::ComPtr<IDXGIResource> resource;
            const auto hr = source_->AcquireNextFrame(16, &info, &resource);
            if (hr == DXGI_ERROR_WAIT_TIMEOUT) return false;
            checked(hr, "acquire source frame");
            lease.held = true;
            if (info.ProtectedContentMaskedOut)
                throw std::runtime_error("protected desktop content detected; desktop probe ended");
            // Cursor-only updates are not new image frames.
            if (info.LastPresentTime.QuadPart) {
                Microsoft::WRL::ComPtr<ID3D11Texture2D> texture;
                checked(resource.As(&texture), "query desktop texture");
                D3D11_TEXTURE2D_DESC mode{};
                texture->GetDesc(&mode);
                if (mode.Width != width || mode.Height != height)
                    throw std::runtime_error("desktop mode changed; desktop probe ended");
                readback_->convertTexture(*texture.Get(), y, uv);
            }
        } // Release the desktop texture/resource before returning its frame lease.
        lease.release();
        return info.LastPresentTime.QuadPart != 0;
    }
};
} // namespace bgra_nv12
