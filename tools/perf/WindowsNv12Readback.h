#pragma once
// CPU reference bridge shared by the synthetic D3D11 codec loopback and a
// future Desktop Duplication caller. This is not a zero-copy GPU converter.
// The texture must already be obtained by a separate authorized source.
#include <d3d11.h>
#include <wrl/client.h>
#include <stdexcept>
#include <utility>
#include "../../native/windows_bgra_nv12.h"

namespace bgra_nv12 {
class Readback {
    Microsoft::WRL::ComPtr<ID3D11Device> device_;
    Microsoft::WRL::ComPtr<ID3D11DeviceContext> context_;
    Microsoft::WRL::ComPtr<ID3D11Texture2D> staging_;
    UINT width_ = 0;
    UINT height_ = 0;

    static void checked(HRESULT hr, const char* operation) {
        if (FAILED(hr)) throw std::runtime_error(operation);
    }

  public:
    explicit Readback(ID3D11Device& device) : device_(&device) {
        device.GetImmediateContext(&context_);
    }

    // Same-device, single-sample BGRA texture; desktop source rotation and
    // HDR policy must be handled before this reference SDR conversion.
    void convertTexture(ID3D11Texture2D& source, Plane y, Plane uv) {
        D3D11_TEXTURE2D_DESC desc{};
        source.GetDesc(&desc);
        Microsoft::WRL::ComPtr<ID3D11Device> owner;
        source.GetDevice(&owner);
        if (owner.Get() != device_.Get() || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM ||
            desc.MipLevels != 1 || desc.ArraySize != 1 || desc.SampleDesc.Count != 1 ||
            desc.Width == 0 || desc.Height == 0 || (desc.Width & 1) || (desc.Height & 1) ||
            desc.Width > D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION ||
            desc.Height > D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION) {
            throw std::runtime_error("unsupported DXGI source texture");
        }
        if (!staging_ || desc.Width != width_ || desc.Height != height_) {
            D3D11_TEXTURE2D_DESC stage = desc;
            stage.Usage = D3D11_USAGE_STAGING;
            stage.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
            stage.BindFlags = 0;
            stage.MiscFlags = 0;
            Microsoft::WRL::ComPtr<ID3D11Texture2D> next;
            checked(device_->CreateTexture2D(&stage, nullptr, &next), "create BGRA staging");
            staging_ = std::move(next);
            width_ = stage.Width;
            height_ = stage.Height;
        }
        context_->CopyResource(staging_.Get(), &source);
        D3D11_MAPPED_SUBRESOURCE mapping{};
        checked(context_->Map(staging_.Get(), 0, D3D11_MAP_READ, 0, &mapping), "map BGRA staging");
        const auto rowBytes = static_cast<std::size_t>(width_) * 4;
        const auto pitch = static_cast<std::size_t>(mapping.RowPitch);
        const auto rowsBeforeLast = static_cast<std::size_t>(height_ - 1);
        // Read only the addressable bytes in the last row. DepthPitch is
        // not useful for a 2D texture according to the D3D11 contract.
        const bool safe = pitch >= rowBytes &&
                          (rowsBeforeLast == 0 ||
                           pitch <= ((std::numeric_limits<std::size_t>::max)() - rowBytes) / rowsBeforeLast);
        const bool converted = safe && convert(
            {static_cast<const std::uint8_t*>(mapping.pData), pitch * rowsBeforeLast + rowBytes, pitch},
            y, uv, width_, height_);
        context_->Unmap(staging_.Get(), 0);
        if (!converted) throw std::runtime_error("invalid BGRA readback or NV12 buffers");
    }
};
} // namespace bgra_nv12
