# Windows H.264 串流可行性探针

这不是远控客户端或游戏性能报告。默认探针把活动图案转成 NV12，经 Windows Media Foundation 编成 H.264 Annex B，再从实有码流解出 NV12，并检查每帧时间戳、首个 IDR、帧数和抽样亮度。默认不采集屏幕，没有输出文件，不访问网络或音频设备，不需要管理员或第三方编解码器。

## 运行

在 Visual Studio x64 开发者 PowerShell，从仓库根目录运行（需安装 C++ 工具和 Windows SDK）：

```powershell
New-Item -ItemType Directory -Force .qa | Out-Null
cl.exe /nologo /std:c++17 /O2 /EHsc /W4 /Fo.qa\WindowsH264Loopback.obj /Fe.qa\WindowsH264Loopback.exe tools\perf\WindowsH264Loopback.cpp /link ole32.lib mfplat.lib mf.lib mfuuid.lib
.\.qa\WindowsH264Loopback.exe software 1280 720 60 8000 120
.\.qa\WindowsH264Loopback.exe hardware 1280 720 120 12000 240
.\.qa\WindowsH264Loopback.exe hardware 1920 1080 60 12000 120
```

参数是编码器、宽、高、目标 FPS、目标 kb/s、帧数，可选 `new.h264` 会写入真实的合成码流（拒绝覆盖已有文件）。例如：

```powershell
.\.qa\WindowsH264Loopback.exe software 320 192 60 1500 2 .qa\rtc-h264-fixture.h264
```

硬件模式会激活 `MFTEnumEx` 返回的硬件 H.264 编码器；没有时失败，不静默退到软件。解码使用微软的 H.264→NV12 MFT；此探针不配置 GPU 解码设备。使用低延迟设置、关闭 B 帧、申请 CBR，程序分别打印 API 是否接受。输入测试不会按帧率休眠，吞吐包含图案生成和本地两端处理；延迟从提交编码到验证解码，不含源采集、网络、显示和输入。码率是输出字节按媒体时间除得，非网卡吞吐；`before_drain` 表示在终止输入和清空缓冲前已经得到的帧数。

## 本机实测

AMD Radeon(TM) Graphics，驱动 `27.20.14026.0`；硬编 MFT：`AMDh264Encoder`。以下为单轮合成测试，不以最高一次外推游戏表现：

| 输入目标 | 编码 | 解码/清空前 | 吞吐 | 提交到解码 P95 |
| --- | --- | ---: | ---: | ---: |
| 720p60 / 8 Mb/s | 软件 | 120/120 | 94.9 fps | 10.54 ms |
| 720p60 / 8 Mb/s | AMD 硬编 | 120/119 | 87.2 fps | 20.84 ms |
| 720p120 / 12 Mb/s | 软件 | 240/240 | 140.3 fps | 7.11 ms |
| 720p120 / 12 Mb/s | AMD 硬编 | 240/239 | 96.4 fps | 19.44 ms |
| 1080p60 / 12 Mb/s | 软件 | 120/120 | 56.4 fps | 20.90 ms |
| 1080p60 / 12 Mb/s | AMD 硬编 | 120/119 | 58.1 fps | 32.02 ms |

未启用解码器的 `MF_LOW_LATENCY` 属性时，720p60 软件测试有 36/120 帧留到结束清空才输出，同样量法的 P95 在这一轮由约 224 ms 降到 10.54 ms。仅看编解码器是否注册、平均速度或设置项里的帧率，会错过这类积压。硬编并不自动更快：在这台机器上，硬编 720p120 和 1080p60 的连通成功不代表达到对应吞吐。正式游戏档不能仅凭本地环回打勾。

## 强制关键帧恢复

将最后一个参数设为 `--recover`：丢弃前半段编码输出，在中点请求 IDR，并从该帧起把后半段送入此前没有接收过画面的解码器。验证中点确实是 IDR，且剩余帧时间戳与抽样亮度匹配。Microsoft 软件编码 360p60 解出 30/30 帧，AMD 硬件编码 720p60 解出 60/60 帧。这是编码器与解码器实验，未把 RTP 的 PLI 接到此编码器，也未模拟网络乱序或画面丢包重传。

