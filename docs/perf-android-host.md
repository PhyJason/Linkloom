# 安卓作为被控端：重复画面编码

本轮只改已授权投屏之后的 RGBA 编码路径。每个会话缓存上一张活动像素和该 JPEG。缓存命中须每个可见 RGBA 字节完全一致，行填充不算画面；任何字节不同都按原 JPEG 配置重新编码。遇到连续变化会暂时跳过比较，以减少动态画面的额外成本。仍按原节奏提交新采样、读帧并发送静止心跳，未修改帧率限制、分辨率、触控鲜活性或授权、超时、停止规则。缓存属于编码线程的本次会话，不引用已释放的系统帧，不会持久化。

## 实测

在桌面 JVM 中，使用生产代码的缓冲比较逻辑，合成 960 × 540 画面并故意添加行填充。对照是原来的逐帧复制并编码，两个分支都使用 JDK ImageIO JPEG（不声称与安卓 Bitmap 编码器相同）。每组 160 个画面完全相同的新采样；三组结果如下：

| 样本 | 原路径，编码 160 次 | 新路径，编码 1 次 | 倍数 |
| --- | ---: | ---: | ---: |
| 1 | 4,063.27 ms | 125.04 ms | 32.50× |
| 2 | 4,271.22 ms | 120.50 ms | 35.45× |
| 3 | 4,223.45 ms | 125.12 ms | 33.76× |

还验证了非零起始偏移、无需末行填充、最后一个有效字节变化不会命中、短缓冲会拒绝、连续变化后会恢复缓存、不同会话首次必重新编码。Android API 35 资源和 Java 编译、D8（最低 API 26）已通过；没有真机或 Android 实际编解码器耗时数据。系统未产生新采样时，原版也会复用 JPEG；上述倍率只适用于系统反复送来相同画面的测试，不是帧率、发送速率或整机倍率。

在完成 `android/build.ps1` 的资源与 Java 编译阶段后，用其中的 classes 路径和 Android SDK 重跑，无需设备、投屏、联网或签名材料：

```powershell
$cp = "<生成的 classes 目录>;$env:ANDROID_HOME/platforms/android-35/android.jar"
& "$env:JAVA_HOME/bin/javac.exe" --release 17 -classpath $cp -d "<生成的 classes 目录>" tools/perf/PerfAndroidHost.java
& "$env:JAVA_HOME/bin/java.exe" '-Djava.awt.headless=true' '-Xmx256m' -classpath $cp app.linkloom.PerfAndroidHost
```

缓冲比较使用 [早期 Android API 已提供的 `ByteBuffer.equals`](https://developer.android.com/reference/java/nio/ByteBuffer#equals(java.lang.Object))，避免引入较新的 `mismatch` 接口。可见区边界依据 [Image.Plane 的缓冲区契约](https://developer.android.com/reference/android/media/Image.Plane#getBuffer())，最后一行允许没有行填充。
