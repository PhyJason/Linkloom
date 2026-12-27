# Linkloom IPv4 UDP 直连模块

用于在已核验、已有可靠控制连接的双方之间尝试 UDP 直连。它不代替中继、设备验证或远控许可，不修改防火墙、系统代理、NAT 配置或系统权限。

## 接入

1. 只有双方都在本机明确同意本次尝试、了解候选 IPv4 会交换给对方，并填入获准使用的 STUN 地址后，才调用 `Prepared::bind(Scope::PublicV4)` 和 `public_offer(stun, cancel)`。不内置任何 STUN 地址；不要采用对方指定的 STUN。STUN 服务器会看到发包端的公网 IPv4 与端口。
2. 通过已核对的端到端加密控制信道交换 `Offer` 和本次独立的随机 32 字节探测密钥。不要记录地址、密钥、邀请口令或完整 Offer。重试时重新生成密钥和 Offer；双方分别使用 `Role::Initiator` 和 `Role::Responder`。
3. 双方调用 `open`，只向对方绑定的公开 IPv4 候选发送小型限量 HMAC 探测。在同一 UDP 套接字上建立双向认证的 QUIC/TLS 1.3 流后，校验固定握手消息。只信任从既有控制信道收到的对端证书，不使用系统根证书，不启用 0-RTT。每端证书在本机内存临时生成，每次试探独立使用；不从证书继承远控权限。
4. **保留原路径，直到确认双方都成功并准备好切换。** 用应用层控制消息协商提交；失败、超时或者任一端不同意，维持现有中继。应用持有 `Close`，在断开或撤销授权时显式关闭 UDP 流。不要在新路径后台延续旧会话的录屏/键鼠许可。

探测最多约 2.6 秒，UDP 候选发现约 1 秒，QUIC 协商至多 5 秒。测试只运行在回环 (`Scope::LoopbackV4` / `loopback_offer`)。仅支持可获知双方公开 IPv4/端口的 NAT；对称 NAT、CGNAT、没有 NAT 回流的同一出口、企业网络拦截、IPv6-only 及 STUN 不可达时应继续使用中继或本地直连。回环成功不证明任何用户网络支持 UDP 穿越。

```powershell
cargo test --release --locked --manifest-path nat/Cargo.toml
```
