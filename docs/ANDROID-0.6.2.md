# 连屿 Android 0.6.2 · 安装包与性能

这版只更新 Android；Windows 0.6.1 可继续连接。保留互传、剪贴板、虚拟键鼠、双向远控、自建中继、UDP 直连及账号入口。不改变线协议、画质和授权。

## 两种安装包

- **默认压缩包**：标准 APK ZIP/Deflate，由 Android 安装器解包原生库。通用包仍含三种 ABI；绝大多数新手机可选更小的 `arm64-v8a` 包。不确定选通用包。
- **不压缩原生库**：用 `android/build.ps1 -UncompressedNative` 构建，保留直接从 APK 映射加载的方式。下载安装字节数、安装时长、安装后占用是不同指标，未做真机对照。

两种打包均检查 ELF 加载段的 16 KiB 对齐。使用 Android NDK 的打包重定位（API 23+），不使用 Android 28 才支持的 RELR；最低系统仍是 Android 8.0（API 26）。只在账号地址校验与 HTTP 客户端相关 crate 使用大小优化级别，不把远控、传输和加密热路径全局切换到 `-Oz`。见 [Android 原生库提取说明](https://developer.android.com/guide/topics/manifest/application-element#extractNativeLibs)、[16 KiB 兼容规则](https://developer.android.com/guide/practices/page-sizes) 与 [NDK 打包重定位](https://android.googlesource.com/platform/ndk/+/ndk-r28-release/docs/BuildSystemMaintainers.md#relr-and-relocation-packing)。

## 速度改动

- **安卓作为被控端**：仅在所有可见像素完全匹配时复用 JPEG；持续变化时暂时跳过比较，仍以原画质、频率和协议传输。桌面 JVM 合成输入里，160 次重复画面的编码从 160 次变成 1 次，编码路径约快 32.5–35.5 倍。见 [编码测试](perf-android-host.md)。
- **安卓作为控制端**：解码工作线程从 130 ms 空轮询改为等待当前已授权会话的新帧信号。仍只保留最新帧，保留原解码速率上限、画面超时和主动停止。合成测试只量空闲解码器的排队时间，不包含 JNI、解码、网络或渲染。见 [唤醒测试](perf-android-wakeup.md)。

在项目根目录运行以下命令，复核下载体积及原生库体积：

```powershell
.\tools\perf\MeasureAndroidApk.ps1 dist/Linkloom-Android-0.6.1.apk dist/Linkloom-Android-0.6.2.apk dist/Linkloom-Android-0.6.2-arm64-v8a.apk
```

合成热点不能作为帧率、整套软件速度、传输带宽或真实设备体验的倍数。

## 正式测试签名包：下载大小

| 相同架构对比 | 0.6.1 字节数 | 0.6.2 字节数 | 减少 |
| --- | ---: | ---: | ---: |
| 通用（三种 ABI） | 12,579,868 | 6,132,763 | 51.2% |
| ARM64 | 4,596,617 | 2,179,976 | 52.6% |
| ARMv7 | 3,163,019 | 1,831,818 | 42.1% |
| x86_64 | 5,157,766 | 2,302,853 | 55.4% |

按相同 ABI 对比，下载包约减半，并未达到 10 倍。此轮检查编译、APK 签名和对齐，没有进行安卓真机安装或测速。

