# DXGI 游戏画面采集探针

用于验证 Windows Desktop Duplication 初始化、所选显示器的画面更新节奏和更新区域元数据；不是游戏帧率或端到端延迟测试。程序不会把 GPU 画面读回 CPU、显示、保存或发送，不生成截图，不安装驱动，不打开其他桌面。

在 Visual Studio x64 开发者 PowerShell 中，从仓库根目录运行：

```powershell
New-Item -ItemType Directory -Force .qa | Out-Null
cl.exe /nologo /std:c++17 /O2 /EHsc /W4 /WX /Fo.qa\WindowsDxgiCaptureProbe.obj /Fe.qa\WindowsDxgiCaptureProbe.exe tools\perf\WindowsDxgiCaptureProbe.cpp /link dxgi.lib d3d11.lib
.\.qa\WindowsDxgiCaptureProbe.exe --self-test
.\.qa\WindowsDxgiCaptureProbe.exe --list
```

`--self-test` 只验证合成矩形的边界、聚合与故障分类，不创建 DXGI 对象；`--list` 只列出已连接到桌面的显示器名称，不启动采集。两项均在本机编译、运行通过。实际运行前，先由本机用户确认所选显示器，并关闭不适合用于试验的内容：

```powershell
.\.qa\WindowsDxgiCaptureProbe.exe --capture '\\.\DISPLAY1' 3
```

用自己的 `--list` 输出替换显示器名称。时长 1–30 秒，`Ctrl+C` 可提前停止。

- `desktop` 仅统计确有画面更新且未标为受保护的帧；`pointer_only` 单列。`timeout` 不表示故障，桌面静止时可能一直等待。`accumulated_extra` 是系统累计的额外更新，不是网络丢包。
- `present_age` 是本机呈现时间戳到捕获取回（QPC）的时间。`acquire_wait` 包含等待新内容的时间，不能把静止窗口的等待算作游戏延迟。`metadata` 包含检查纹理规格与脏区/移动区域读取，不含像素复制、色彩转换、编码、网络、解码或送显。
- 区域数量、面积只输出聚合值，面积相加不是去重后的真实像素变化。DXGI 会合并矩形，保护画面和旋转显示器需要单独验收。探针不会试图还原被系统遮蔽的内容。
- 访问丢失、会话断开或权限变化返回 2，重新采集需要本机重启此次探针；设备不支持或重置返回 3。不会自动切换显示器、复用旧纹理或访问受保护桌面。

## 本机采集实测

主显示器 1920×1080，运行 3.021 s，成功取回 10 个画面更新，未遇到受保护帧或无效矩形，106 次等待超时。10 个样本的呈现到取回 p95 为 0.240 ms，元数据读取 p95 为 0.026 ms。桌面没有运行持续负载，观测更新率 3.3 次/秒不是采集性能上限；样本很少，也不含像素转换、编码、传输或远端显示。

后续串流应避免把探针持有的系统纹理直接交给异步编码器：帧释放前将授权内容转换到自有 NV12 池，再交给编码器并维护明确的表面生命周期。[Desktop Duplication API](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api) · [AcquireNextFrame](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutputduplication-acquirenextframe) · [H.264 环回](WindowsH264Loopback.md)
