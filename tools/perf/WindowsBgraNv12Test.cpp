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
    std::puts("BGRA -> BT.709 studio-range NV12 passed primary colors, chroma blocks, pitch/size and bounds tests");
}
