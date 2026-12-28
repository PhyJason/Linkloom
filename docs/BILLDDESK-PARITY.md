# BilldDesk 对照与 Linkloom 的远控预览

截图里是 **BilldDesk Pro**，不是同仓库的 MIT 开源版。以作者的 [Pro 功能与实测表](https://github.com/galaxy-s10/billd-desk#实测) 和 [开源版说明](https://github.com/galaxy-s10/billd-desk/blob/main/README_OpenSource.md) 区分两版能力。公开表中有特定硬件的 2K/60、1080p/120 样例；这不是 Linkloom 的指标，也不能推出所有硬件的帧率。本轮独立实现，没有引入对方代码、二进制、驱动或服务。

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

## 剩余差距及替换顺序

| 顺序 | 差距 | 验收后才切换的策略 |
| --- | --- | --- |
| 1 | 高帧率、高分辨率、硬件编码与解码、零拷贝、色彩模式 | Windows 使用 [DXGI 局部更新](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api) 与 [Media Foundation 硬件编码](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-encoder)，先验 1080p/60 再提高。双方验证格式、编码、解码及实机延迟，失败保留已授权屏幕的 JPEG 路径。未经证据不称支持 2K/120、4:4:4、10 bit 或零拷贝。 |
| 2 | 独立帧率/码率设置、低延迟网络模式 | 有实际丢包、排队及解码数据后再部署带宽适配；传文件不能饿死键鼠，画质不能静默降档。 |
| 3 | 远程音频、录制、本机隐私提示、虚拟显示器 | 音频和录制单独同意与停止；本机始终看得见共享状态。虚拟显示器作为可选组件单独验收，不把安装驱动并入普通更新。 |
| 4 | 浏览器控制端、macOS/iOS/Linux、多人/多设备、屏幕墙 | 先做控制端，再做独立、可撤销的查看权限；隔离每条流和窗口焦点。批量操作不能把某台设备的授权扩展到其他设备。 |
| 5 | 团队权限、设备目录、部署、受控端运维 | 本机标签不是账号权限。角色/目录/审计、容器部署、托盘、签名更新和启动选项分别验证；账号登录不替代配对，不自动放行无人值守或远程更新。 |

不引入驱动级输入规避、绕开锁屏/UAC，或隐藏共享/常驻。Windows 探针仅用 [MFTEnumEx](https://learn.microsoft.com/en-us/windows/win32/api/mfapi/nf-mfapi-mftenumex) 枚举系统注册项；本机返回 H264、HEVC 各 2 个硬件编码项，未匹配到硬件解码项。**注册不证明成功编码、解码或达到目标帧率**，也不说明系统没有其他解码路径。

```powershell
cargo test --locked video::tests::static_720p_payload_over_ten_seconds -- --exact --nocapture
rustc --edition 2021 -O -o .qa\WindowsVideoProbe.exe tools\perf\WindowsVideoProbe.rs
.\.qa\WindowsVideoProbe.exe
```
