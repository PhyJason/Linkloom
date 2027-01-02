# 串流与 BilldDesk 对照验收

功能验收状态只用「已验」「本机实验」「待验」。可重现的模块实验不是产品端到端验收。旧功能见 [BilldDesk 对照](BILLDDESK-PARITY.md)，操作见 [远控手册](REMOTE-WORKSPACE.md)。

## 参照实现

BilldDesk 的[公开桌面抓屏](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/views/remote/index.vue#L704-L716)关掉了音频；[媒体轨与信令](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/hooks/webrtc/remoteDesk.ts)使用 WebRTC，[RTP 发送参数](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/utils/network/webRTC.ts#L147-L172)设置编码码率上限，输入走数据通道。[帧率参数](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/utils/index.ts#L41-L66)是请求值，不保证实测帧率。Linkloom 的自定义输入不局限于对照软件页面的预设。

Pro 的硬件编解码、零拷贝和游戏功能不是这套公开实现；仅将公开明确列出的功能作为独立验收目标。自建账号、信令和中继使用自己的端点；不复用上游凭据、驱动或绕过应用与系统防护。

## 串流门槛

| 功能 | 当前证据 | 验收条件 |
| --- | --- | --- |
| 自定义 FPS / 码率 | Windows 与 Android 控制端自由输入；Windows 发送端 JPEG 路径有帧率和负载节奏限制。 | 两台不同机器分别填写 73/120 fps 和非预设码率，验证生效、清空恢复、非法值和旧端回退；记录配置和实际指标。 |
| Windows 系统声音 | 使用 [WASAPI 回采](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording)，不使用麦克风。产品路径与验证状态见同版本发布记录。 | Windows 双机播提示音、静音、撤销、换屏、锁屏、断线；停止后不能继续播缓存；测 10 分钟断续、延迟和屏音同步。Android 收听／被控系统音频分别实测，不以 Windows 代替。 |
| H.264 硬件编码 | **本机实验**：Windows `WebRTC 直连` 会话已打通合成帧 H.264 软件编码 → RTP 传输 → RTCP PLI 恢复 → 解码为 BMP、实时改帧率重建以及 JPEG 回退；双机真实桌面/游戏吞吐、延迟与硬件编码器实测仍**待验**。旧合成探针见 [WindowsH264Loopback.md](../tools/perf/WindowsH264Loopback.md)。 | DXGI/WGC 捕获到低延迟 Media Foundation 硬件编码、RTP 传输、解码显示完整链路；双机实测软件回退、换屏、设备失效、关键帧恢复。 |
| H.265/AV1/VP8/VP9、4:4:4、10-bit、零拷贝 | Pro 有文档；未验。 | 每种编解码能力、色度/位深、复制路径独立实测，不能用 H.264 一条数据替代。 |
| 独立音视频轨与公网路径 | **本机实验**：Windows MSVC 本机回环已验证独立 WebRTC H.264 视频轨的协商、PLI 关键帧恢复、参数重建与 JPEG 回退；双机真实桌面、公网直连/TURN 与 Android H.264 解码**待验**。 | 单独音视频轨、追帧与拥塞控制；两个独立公网网络分别验直连、TURN、TCP 回退，不泄漏跨会话数据。 |
| 游戏输入 | 现有正式版是绝对定位与普通按键；未验相对鼠标游戏体验。 | 游戏场景测相对鼠标、按键映射、捕获焦点和释放按键。失焦、停止或断网必须解除捕获；拒绝合成输入的游戏不保证支持。 |

在两台目标机器上分别跑 720p60、1080p60、720p120。使用持续运动画面，分别记录实际采集帧率、编码帧率、解码帧率、呈现帧率、丢帧、码率、CPU/GPU 和输入到显示延迟的 p50/p95；每档至少 10 分钟，注明显示器刷新率、两台硬件与网络。应用层 RTT 和合成编码耗时不能替代输入到显示延迟。

## 其余功能门槛

| 范围 | 验收条件 |
| --- | --- |
| 同屏、并行会话、屏幕墙、群控 | 至少三台设备、两条独立会话与授权，拒绝单台不能影响或授予另一台；测布局、切流、单控/群控冲突与 CPU/GPU。 |
| Windows／Android／macOS／浏览器；计划中的 Linux 和 iOS | 每一条支持方向分别验看、控、触控、文件、自动恢复和安全提示。独立浏览器会话须使用有效、可撤销的授权，不把密码放进 URL。 |
| 文件、剪贴板、设备簿、托盘、自启、唤醒、更新和安装 | 新装与旧版本覆盖，权限与数据不丢失；双向文件校验、多文件、重名、断线取消、同步停止，Wi-Fi 和有线分别验证；本地更新不能冒充远程更新。 |
| 账号、设备码、团队权限、审计、黑名单、后端、私有化 | 自定义设备码不能撞号或作为唯一授权依据；用独立测试账号验证最小权限、跨组织隔离、封禁、离线和撤销；记录部署升级和回滚。 |
| 虚拟显示／扩展屏、隐私屏、虚拟声卡、远程录制 | 组件明确选择安装；用户可见状态和紧急停止；拔屏、停用、断线、锁屏后恢复；录制需单独允许。 |
| 手册、键盘与无障碍体验 | 连接为首页；授权提示可见；关键动作能用键盘与触摸操作；说明留手册；回归暗色、小尺寸、DPI 和实际连接从发起到关闭。 |

## Repeatable host workload

Open [stream-motion.html](../tools/perf/stream-motion.html) on the host in a foreground browser window. It works offline and sends no data. Keep the controller's decode statistics visible. Film both displays in the same shot: match the frame numbers to estimate display-to-display lag, and use the first local and remote color changes after a click or Space to isolate the return video delay. To measure full input-to-photon instead, include the physical controller key/button in the shot or use a synchronized input indicator. Record camera frame rate and measurement uncertainty. The source counter measures browser callbacks, not physical refresh; the test pattern is not a substitute for a game trial.
