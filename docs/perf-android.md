# Android 画面性能验证

本轮不修改分辨率、JPEG 质量回退、帧率上限、投屏授权、触控范围、会话绑定、停止规则和线协议。

| 路径 | 原实现 | 优化 |
|---|---|---|
| 手机查看电脑 | 每个 JPEG 先做边界检查，再生成 Bitmap；仅光标变动也重复解码 | 复用当前会话上一张已验证、内容完全相同的 JPEG 对应 Bitmap；保留光标与心跳。任何 JPEG 字节不同仍按原流程解码；停止或者换连接立即丢弃缓存 |
| 手机发送投屏 | 为每个 JPEG 用 `toByteArray()` 从 Java 输出缓冲复制一次，再由 JNI 复制到 Rust | 内存中的 Java 工作缓冲按有效长度同步过桥，JNI 仍校验 400 KiB 上限、源数组长度和 JPEG 首尾标记，只复制使用的字节 |
| 手机接收画面 | Rust 拼接光标和 JPEG 到临时 Vec，再复制进 Java 数组 | 直接把 4 字节光标头和 JPEG 写入最终 Java 数组，不再拼接大 Vec |

缓存额外保留一份最多 400 KiB 的有效 JPEG，不接触屏幕外或其他会话的画面，也不持久化。不复用可写像素内存，避免 RenderThread 引用刚被回收的 Bitmap。

## 可复现实验和结果

在 Windows CLI 上，以确定性生成的 `960×540`（25,379 字节 JPEG）合成静止帧测试生产的 `DesktopSurface.sameJpeg` 比较函数。210 帧的 JPEG 相同，只有光标字节变化。旧逻辑和新逻辑的完整解码均用同一 JDK ImageIO 后端，运行三组：

| 指标 | 旧逻辑 | 优化逻辑 |
|---|---:|---:|
| 完整解码次数 | 210 | 1 |
| 每组耗时范围 | 2796.88–2957.49 ms | 12.08–19.42 ms |
| 各组速度倍率 | 基准 | 150.7×、231.6×、196.0× |

切换不同画面的对照组 30/30 均解码。还验证了 JPEG 尾部的一字节变化不会命中缓存。该数字是静止画面合成负载的 CPU 解码路径，不是 Android 真机速度、实时帧率、文件传输速率或应用整体提速；动态帧仍须正常解码。

若在开发机复验，可使用 `tools/perf/PerfAndroidStill.java`；先按 `android/build.ps1` 的资源与 Java 编译命令生成 classes 目录（无需签名或安装），再从项目根运行：

```powershell
$cp = "<生成的 classes 目录>;$env:ANDROID_HOME/platforms/android-35/android.jar"
& "$env:JAVA_HOME/bin/javac.exe" --release 17 -classpath $cp -d "<生成的 classes 目录>" tools/perf/PerfAndroidStill.java
& "$env:JAVA_HOME/bin/java.exe" '-Djava.awt.headless=true' '-Xmx256m' -classpath $cp app.linkloom.PerfAndroidStill
```

API 35 的资源/Java 编译和 D8（min-api 26），以及 Android 三 ABI 的 Rust release 编译检查均已通过。未操作真实设备、桌面、投屏会话、系统设置或防火墙。
