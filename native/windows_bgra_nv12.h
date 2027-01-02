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
} // namespace bgra_nv12
