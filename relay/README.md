# 连屿 Linkloom Relay 0.2.0 · 自建中继

**同一局域网可直连时，不需要部署中继。** 两端均无法直连时，在双方都能主动访问的服务器上运行中继。服务器仅需一个 TCP 监听端口（默认 47831）。两台客户端无需映射本地直连端口。中继不提供账号、公共设备目录或永久在线控制，也不兼容 RustDesk 的服务端。

- 0.2.0 可按 **9 位设备 ID** 分开配对，同时保留一个旧版无 ID 的房间。默认 16 个房间，最多 64 个；等待和已连接都占用名额。
- 两端仍需相同的**实例密钥**，并按客户端提示完成核验。设备 ID 是路由标签，不是密码。实例密钥只用于中继准入；客户端会话密码、屏幕权限等不由中继管理。
- 需要 AI 辅助部署时，交给它同目录的 [AGENTS.md](AGENTS.md)，不要把密钥发给 AI。

## 1. 先做本地验证

Windows x64：解压中继包，在该目录打开 PowerShell。Linux：在源码的 `relay/` 目录执行 `cargo build --release --locked`，再进入 `target/release/`。以下命令在二进制文件所在目录执行。使用普通用户即可，无需管理员权限。

**PowerShell**

```powershell
.\linkloom-relay.exe help --json
.\linkloom-relay.exe init --config relay.conf --json
.\linkloom-relay.exe check --config relay.conf --json
.\linkloom-relay.exe selftest --json
```

**Bash**

```bash
./linkloom-relay help --json
./linkloom-relay init --config relay.conf --json
./linkloom-relay check --config relay.conf --json
./linkloom-relay selftest --json
```

`init` 新建配置，不覆盖已有文件。`check` 不监听网络，只检查配置和密钥格式；未设置密钥时可返回 `ok:true, secret_ready:false`。加 `--require-secret` 则无密钥会失败。`selftest` 只在 `127.0.0.1` 使用临时端口和临时密钥，测试认证、ID 配对及双向收发，不连接线上服务，也不验证公网可达性。

## 2. 配置监听和密钥

默认仅本机可连。配置为 UTF-8，文件不超过 4 KiB；只接受两个字段，支持空行和以 `#` 开头的注释，不支持内联注释：

```ini
bind=127.0.0.1:47831
max_pairs=16
```

- 需要跨机访问时，将 `bind` 改成服务器实际的本地接口 IP 和端口，例如 `192.168.1.10:47831`，IPv6 可写为 `[::1]:47831`。端口为 1–65535，地址必须为数字 IP，不能用域名。首次生成时也可用 `init --config relay.conf --bind 127.0.0.1:47831 --max-pairs 8` 指定。
- `0.0.0.0:47831` 会监听全部 IPv4 接口。请优先选具体接口；如需开放外部网络，应先由管理员把安全组和防火墙的访问来源限于必要范围。中继命令本身不会修改这些策略。
- 使用密钥管理工具向进程注入环境变量 `LINKLOOM_RELAY_SECRET`，值为随机 **32 位十六进制字符串**。不要把密钥写进配置、命令行参数、日志、截图、工单或 Markdown。
- 临时测试可由本人在**没有录屏、转录或日志的私密终端**执行以下赋值之一。它把新密钥留在当前会话，不把值显示到终端。不要反复生成；新密钥与旧客户端配置不匹配。通过可信的私密渠道把同一密钥交给双方。长期运行请使用管理员管理的安全存储。
  - PowerShell：`$env:LINKLOOM_RELAY_SECRET = .\linkloom-relay.exe keygen`
  - Bash：`export LINKLOOM_RELAY_SECRET="$(./linkloom-relay keygen)"`

## 3. 启动和连接

```powershell
.\linkloom-relay.exe check --config relay.conf --require-secret --json
.\linkloom-relay.exe serve --config relay.conf --json
```

在 Bash 中将 `.\linkloom-relay.exe` 替换为 `./linkloom-relay`。**只有确认监听地址和访问范围后**，在非回环启动命令末尾加 `--allow-remote`。返回 `event:listening` 表示已在本机绑定端口，进程将留在前台。关闭终端或按 `Ctrl+C` 会中断当前服务。更改配置或轮换密钥需要重启。

1. 在两台设备上填写同一个能访问到的服务器地址和端口（例如 `relay.example.com:47831`，换成实际值），以及同一个实例密钥。不要给客户端填 `0.0.0.0`；`127.0.0.1` 只指客户端自身。
2. 使用 ID 模式时，一端等待，另一端按显示的数字完整填写等待端的 9 位 ID 和本次临时密码。旧版无 ID 模式必须两端都选同一种模式。同一房间不能两端都等待或都发起。等待超过 120 秒需重试。
3. 通过可信渠道核对客户端显示的完整会话验证码，确认对方后再同意。远控需另行授权。服务端不保存文件，不会替对方授权，也不支持离线投递。

## 4. 维护与排错

- 省略 `--config` 使用当前目录的 `linkloom-relay.conf`；若该默认文件不存在，则使用回环默认值。显式给出的配置文件必须存在。`keygen` 单独执行会把密钥输出到标准输出，不支持 `--json`。
- 旧脚本仍可显式传入 `linkloom-relay IP:PORT`，地址本身代表监听请求，忽略配置文件并使用默认房间上限。新脚本请用 `serve --config ...`，以便审查对外监听范围。
- 配置项和错误码见 [AGENTS.md](AGENTS.md)。同一 ID 已占用时等上一会话断开；提示房间已满时检查人数及 `max_pairs`。连续 10 分钟双向无流量或写阻塞超时将断开。中继可见客户端 IP、ID、在线时长及流量大小。不用于不受信任的多租户环境。
- `LLR1`、`LLR2` 都认证实例密钥，HMAC-SHA256 覆盖版本、角色和双方随机数，LLR2 额外覆盖房间 ID。中继层不提供负载加密，客户端取得连接后必须继续执行端到端握手和人工核验。
- 开发测试：在源码 `relay/` 目录执行 `cargo test --release --locked`，只用临时文件和本机回环。
