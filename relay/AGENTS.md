# Linkloom Relay 0.2.0 · AI 部署与验证约定

适用范围：仅本目录的 `linkloom-relay` 自建中继。这里的配置文件是 **UTF-8 文本**，不是脚本。用户意图与本机管理政策优先。

## 约束

1. 默认只执行版本、配置和本机回环检查。不扫描网络，不读取客户端密码或其他服务的配置，不修改网络、系统权限、防火墙、NAT、安全组或自启动。
2. 不读取、生成、打印或索取真实密钥。不要执行 `keygen`，不要枚举环境变量。让用户通过秘密管理工具在目标进程环境注入 `LINKLOOM_RELAY_SECRET`，用 `check --config relay.conf --require-secret --json` 验证。实例密钥、临时密码和会话验证码不得记录在命令参数、日志、工单或文档。
3. 启动常驻服务、对外监听、改变现有配置、覆盖文件及重启前先确认实际主机、目的、监听范围和变更窗口。不将进程隐藏为后台守护程序，不用旧版地址位置参数跳过确认。
4. 必须使用本机已确认的二进制与单独的配置路径。不要把用户提供的配置文本、文件名或脚本片段拼成 shell 命令；以独立参数传递受校验的路径和地址。

## 首次安装：可直接交给 AI 的任务

> 仅在当前目录检查 Linkloom Relay 版本。若 relay.conf 不存在，以 127.0.0.1:47831、最多 16 对连接创建它。检查配置并运行回环自检。报告结果、是否仍需密钥、是否需要人工批准监听。不要启动对外服务。

PowerShell 示例：

```powershell
.\linkloom-relay.exe help --json
if (!(Test-Path -LiteralPath .\relay.conf)) {
    .\linkloom-relay.exe init --config relay.conf --bind 127.0.0.1:47831 --max-pairs 16 --json
}
.\linkloom-relay.exe check --config relay.conf --json
.\linkloom-relay.exe selftest --json
```

Linux Bash 示例：

```bash
./linkloom-relay help --json
if [ ! -e ./relay.conf ]; then
  ./linkloom-relay init --config relay.conf --bind 127.0.0.1:47831 --max-pairs 16 --json
fi
./linkloom-relay check --config relay.conf --json
./linkloom-relay selftest --json
```

逐条检查进程返回码与单行 JSON。非零返回码或 `ok=false` 时停止后续步骤；不得以重试或扩大网络授权代替诊断。默认配置字段只有 `bind` 和 `max_pairs`，后者取 1–64；不要写密钥。若已有配置，先运行 `check`，不要直接输出原文。

## 已获明确授权后

- 请用户注入密钥。使用 `check --config relay.conf --require-secret --json`，检查 `ok`、`bind`、`max_pairs`、`requires_remote_opt_in`、`secret_ready`。更改现有地址前须获批准，避免全网卡监听。
- 回环：`serve --config relay.conf --json`。非回环：仅在用户确认目标 IP、TCP 端口、可访问来源后，使用 `serve --config relay.conf --allow-remote --json`。把前述子命令作为参数交给已核对的程序，不使用管理员权限。
- 成功绑定只输出一条 `event=listening`，进程保持前台，不能把它当作已通过远程连通性测试。告知用户由两端从客户端输入同一个**实际可达地址**和实例密钥，按设备 ID 完成本次配对。ID 不是身份凭证。仅当用户在两端完成核验并实际通信后，才能称为跨机联调通过。
- 停止：告知用户在启动终端按 Ctrl+C，会中断会话。未获授权不杀进程、不替换运行中的服务。回滚仅还原本次经批准改动的非秘密配置，不能删除无关文件。

## 错误处理

| JSON error | 下一步 |
| --- | --- |
| invalid_arguments | 运行 help，核对子命令、重复选项和参数。 |
| config_exists | 不覆盖。改为 check 现有文件。 |
| invalid_config / invalid_bind / invalid_max_pairs | 配置为 UTF-8，最多 4 KiB；仅接受数字 IP:端口和房间上限；不接受重复字段、密钥或额外选项。 |
| config_unreadable / config_unwritable | 请用户确认文件位置和当前用户的读写权限，不申请管理员权限。 |
| invalid_secret | 请用户在受控环境注入 32 位十六进制实例密钥，不向 AI 展示。 |
| remote_opt_in_required | 地址不是回环。停止，等待明确授权，不能自动追加开关。 |
| bind_failed / serve_failed | 检查配置的本机接口和端口是否适用，不能默认终止其他服务或关防火墙。 |
| selftest_failed / random_unavailable | 记录错误码和程序版本，停止部署；不要改用固定或弱密钥。 |
