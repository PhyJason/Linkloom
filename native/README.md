# Windows H.264 编解码桥接

`windows_h264.cpp` 通过 Microsoft Media Foundation 提供 H.264 编码和解码，`src/windows_h264.rs` 提供 Rust 安全封装。只有 Windows MSVC 桌面构建编译本模块，Android 不链接。此桥接不采屏、不播放、不连网；调用方提供已获授权、尺寸固定的 BGRA/NV12 或 Annex B 码流。未接入正式远控会话。

- 用专用 MTA 工作线程创建、使用并关闭 `Encoder` / `Decoder`；对象不能跨线程移动。编码端读取所有可用输出后再提交下一帧；`Submitted::Pending` 表示该次输入没有被接受。异步驱动只轮询已就绪事件；同步编解码仍不应运行在 UI 线程。
- `AccessUnit` 为 Annex B，包含 100 ns 单位的时间戳、时长、是否为 IDR 和来自 SPS 的 `profile_level_id`。每个 IDR 包含 SPS/PPS，单包最多 2 MiB，最多排队 4 个单元。设置超限或编解码错误终止，不跳过尚有引用依赖的帧。后续 RTP 层仍需分片、发送顺序、拥塞策略、请求 IDR 与重建会话。
- `Decoder`（C ABI `ll_h264_decoder_*`）接收 Annex B 访问单元并输出 `DecodedFrame`（自下而上 24 位 BGR BMP，按 `MF_MT_MINIMUM_DISPLAY_APERTURE` 偶数对齐裁剪并做 BT.709 studio-range NV12 逆转换，单帧上限 `1920*1080*3+54` 字节，最多排队 4 帧）。每次输出前读取当前 `IMFMediaType`，UV 平面按编码高度 `coded_h` 偏移。
- `request_keyframe()` 将请求合并，交给下一个接受的输入；收到真实 IDR 前不表示恢复成功。硬编由调用方显式要求，初始化失败不会静默换成软件。分辨率、FPS、码率初始化后不可在同一对象上改；重配需重建并重新协商，不能用假承诺覆盖。
- 本机用软件和 AMD 硬编分别通过了合成 BGRA/NV12 输入、帧时间戳和指定 IDR（带 SPS/PPS）测试，以及 320×180 软件编解码往返和丢帧后 IDR 恢复测试。核心实编实解、DXGI 尝试和测试边界见[独立探针](../tools/perf/WindowsH264Loopback.md)。

```powershell
cargo test --locked windows_h264::tests -- --nocapture
cargo test --locked windows_h264::tests::software_bgra_nv12_and_requested_idr -- --exact
cargo test --locked windows_h264::tests::software_encode_decode_round_trip_and_idr_recovery -- --exact --nocapture
cargo test --locked windows_h264::tests::hardware_bgra_nv12_and_requested_idr -- --exact --ignored
```
