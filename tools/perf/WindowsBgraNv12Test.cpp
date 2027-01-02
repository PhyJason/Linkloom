#include "../../native/windows_bgra_nv12.h"
#include <algorithm>
#include <array>
#include <cstdio>
#include <cstdlib>
#include <limits>

static void require(bool condition, const char* message) {
    if (condition) return;
    std::fprintf(stderr, "%s\n", message);
    std::exit(1);
}

int main() {
    using namespace bgra_nv12;
    // Independent rounded studio-range BT.709 reference triplets.
    require(luma(255, 0, 0) == 63 && luma(0, 255, 0) == 173 && luma(0, 0, 255) == 32, "primary luma");
    const std::array<std::uint8_t, 40> bgra = {
         0, 0, 255,  23,  0, 0, 255,  34,  255, 0, 0, 56,  255, 0, 0, 67,  13, 13, 13, 13,
         0, 0, 255,  89,  0, 0, 255,  90,  255, 0, 0, 10,  255, 0, 0, 11,  13, 13, 13, 13,
    };
    std::array<std::uint8_t, 12> y{};
    std::array<std::uint8_t, 8> uv{};
    y.fill(42);
    uv.fill(42);
    require(convert({bgra.data(), 36, 20}, {y.data(), 10, 6}, {uv.data(), 4, 8}, 4, 2), "conversion with padded rows");
    const std::array<std::uint8_t, 12> yExpected{63,63,32,32,42,42,63,63,32,32,42,42};
    const std::array<std::uint8_t, 8> uvExpected{102,240,240,118,42,42,42,42};
    require(y == yExpected && uv == uvExpected, "red and blue NV12/padding");
    auto bad = [&](Source src, Plane lumaPlane, Plane chromaPlane, std::size_t w, std::size_t h) {
        require(!convert(src, lumaPlane, chromaPlane, w, h) && y == yExpected && uv == uvExpected,
                "bad dimensions, stride or length must not write");
    };
    const Source src{bgra.data(), bgra.size(), 20};
    const Plane dy{y.data(), y.size(), 6};
    const Plane dc{uv.data(), uv.size(), 8};
    bad(src, dy, dc, 3, 2);
    bad(src, dy, dc, 0, 2);
    bad(src, dy, dc, 4, 1);
    bad(src, dy, dc, (std::numeric_limits<std::size_t>::max)() - 1, 2);
    bad({bgra.data(), 35, 20}, dy, dc, 4, 2);
    bad({bgra.data(), 40, 15}, dy, dc, 4, 2);
    bad(src, {y.data(), 9, 6}, dc, 4, 2);
    bad(src, dy, {uv.data(), 3, 8}, 4, 2);
    require(luma(0, 0, 0) == 16 && luma(255, 255, 255) == 235 &&
            cbBlock(255*4, 255*4, 255*4) == 128 && crBlock(255*4, 255*4, 255*4) == 128, "black/white neutral range");
    // A 2x2 mixed red, green, blue, white block has neutral mean chroma.
    const std::array<std::uint8_t, 16> mixed = {0,0,255,255, 0,255,0,255, 255,0,0,255, 255,255,255,255};
    require(convert({mixed.data(), mixed.size(), 8}, {y.data(), 4, 2}, {uv.data(), 2, 2}, 2, 2) &&
            y[0] == 63 && y[1] == 173 && y[2] == 32 && y[3] == 235 && uv[0] == 128 && uv[1] == 128,
            "4:2:0 averages all four pixels");

    // BMP24 sizing checks including 4-byte row padding and overflow rejection.
    require(bmp24_size(4, 2) == 54 + 12 * 2, "bmp24_size(4, 2)");
    require(bmp24_size(6, 2) == 54 + 20 * 2, "bmp24_size(6, 2) row padding");
    require(bmp24_size(0, 2) == 0 && bmp24_size(2, 0) == 0 &&
            bmp24_size(3, 2) == 0 && bmp24_size(2, 3) == 0 &&
            bmp24_size((std::numeric_limits<std::size_t>::max)() - 1, 2) == 0 &&
            bmp24_size(40000, 40000) == 0, "bmp24_size invalid/overflow");

    // Round-trip primary colors (red, green, blue, white, black) via BGRA -> NV12 -> BMP24.
    const std::array<std::array<std::uint8_t, 3>, 5> primaries{{
        {0, 0, 255},   // red (BGR)
        {0, 255, 0},   // green
        {255, 0, 0},   // blue
        {255, 255, 255},
        {0, 0, 0},
    }};
    auto absDiff = [](std::uint8_t a, std::uint8_t b) { return a > b ? a - b : b - a; };
    for (const auto& bgr : primaries) {
        const std::array<std::uint8_t, 16> block{
            bgr[0], bgr[1], bgr[2], 255, bgr[0], bgr[1], bgr[2], 255,
            bgr[0], bgr[1], bgr[2], 255, bgr[0], bgr[1], bgr[2], 255,
        };
        std::array<std::uint8_t, 4> py{};
        std::array<std::uint8_t, 2> puv{};
        std::array<std::uint8_t, 54 + 8 * 2> bmp{};
        require(convert({block.data(), block.size(), 8}, {py.data(), py.size(), 2}, {puv.data(), puv.size(), 2}, 2, 2),
                "primary BGRA -> NV12");
        require(nv12_to_bmp24({py.data(), py.size(), 2}, {puv.data(), puv.size(), 2}, 2, 2, 0, 0, bmp.data(), bmp.size()),
                "primary NV12 -> BMP24");
        for (std::size_t row = 0; row < 2; ++row) {
            for (std::size_t x = 0; x < 2; ++x) {
                const std::size_t o = 54 + row * 8 + x * 3;
                require(absDiff(bmp[o], bgr[0]) <= 1 &&
                        absDiff(bmp[o + 1], bgr[1]) <= 1 &&
                        absDiff(bmp[o + 2], bgr[2]) <= 1, "primary round-trip BGR accuracy");
            }
            require(bmp[54 + row * 8 + 6] == 0 && bmp[54 + row * 8 + 7] == 0, "primary BMP row padding zeroed");
        }
    }

    // Non-zero even crop (6x4 from padded 10x6 frame at offset_x=2, offset_y=2),
    // bottom-up orientation, and 6*3=18 -> 20 byte row padding zeroing.
    constexpr std::size_t fullW = 10, fullH = 6, srcPitch = 44;
    std::array<std::uint8_t, srcPitch * fullH> fullBgra{};
    for (std::size_t row = 0; row < fullH; ++row) {
        for (std::size_t x = 0; x < fullW; ++x) {
            std::uint8_t b = 16, g = 16, r = 16;
            if (row >= 2 && row < 6 && x >= 2 && x < 8) {
                const std::size_t bx = (x - 2) / 2;
                if (row < 4) {
                    // Top 2 rows of crop: red, green, blue 2x2 blocks.
                    b = bx == 2 ? 255 : 0;
                    g = bx == 1 ? 255 : 0;
                    r = bx == 0 ? 255 : 0;
                } else {
                    // Bottom 2 rows of crop: blue, white, red 2x2 blocks.
                    b = bx <= 1 ? 255 : 0;
                    g = bx == 1 ? 255 : 0;
                    r = bx >= 1 ? 255 : 0;
                }
            }
            const std::size_t o = row * srcPitch + x * 4;
            fullBgra[o] = b; fullBgra[o + 1] = g; fullBgra[o + 2] = r; fullBgra[o + 3] = 255;
        }
    }
    constexpr std::size_t yPitch = 12, uvPitch = 14;
    std::array<std::uint8_t, yPitch * fullH> fullY{};
    std::array<std::uint8_t, uvPitch * (fullH / 2)> fullUv{};
    require(convert({fullBgra.data(), fullBgra.size(), srcPitch},
                    {fullY.data(), fullY.size(), yPitch},
                    {fullUv.data(), fullUv.size(), uvPitch}, fullW, fullH), "crop BGRA -> NV12");
    constexpr std::size_t cropW = 6, cropH = 4, cropStride = 20;
    constexpr std::size_t cropSize = bmp24_size(cropW, cropH);
    static_assert(cropSize == 54 + cropStride * cropH);
    std::array<std::uint8_t, cropSize + 1> cropBmp{};
    cropBmp.fill(0xAA);
    require(nv12_to_bmp24({fullY.data(), fullY.size(), yPitch},
                          {fullUv.data(), fullUv.size(), uvPitch},
                          cropW, cropH, 2, 2, cropBmp.data(), cropSize), "cropped NV12 -> BMP24");
    auto readLe16 = [&](std::size_t o) -> std::uint16_t {
        return static_cast<std::uint16_t>(cropBmp[o] | (cropBmp[o + 1] << 8));
    };
    auto readLe32 = [&](std::size_t o) -> std::uint32_t {
        return static_cast<std::uint32_t>(cropBmp[o]) |
               (static_cast<std::uint32_t>(cropBmp[o + 1]) << 8) |
               (static_cast<std::uint32_t>(cropBmp[o + 2]) << 16) |
               (static_cast<std::uint32_t>(cropBmp[o + 3]) << 24);
    };
    require(cropBmp[0] == 'B' && cropBmp[1] == 'M' &&
            readLe32(2) == cropSize && readLe32(6) == 0 && readLe32(10) == 54 &&
            readLe32(14) == 40 && readLe32(18) == cropW && readLe32(22) == cropH &&
            readLe16(26) == 1 && readLe16(28) == 24 && readLe32(30) == 0 &&
            readLe32(34) == cropStride * cropH && cropBmp[cropSize] == 0xAA,
            "BMP header and sentinel");
    // Bottom-up: BMP row 0..1 correspond to source rows 5..4 (blue, white, red);
    // BMP row 2..3 correspond to source rows 3..2 (red, green, blue).
    const std::array<std::array<std::uint8_t, 3>, 3> bottomExpected{{{255, 0, 0}, {255, 255, 255}, {0, 0, 255}}};
    const std::array<std::array<std::uint8_t, 3>, 3> topExpected{{{0, 0, 255}, {0, 255, 0}, {255, 0, 0}}};
    for (std::size_t bmpRow = 0; bmpRow < cropH; ++bmpRow) {
        const auto& expectedRow = bmpRow < 2 ? bottomExpected : topExpected;
        const std::size_t base = 54 + bmpRow * cropStride;
        for (std::size_t x = 0; x < cropW; ++x) {
            const auto& exp = expectedRow[x / 2];
            const std::size_t o = base + x * 3;
            require(absDiff(cropBmp[o], exp[0]) <= 1 &&
                    absDiff(cropBmp[o + 1], exp[1]) <= 1 &&
                    absDiff(cropBmp[o + 2], exp[2]) <= 1, "cropped bottom-up BGR mismatch");
        }
        require(cropBmp[base + 18] == 0 && cropBmp[base + 19] == 0, "cropped BMP padding not zeroed");
    }

    const auto expectedCrop = cropBmp;
    auto badBmp = [&](Source sy, Source suv, std::size_t w, std::size_t h,
                      std::size_t ox, std::size_t oy, std::uint8_t* dst, std::size_t dsz) {
        require(!nv12_to_bmp24(sy, suv, w, h, ox, oy, dst, dsz) && cropBmp == expectedCrop,
                "invalid nv12_to_bmp24 call must fail without writing");
    };
    const Source goodY{fullY.data(), fullY.size(), yPitch};
    const Source goodUv{fullUv.data(), fullUv.size(), uvPitch};
    badBmp({nullptr, fullY.size(), yPitch}, goodUv, 4, 2, 0, 0, cropBmp.data(), cropSize);
    badBmp(goodY, {nullptr, fullUv.size(), uvPitch}, 4, 2, 0, 0, cropBmp.data(), cropSize);
    badBmp(goodY, goodUv, 4, 2, 0, 0, nullptr, cropSize);
    badBmp(goodY, goodUv, 0, 2, 0, 0, cropBmp.data(), cropSize);
    badBmp(goodY, goodUv, 4, 0, 0, 0, cropBmp.data(), cropSize);
    badBmp(goodY, goodUv, 3, 2, 0, 0, cropBmp.data(), cropSize);
    badBmp(goodY, goodUv, 4, 3, 0, 0, cropBmp.data(), cropSize);
    badBmp(goodY, goodUv, 4, 2, 1, 0, cropBmp.data(), cropSize);
    badBmp(goodY, goodUv, 4, 2, 0, 1, cropBmp.data(), cropSize);
    badBmp(goodY, goodUv, 4, 2, (std::numeric_limits<std::size_t>::max)() - 1, 0, cropBmp.data(), cropSize);
    badBmp(goodY, goodUv, 4, 2, 0, (std::numeric_limits<std::size_t>::max)() - 1, cropBmp.data(), cropSize);
    badBmp({fullY.data(), yPitch * 5 + 7, yPitch}, goodUv, 6, 4, 2, 2, cropBmp.data(), cropSize);
    badBmp({fullY.data(), fullY.size(), 7}, goodUv, 6, 4, 2, 2, cropBmp.data(), cropSize);
    badBmp(goodY, {fullUv.data(), uvPitch * 2 + 7, uvPitch}, 6, 4, 2, 2, cropBmp.data(), cropSize);
    badBmp(goodY, {fullUv.data(), fullUv.size(), 7}, 6, 4, 2, 2, cropBmp.data(), cropSize);
    badBmp(goodY, goodUv, cropW, cropH, 2, 2, cropBmp.data(), cropSize - 1);

    std::puts("BGRA -> BT.709 studio-range NV12 -> BMP24 passed primary colors, chroma blocks, crop, padding, orientation and bounds tests");
}
