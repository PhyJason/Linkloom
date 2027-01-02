# BilldDesk 开源版对照

截图展示的是 **BilldDesk Pro**。对照以 MIT 开源仓库 [`ad7c2f9` 的说明和源代码](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/README_OpenSource.md) 为准，而不是把 [Pro 功能与实测](https://github.com/galaxy-s10/billd-desk#实测) 算作开源版。Pro 报告的 2K/60、2K/120 等是在指定硬件上的样例，不是 Linkloom 的指标。Linkloom 独立实现，不引入对方代码、二进制、驱动、服务地址或凭据。

## 预览 15 源码复核与迁移清单

已获取这三个公开仓库的完整追踪文件，以下是按 README、入口、远控界面、媒体/信令和后端路由逐模块对照，并非逐行安全审计，也没有运行对方的软件：

- [客户端 ad7c2f9](https://github.com/galaxy-s10/billd-desk/tree/ad7c2f98609ed36718029a734872a0ce91265907)：191 个文件，MIT。Electron 本机桥接、Vue/Web 客户端、设置、设备管理、多会话视图，以及 [WebSocket 信令](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/utils/network/webSocket.ts) 和 [WebRTC 处理](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/utils/network/webRTC.ts)。公开树未见完整的 Flutter 客户端工程，文档中的移动端能力不能一概按源码实证。
- [服务端 c73983e](https://github.com/galaxy-s10/billd-desk-server/tree/c73983e543341c08ce9e4fb7c52446be50b6c6a2)：250 个文件。设备登录、连接校验、设备更新、版本检查、角色与日志。还混有直播、商城、登录渠道等模块，不属于 Linkloom 远控需求，不移植。仓库未给出与客户端同样的 MIT 许可声明，不视为可直接复用。
- [后台 33ea0da](https://github.com/galaxy-s10/billd-desk-admin/tree/33ea0da42047cee2d232eeaa769b250c92d05397)：23 个文件，主要是说明和截图；不能把控制台截图当作随仓库交付的后台实现。
- [Pro 功能表与源码说明](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/README.md#billddesk-pro源码) 明确说明 Pro 不开源。以下标为 **Pro 文档** 的项目没有声称读过其实现。

| 分组 | 上游能力和证据 | Linkloom 的现状或接入顺序 |
| --- | --- | --- |
| 建链与部署 | 客户端有 WebRTC 轨道、DataChannel、WebSocket、可配置 ICE；服务端有设备校验、账号和版本接口。开源文档还列自定义设备码、密码、API/信令/中继、私有化，Docker 一键部署未勾选。 | 已有同网段数据通道与自建中继。跨公网媒体路径先做显式自建信令、STUN/TURN 和失败回退，不借用上游节点或凭据。 |
| 画面与编码 | 开源页面有画质、分辨率、帧率、码率及媒体偏好。**Pro 文档**另列 H.264/H.265、AV1、VP8/VP9、4:2:0/4:4:4、8/10 bit、硬件编解码和零拷贝。 | 已有截图/MJPEG、画质、最高 60 fps 档和刷新统计；本轮增加双方协商的应用层往返延迟。预览 16 增加独立分辨率；仍缺码率控制与硬编 H.264，不能把现有数据通道叫作媒体轨道。 |
| 键鼠与系统操作 | 已见快捷组合键、输入模拟、网页远控；**Pro 文档**另列相对/智能鼠标、按键映射、低延迟模式，以及显示桌面、任务视图、任务管理器、资源管理器、设置和电源/注销/锁定操作。 | 先做用户可见、可停止的输入与常用普通快捷键。不会实现规避防护的驱动输入、不注入系统安全界面；重启/关机需用显式且独立的授权。 |
| 平台与多会话 | 开源说明列 Windows、macOS、网页控制/观看、Android 被控与多会话；移动端作为主控仍列 TODO，平台勾选有不一致。**Pro 文档**列屏幕墙、单控和群控。 | 现有 Windows/Android 一对一。本轮画布能摆多台，方向取坐标差；不是多会话群控。后续先做并行只看，再按设备独立授权控制。 |
| 数据与运维 | 文件双向、组合键、设备分组。**Pro 文档**列剪贴板、文字互动、远程唤醒、托盘、自启/无人值守、保活、在线/远程更新及结束锁屏。 | Linkloom 已有双向文件、剪贴板、分组、WoL、托盘、自启、本机在线更新及限时无人值守。远程推送更新、录屏和运维后台是独立权限，不随跨屏默认开放。 |
| 额外设备与隐私 | **Pro 文档**列隐私屏（图/文）、虚拟/扩展屏、虚拟声卡、远程录制。开源表的归属互有冲突。 | 不直接安装第三方驱动。音频、录制和虚拟显示器分别设计和验收；本地共享状态和紧急停止保持可见、可用。 |

[Deskflow 的屏幕配置](https://github.com/deskflow/deskflow/blob/master/docs/Configuration.md) 已有成熟的相对布局做法：不仅声明哪个方向有邻居，还能给共享边缘指定区间。当前无限画布只落地设备坐标与方向选择；下一版可进一步把边缘重叠区间和不同屏幕尺寸下的切入高度做成可测试的映射。不是让画布坐标直接驱动系统指针。

公网可达性按 [WebRTC 的 ICE/STUN/TURN 架构](https://web.dev/articles/webrtc-infrastructure)设计；不能靠增加广播或仅填 STUN 保证跨网成功。要验证，需要两台分别接在不同网络的设备和获准使用的 TURN/信令环境。

## 开源能力清单与完成度

上游 README 的对比表和勾选清单有冲突。安卓作为被控端、无人值守/自启、隐私屏、虚拟屏、屏幕墙、批量群控和管理后台均有这种情况；Linux 也在两个列表里有不同状态。下表区分**有源码佐证、仅有文档记录、上游 TODO**，不是对其发布包的实测。参考 [上游对比表](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/README_OpenSource.md#对比todesk) 与 [功能清单](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/README_OpenSource.md#功能)。

| 能力 | BilldDesk 开源参考 | Linkloom 状态 |
| --- | --- | --- |
| WebRTC、流媒体和控制通道 | [WebRTC 实现](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/utils/network/webRTC.ts#L232-L321) 处理媒体轨道；[建链](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/utils/network/webRTC.ts#L507-L555) 使用 DataChannel 和可配置 ICE。 | WebRTC 数据通道、音视频轨道和连接服务器是分别验收的能力，见下节。现有 TCP / QUIC、中继、鉴权不等于 WebRTC。 |
| 码率、帧率、分辨率和媒体内容偏好 | [开源远控页面](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/views/remote/index.vue#L107-L179) 有各自的连接设置。 | 已有独立帧率上限和 JPEG 三档画质，预览 16 增加 Windows 发送分辨率上限，未提供独立码率上限及音视频内容偏好。接收端的缩放不改变发送分辨率。 |
| 原生客户端远控、多屏、键鼠仿真 | 开源表列出电脑和安卓被控、快捷键和多屏；安卓作为主控的三个方向仍列 TODO。 | 已有 Windows 控制 Windows/Android 和 Android 控制 Windows，可选择共享显示器，切屏需重授权；安卓支持授权触控和触控板。暂无 Android↔Android，暂无 macOS/Linux/iOS 客户端。 |
| 独立网页观看、控制和共享 | 开源清单列出浏览器发起远控及浏览器作为只看画面的被控端；[路由与远控页面](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/router/index.ts) 有独立前端。 | 不支持独立浏览器控制或观看。嵌入式 WebView 不是浏览器客户端。 |
| 文件、连接鉴权、端点和设备分组 | 开源清单列出文件传输、鉴权、设备码/连接密码、自定义 API/信令/中继、设备分组。 | 已有双向文件、加密共享清单、配对校验码、设备 ID 与临时口令、配置自建账号/中继及本机标签分组。不兼容 BilldDesk 现有端点和凭据；没有任意自定义永久连接密码。 |
| 多对端、多控制者、屏幕墙和群控 | [开源远控页面](https://github.com/galaxy-s10/billd-desk/blob/ad7c2f98609ed36718029a734872a0ce91265907/src/views/remote/index.vue#L181-L199) 展示多个会话；屏幕墙、群控的开源归属有冲突。 | 当前是一对设备、一个远控授权；没有多方观看、并发控制、屏幕墙或批量控制。需要各设备独立、可撤销的授权及输入冲突策略。 |
| 自启、锁屏保活、无人值守、隐私屏和虚拟/扩展屏 | 清单与对比表有冲突；未用开源发布包复核。 | 本机有可见状态和限时单次无人值守；没有自启、远程隐私屏或虚拟/扩展屏。正常锁屏立即撤销远控，不访问登录桌面或 UAC。 |
| 私有部署、后台设备/会话管理 | 有独立 [开源服务端](https://github.com/galaxy-s10/billd-desk-server) 和 [后台](https://github.com/galaxy-s10/billd-desk-admin)；Docker 一键部署在开源清单未勾选。 | 可自建中继及账号服务；没有后台在线设备/会话目录、管理员分组/黑名单或历史审计。 |

## WebRTC 的验收边界

试用需把两端接入同一可信 IPv4 局域网，并在**断开连接时**配置：

1. **Windows**：直连文件加密已默认开启，到「设置 → 网络与诊断 → WebRTC 局域网直连 · 实验性」点击「尝试 WebRTC」。
2. **Android**：直连文件加密已默认开启，在「设备 → 手动连接」点击「尝试 WebRTC 局域网直连」。Windows↔Windows 则两台电脑都按第 1 步配置。
3. 从附近设备或者手输内网 IPv4 发起普通连接，以当前一次授权规则为准。只有连接路径实际显示「WebRTC 直连」，才已切到 WebRTC；开启开关只是允许尝试。开关默认关闭，仅在本次应用运行期间生效。不改变屏幕、触控、文件及剪贴板的既有权限，远控/投屏仍单独授权。

- 首阶段验证同一 IPv4 局域网内 Windows 和安卓的对等数据通道：普通加密配对路径负责信令，再通过标准 WebRTC DataChannel 传输连屿的数据。屏幕仍使用现有的 JPEG 格式，帧率上限和三档画质不变。
- 可用标准以实际 DataChannel 开通、双向数据传输及失败路径为准；交换到 SDP、开始 ICE 或显示开关都不能算连接成功。新路径在标记连接就绪前失败，则保留原来的 TCP 连接；不等于已就绪会话可无缝迁移。
- 这条路径和 WebRTC 原生音视频轨道、H.264 硬件编解码、独立网页端、跨公网 STUN/TURN 配置是不同的验收项。既不使用外部 ICE 服务，也不能拿这条路径代替上述功能。

### 实机验证记录（2026-12-29）

- **已验证环境**：Windows x64（`192.168.43.212`，WLAN 公用网络，未改防火墙）主动连接 vivo V2020CA（Android 10 / API 29，`arm64-v8a`，`192.168.43.42:47830`）真实 Wi-Fi 局域网。
- **通过项**：关闭直连文件加密时自动重置并禁用 WebRTC 开关；单端开启 WebRTC 时保持加密 TCP（`直连`）；双端开启加密与 WebRTC 时建立加密 `WebRTC 直连`（三组验证码一致）；经 WebRTC 传输 262,181 B 文件（应用私有目录与系统 `Download/Linkloom` 双处 SHA-256 一致）；会话聊天；Windows → 手机远控授权、接收统计（探针运行于 `#[cfg(test)]`，发送 `32×24` 合成测试帧）、1:1 原始像素模式、`10 fps` 限帧、停止与断线；手机 → Windows `仅投屏`（`MediaProjection` 授权后收到 50,561 B 真实手机 JPEG 帧并见「投屏中 · 立即停止」横幅）。运行全程 `logcat` 无崩溃或原生 panic。
- **同时修复的两个 Android 10 真机缺陷**：`MainActivity.java` 两处 `setImportantForContentCapture`（API 30 新增）误用 `SDK_INT >= 29` 导致 API 29 启动即崩，已改为 `>= 30`；`src/files.rs` 在 Android 10 `sdcardfs` 不支持 `link(2)` 导致 `persist_noclobber` 保存失败，已增加 Unix `O_CREAT | O_EXCL` 写入回退（`copy_noclobber`）并通过真机校验。
- **未验证项**：Windows↔Windows 实体多机局域网、真实 Windows 桌面（非合成测试帧）经 WebRTC 传输至真机的帧率/画质、Android 11+ 真机硬件，以及跨网 STUN/UDP/中继。

## 已替换的策略

| 差距 | 本轮落地 | 保留不变 |
| --- | --- | --- |
| 静止画面仍按采集节拍发送完整 JPEG | Windows 被控端和支持该能力的控制端（含预览版 Android）协商后，静止时只发光标变化或心跳，每约 2 秒刷新整帧。Windows 界面由最新帧唤醒，定时检查作为兜底。 | 原三档分辨率、JPEG 参数、配对和单屏授权。旧客户端未协商能力时仍接收原 JPEG 帧。 |
| 传文件时积压旧画面 | 两个方向均只保留最新待发帧，正在发送的帧不拼接；媒体与文件轮流写，键鼠与停止在片段边界优先。组帧缓冲不翻倍超过 400 KiB。 | 不改画质、接收格式和文件顺序。TCP 底层已排队的数据不能撤回。 |
| 设备簿仅把标签当备注 | Windows 把已有标签用于分组、筛选和计数，搜索可与分组叠加；Android 可按标签筛选。无数据迁移。 | 设备簿局部生效，不保存密钥，不代表设备身份或团队权限。 |
| 没有唤醒入口 | Windows 在断开连接时从 LAN 收藏发一次有界的 Wake-on-LAN 广播，仅支持可达的本机网段；手填网卡 MAC，不保存。 | 唤醒不等于连接、登录、解锁或远控；不安装驱动，不修改固件、防火墙、路由器。能否唤醒取决于硬件和电源状态。参见 [Microsoft 的 WoL 电源状态说明](https://learn.microsoft.com/en-us/troubleshoot/windows-client/setup-upgrade-and-drivers/wake-on-lan-feature)。 |

10 秒 720p 合成静止画面（固定 8 fps 采样基准）的应用层画面负载，按现行片段大小计算，从 **10,423,120 B → 651,535 B**；光标每次采集都移动时为 **652,120 B**。均从 80 帧完整 JPEG 减到 5 帧，其余按需传心跳。此处包含画面片段/心跳的应用层头，不含加密与网络开销；**不代表动态画面、实际带宽、显示延迟或总内存也减少同样比例**。未在真实局域网发包或唤醒设备。

## 已有能力，不为对齐而重写

双向文件传输、加密共享清单、剪贴板、会话聊天、选定多屏与切屏重授权、Android 投屏与授权触控、自建中继和可选 UDP 直连。保留局域网不用账号的方式，不兼容 BilldDesk 的客户端、账号或中继。

## 剩余能力及替换顺序

| 顺序 | 差距 | 验收后才切换的策略 |
| --- | --- | --- |
| 1 | WebRTC 数据通道的实机覆盖 | Windows↔Windows、Windows↔Android 分别验加密 LAN、旧版、单端关闭、建链失败回退、撤销与断线；不把早前 JPEG/QUIC 验收复用作 WebRTC 验收。 |
| 2 | 音视频轨道、独立码率/分辨率、高帧率、硬件编解码 | Windows 可评估 [DXGI 采集](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api) 和 [Media Foundation 硬件编码](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-encoder)。先验证编码、解码、延迟和带宽，保留已授权屏幕的 JPEG 路径。未经证据不宣称 2K/120、4:4:4、10 bit 或零拷贝。 |
| 3 | 远程音频、录制、隐私模式、虚拟显示器 | 音频和录制单独同意与停止；本机始终看得见共享状态。虚拟显示器作为可选组件单独验收，不把安装驱动并入普通更新。 |
| 4 | 浏览器控制端、macOS/iOS/Linux、多人/多设备、屏幕墙 | 先做控制端，再做独立、可撤销的查看权限；隔离每条流和窗口焦点。批量操作不能把某台设备的授权扩展到其他设备。 |
| 5 | 团队权限、设备目录、部署、受控端运维 | 本机标签不是账号权限。角色/目录/审计、容器部署、托盘、签名更新和启动选项分别验证；账号登录不替代配对，不自动放行无人值守或远程更新。 |

不引入驱动级输入规避、绕开锁屏/UAC，或隐藏共享/常驻。Windows 探针仅用 [MFTEnumEx](https://learn.microsoft.com/en-us/windows/win32/api/mfapi/nf-mfapi-mftenumex) 枚举系统注册项；本机返回 H264、HEVC 各 2 个硬件编码项，未匹配到硬件解码项。**注册不证明成功编码、解码或达到目标帧率**，也不说明系统没有其他解码路径。

```powershell
cargo test --locked video::tests::static_720p_payload_over_ten_seconds -- --exact --nocapture
rustc --edition 2021 -O -o .qa\WindowsVideoProbe.exe tools\perf\WindowsVideoProbe.rs
.\.qa\WindowsVideoProbe.exe
```

## 串流续办

[功能和实机验收清单](STREAM-ACCEPTANCE.md)单独记录音视频与游戏迁移证据；下面保留预览 16 当时的状态。

## 预览 16 对齐验收

另下载了[移动端仓库档案](https://github.com/galaxy-s10/billd-desk-flutter/tree/3e026b4841e9a44453cc4e56bd581352c6da63a0)，含 23 个文件，没有 Dart `lib/` 或 `pubspec.yaml`；无法从该版本构建上游移动客户端。官方素材和下载页作界面参考，未运行上游安装包。

- 对照官方 Windows/网页远控和设备首屏资料。首屏保留本机设备 ID、密码状态、IP 直连和附近设备；授权提示仍保留。Windows 远控页保留传输、帧率、发送分辨率和统计，另有本地仅观看、隐藏光标、1:1、画质和屏幕选择。安卓查看端亦可读取并修改 Windows 发送端的分辨率上限。
- 兼容测试：旧对端未声明新能力时，不发送分辨率控制消息；该动作不能在开始共享前改变设置。画面保持宽高比，不放大；单帧仍受 400 KiB 上限，必要时缩小。仅观看只暂停本机输入，不会把原授权转换成可转发的只读凭证。
- 尚未对齐：WebRTC 音视频轨与原生码率调节、硬件编码、多会话与屏幕墙、独立浏览器与更多平台、团队后台、音频、录屏、虚拟屏及隐私屏。不能把厂商闭源 Pro 宣传条目当作已验证功能。未使用第三方商业安装包测试 Pro 特性。
