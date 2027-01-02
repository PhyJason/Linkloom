#pragma once
// Reference conversion for a DXGI B8G8R8A8_UNORM staging texture. BGRA is
// full-range display code values; NV12 applies BT.709 studio-range matrix
// coefficients (not BT.601, not full-range). No transfer or gamut mapping.
// Alpha is ignored. Chroma is averaged over each 2x2 source block.
#include <cstddef>
#include <cstdint>
#include <limits>

namespace bgra_nv12 {
struct Plane {
    std::uint8_t* data;
    std::size_t size;
    std::size_t pitch;
};
struct Source {
    const std::uint8_t* data;
    std::size_t size;
    std::size_t pitch;
};
constexpr bool shape(std::size_t bytes, std::size_t pitch, std::size_t row, std::size_t height) {
    return height != 0 && row != 0 && pitch >= row && bytes >= row &&
           height - 1 <= (bytes - row) / pitch;
}
constexpr int rounded(int numerator, int denominator) {
    // Symmetric round-to-nearest, no assumptions about signed right shift.
    return numerator >= 0 ? (numerator + denominator / 2) / denominator
                          : -((-numerator + denominator / 2) / denominator);
}
constexpr std::uint8_t clip(int i, int lo, int hi) {
    return static_cast<std::uint8_t>(i < lo ? lo : i > hi ? hi : i);
}
constexpr std::uint8_t luma(int r, int g, int b) {
    // Fixed-point (2^16): 219/255 * (0.2126 R + 0.7152 G + 0.0722 B).
    return clip(16 + rounded(11966 * r + 40254 * g + 4064 * b, 65536), 16, 235);
}
constexpr std::uint8_t cbBlock(int r, int g, int b) {
    return clip(128 + rounded(-6596 * r - 22188 * g + 28784 * b, 4 * 65536), 16, 240);
}
constexpr std::uint8_t crBlock(int r, int g, int b) {
    return clip(128 + rounded(28784 * r - 26145 * g - 2639 * b, 4 * 65536), 16, 240);
}

// All buffers must be non-overlapping. Invalid sizes/pitches return false
// before any writes; only visible pixels are touched, never row padding.
inline bool convert(Source bgra, Plane y, Plane uv, std::size_t width, std::size_t height) {
    if (!bgra.data || !y.data || !uv.data || ((width | height) & 1) != 0 ||
        width > (std::numeric_limits<std::size_t>::max)() / 4 ||
        !shape(bgra.size, bgra.pitch, width * 4, height) ||
        !shape(y.size, y.pitch, width, height) ||
        !shape(uv.size, uv.pitch, width, height / 2)) return false;

    for (std::size_t row = 0; row < height; row += 2) {
        const std::uint8_t* src0 = bgra.data + row * bgra.pitch;
        const std::uint8_t* src1 = src0 + bgra.pitch;
        std::uint8_t* dst0 = y.data + row * y.pitch;
        std::uint8_t* dst1 = dst0 + y.pitch;
        std::uint8_t* chroma = uv.data + (row / 2) * uv.pitch;
        for (std::size_t x = 0; x < width; x += 2, src0 += 8, src1 += 8) {
            dst0[x] = luma(src0[2], src0[1], src0[0]);
            dst0[x+1] = luma(src0[6], src0[5], src0[4]);
            dst1[x] = luma(src1[2], src1[1], src1[0]);
            dst1[x+1] = luma(src1[6], src1[5], src1[4]);
            const int b = src0[0] + src0[4] + src1[0] + src1[4];
            const int g = src0[1] + src0[5] + src1[1] + src1[5];
            const int r = src0[2] + src0[6] + src1[2] + src1[6];
            chroma[x] = cbBlock(r, g, b);
            chroma[x+1] = crBlock(r, g, b);
        }
    }
    return true;
}

constexpr std::size_t bmp24_size(std::size_t width, std::size_t height) {
    if (width < 2 || height < 2 || ((width | height) & 1) != 0) return 0;
    if (width > static_cast<std::size_t>((std::numeric_limits<std::int32_t>::max)()) ||
        height > static_cast<std::size_t>((std::numeric_limits<std::int32_t>::max)())) return 0;
    const std::size_t max_u32 = (std::numeric_limits<std::uint32_t>::max)();
    if (width > (max_u32 - 3) / 3) return 0;
    const std::size_t row_stride = (width * 3 + 3) & ~std::size_t{3};
    if (height > (max_u32 - 54) / row_stride) return 0;
    return 54 + row_stride * height;
}

inline void write_le16(std::uint8_t* p, std::uint16_t v) {
    p[0] = static_cast<std::uint8_t>(v & 0xFFu);
    p[1] = static_cast<std::uint8_t>((v >> 8) & 0xFFu);
}

inline void write_le32(std::uint8_t* p, std::uint32_t v) {
    p[0] = static_cast<std::uint8_t>(v & 0xFFu);
    p[1] = static_cast<std::uint8_t>((v >> 8) & 0xFFu);
    p[2] = static_cast<std::uint8_t>((v >> 16) & 0xFFu);
    p[3] = static_cast<std::uint8_t>((v >> 24) & 0xFFu);
}

// Inverse BT.709 studio-range NV12 -> bottom-up 24-bit BGR BMP with optional
// even-aligned crop. All buffers must be non-overlapping. Invalid inputs
// return false before writing; BMP row padding bytes are zeroed.
inline bool nv12_to_bmp24(Source y, Source uv, std::size_t width, std::size_t height,
                          std::size_t offset_x, std::size_t offset_y,
                          std::uint8_t* dst, std::size_t dst_size) {
    const std::size_t total = bmp24_size(width, height);
    if (!y.data || !uv.data || !dst || total == 0 || dst_size < total) return false;
    if (((offset_x | offset_y) & 1) != 0) return false;
    const std::size_t max_sz = (std::numeric_limits<std::size_t>::max)();
    if (offset_x > max_sz - width || offset_y > max_sz - height) return false;
    const std::size_t req_w = offset_x + width;
    const std::size_t req_h = offset_y + height;
    if (!shape(y.size, y.pitch, req_w, req_h) ||
        !shape(uv.size, uv.pitch, req_w, req_h / 2)) return false;

    const std::size_t row_stride = (width * 3 + 3) & ~std::size_t{3};
    const std::size_t image_size = row_stride * height;
    for (std::size_t i = 0; i < 54; ++i) dst[i] = 0;
    dst[0] = 'B';
    dst[1] = 'M';
    write_le32(dst + 2, static_cast<std::uint32_t>(total));
    write_le32(dst + 10, 54);
    write_le32(dst + 14, 40);
    write_le32(dst + 18, static_cast<std::uint32_t>(width));
    write_le32(dst + 22, static_cast<std::uint32_t>(height));
    write_le16(dst + 26, 1);
    write_le16(dst + 28, 24);
    write_le32(dst + 34, static_cast<std::uint32_t>(image_size));

    for (std::size_t row = 0; row < height; ++row) {
        const std::size_t src_row = offset_y + (height - 1 - row);
        const std::uint8_t* y_row = y.data + src_row * y.pitch + offset_x;
        const std::uint8_t* uv_row = uv.data + (src_row / 2) * uv.pitch + offset_x;
        std::uint8_t* out_row = dst + 54 + row * row_stride;
        for (std::size_t x = 0; x < width; ++x) {
            const std::size_t uv_x = x & ~std::size_t{1};
            const int c = static_cast<int>(y_row[x]) - 16;
            const int d = static_cast<int>(uv_row[uv_x]) - 128;
            const int e = static_cast<int>(uv_row[uv_x + 1]) - 128;
            out_row[x * 3 + 0] = clip(rounded(76284 * c + 138438 * d, 65536), 0, 255);
            out_row[x * 3 + 1] = clip(rounded(76284 * c - 13959 * d - 34903 * e, 65536), 0, 255);
            out_row[x * 3 + 2] = clip(rounded(76284 * c + 117489 * e, 65536), 0, 255);
        }
        for (std::size_t p = width * 3; p < row_stride; ++p) out_row[p] = 0;
    }
    return true;
}
} // namespace bgra_nv12