## 对照与正式验收

[BilldDesk 开源媒体路径](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/utils/network/webRTC.ts)接收原生 WebRTC 音视频轨，通过发送端参数调整视频码率，控制消息走独立 DataChannel；不是在可靠消息通道不断推送 JPEG。这里验证的是未来原生视频轨的编解码之一，不复制上游凭据、商用实现或服务。Windows API 依据：[H.264 编码器](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-encoder)、[解码器](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-decoder)、[低延迟属性](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-low-latency)。

1. 用受授权的实际采屏接入编解码，记录采集、编码、网络、解码、送显和输入各阶段，按 FPS / 码率 / 分辨率测实际值。分开报主机和来宾 CPU/GPU、采样帧率及连续稳定帧率。
2. 走真正独立的媒体通道，测试拥塞、乱序、损失与关键帧恢复。在 H.264 上不能像独立 JPEG 画面一样不加区分丢弃参考帧；必须让编码器或传输栈在截止时间后恢复同步。异步 MFT 在正式路径应采用事件唤醒，避免探针的主动轮询。
3. 用两台实体设备、可重复游戏片段和已授权的输入路径测端到端延迟、P95 卡顿、键鼠状态收尾、直播音画同步和断线回收。低延迟模式下应保持系统安保边界，不安装输入绕过驱动。这些项目不是该探针的通过项。

## BGRA 桥接和测试

参考路径把同设备的 `DXGI_FORMAT_B8G8R8A8_UNORM` 纹理复制进可读 staging，在 CPU 按对齐后的行距读取，使用 BT.709 矩阵转换为 studio-range NV12，色度取 2×2 方块平均。像素在本进程内存中，释放 Windows 自有纹理后才把自有 NV12 数据交给异步编码器。此实现**不是零拷贝**，也不处理 HDR、旋转、缩放或跨 GPU 拷贝。

```powershell
cl.exe /nologo /std:c++17 /O2 /EHsc /W4 /WX /Fo.qa\WindowsBgraNv12Test.obj /Fe.qa\WindowsBgraNv12Test.exe tools\perf\WindowsBgraNv12Test.cpp
.\.qa\WindowsBgraNv12Test.exe
.\.qa\WindowsH264Loopback.exe software 1280 720 60 8000 120 --bgra
.\.qa\WindowsH264Loopback.exe hardware 1280 720 60 8000 120 --bgra
```

`--bgra` 从合成 D3D11 纹理读回，不用桌面内容。本机 720p60 的软件、AMD 硬件编码均解出 120/120；以上模块串接吞吐分别为 67.7 和 72.0 fps，合成、上传、读回与色彩转换合计约 9.4 ms/帧。结果不包括网络和客户端送显，不代表远程游戏帧率。纯转换测试独立检查三原色、4:2:0 色度采样、行填充、最短合法缓冲和异常尺寸。

仅为本机用户主动发起的诊断提供独立 `--desktop ENCODER OUTPUT SECONDS FPS KBPS` 路径；需先用 [DXGI 探针](WindowsDxgiCaptureProbe.md) 的 `--list` 指定确切屏幕。采集上限为 10 秒，不提供文件或网络出口，拒绝 HDR、旋转、超出 1080p、访问丢失与标记为受保护内容的采样，不会切换到其他屏幕。桌面桥接经本机 1920×1080 SDR 主屏实测；使用 AMD 硬编和微软软解，设置 60 fps、10 Mb/s，带 SDR 检查的正式探针在 4 秒内解出 9/9 个桌面更新。前一轮未加 SDR 检查时解出 135/135 个更新。两轮桌面活动不同，只证明从采集到解码的本机路径可运行，不证明持续 1080p60、网络性能或游戏延迟。
