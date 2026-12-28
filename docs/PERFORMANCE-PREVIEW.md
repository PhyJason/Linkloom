# Windows 性能预览验收

基线为 `ce02b69`（Linkloom 0.7.0）。预览保留三档最大画面尺寸、JPEG 质量参数、采集间隔、会话授权以及文件的原有校验流程；传到 WebView2 的 JPEG 字节不重新压缩。Android 的发布包和状态载荷保持不变。

| 场景 | 基线 → 预览 | 口径 |
| --- | --- | --- |
| 文件页的进度刷新 | 19.14 → 0.020 ms/次（约 957 倍） | 离线 Edge；同时发送和接收各 64 项、64 项对方清单、32 条聊天；120 次一批，取 7 批中位数。仅计同步 JS 和 DOM 更新，不是实际传输速度 |
| 单次进度 IPC 文本 | 10,880 → 52 字节 | 同一份合成状态，仅字节计数变化时才走增量；列表、输入焦点、光标和滚动位置原位保留 |
| 720p 静态画面编码缓存 | 3,796,043 → 109,676 字节（约原来的 1/35） | 缓存保留的 JPEG 和原始像素副本 / 像素指纹；不含采集缓冲、WebView2 或进程总内存 |
| WebView2 的远控画面交付 | Base64 脚本 → 原始 JPEG；相同 JPEG 只发送光标和心跳 | 隔离窗口实测相同画面不替换现有图像，光标仍更新；离线 Edge 的三次拉取（首帧、重复、变化）有两次 JPEG 响应体，变化后重新解码 |

编码缓存以少量 CPU 换内存。该机交替复测两轮，合成静止帧的编码/缓存路径由 1.26–1.67 ms/帧变为 2.11–2.35 ms/帧。新路径不降低采集帧率；这个数字也不含接收侧避免重复解码的收益。连续变化时仍会暂时绕开缓存。尚未测量实体多机环境中的远控端到端延迟、冷启动或全进程内存。

页面入场、连接成功、拖放和弹窗有有限时长的过渡，进度条在原位平滑更新。通过浅色及 820×580 深色窄窗复查；用户关闭动效或系统要求减少动态效果时不会播放这些过渡。

## 复跑

本机有 Edge 和 Playwright Core 时，在仓库根目录执行。如果 Playwright Core 不在 Node.js 的默认模块搜索路径，可将 `LINKLOOM_PLAYWRIGHT` 指向已安装的模块，`EDGE_PATH` 可指定 Edge 可执行文件。设置 `LINKLOOM_QA_SHOTS=.qa/perf-preview` 可输出合成测试截图。

```powershell
node tools/perf/DesktopProgress.cjs ce02b69
cargo test --release --locked screen::tests::synthetic_encoder_benchmark -- --ignored --exact --nocapture
cargo test --locked desktop::native_ui_smoke -- --ignored --exact --nocapture
```

最后一项会打开一个隔离的隐藏 WebView2 窗口，只注入合成画面。
