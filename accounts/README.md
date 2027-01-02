# Linkloom Accounts · 自建账号服务

账号系统独立于文件传输和中继。不登录也能使用局域网功能。登录只用于管理当前账号会话，**不授予设备访问、远控、文件或剪贴板权限**。它不是 RustDesk 或 Orca 的账号服务器，也没有内置公共账号服务。

## 初始化

1. 执行 `cargo build --manifest-path accounts/Cargo.toml --locked --release`，二进制位于 `accounts/target/release/`。Windows 文件扩展名为 `.exe`。
2. 把程序放到本机管理员认可的位置。在**只有账号服务和管理员可访问**的目录保存数据库及备份。不要给其他用户开放数据库文件，也不要把数据库放在网站根目录。
3. 接受管理员创建账号，无公开注册。用户名使用 3–32 位小写字母、数字、点、连字符或下划线，首位须为字母或数字。在服务器本机的交互终端运行：

```powershell
.\linkloom-accounts.exe --db .\accounts.sqlite3 init
.\linkloom-accounts.exe --db .\accounts.sqlite3 add-user demo-user
.\linkloom-accounts.exe --db .\accounts.sqlite3 serve 47832
```

`add-user` 会要求在终端私下输入两次密码（不显示输入）。使用密码管理器生成长且唯一的密码，至少 12 字符、至多 256 字节（UTF-8）。不要把密码写入命令、文件或日志，也不要交给 AI 代填。

## HTTPS 发布（由管理员配置）

账号程序**只绑定本机 `127.0.0.1`**。客户端只接受 `https://主机[:端口]`；证书的名称、有效期及证书链必须通过 WebPKI 验证。客户端当前使用内置公共信任根，不读取系统额外安装的私有 CA，不提供忽略证书或 HTTP 回退。保持 47832 不对外暴露，不要做 TCP 转发或隧道直接暴露此端口。请在受控网络和管理员认可的服务范围内部署使用受信证书的 HTTPS 反向代理，覆盖代理标记，不记录请求头、请求体或密码。建议为账号服务使用单独的域名，仅向需要的来源开放代理入口。

例如，对一个已正确配置 HTTPS 的 Caddy 站点，可让账号 API 转发到本机（将示例域名替换成实际受信域名）：

```caddyfile
account.example.com {
    reverse_proxy /linkloom-account/v1/* 127.0.0.1:47832 {
        header_up X-Linkloom-Scheme https
    }
}
```

客户端填写 `https://account.example.com`，不填写 `/linkloom-account/v1/`。代理标记不是密码，只说明字节来自本地反向代理链路；代理需覆盖客户端同名标头，不能用于证明身份。内网 HTTP 也不会发送密码。建议代理按来源限速，控制请求和空闲连接数。生产发布前需自行验证证书续期、数据权限、日志脱敏、备份恢复、实际跨机登录和撤销。

## 停用、重置、会话

```powershell
.\linkloom-accounts.exe --db .\accounts.sqlite3 disable-user demo-user
.\linkloom-accounts.exe --db .\accounts.sqlite3 reset-password demo-user
.\linkloom-accounts.exe --db .\accounts.sqlite3 enable-user demo-user
```

停用或重置密码使旧会话立即失效；重新启用无法恢复原会话。注销只撤销当前令牌，同一个账号可以登录多个设备，最多 8 个活动会话。客户端不记住密码或持久会话；服务器仅在进程内保存令牌校验值，重启撤销全部令牌。最长会话为 8 小时。离线退出时，客户端丢弃令牌，服务器可能未收到注销，旧令牌会自动过期，也可在服务端停用用户或重置密码。

密码只保存为带独立随机盐的 Argon2id 验证值（19 MiB、2 次迭代、单通道；参见 [OWASP 密码存储建议](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html)）。登录有全局及每账号限流，超限请等待至少 1 分钟。服务不提供密码找回、短信、MFA、SSO、设备目录、组织权限、跨服务器账号或公网开放注册。

## 测试与 API

```powershell
cargo test --manifest-path accounts/Cargo.toml --locked --all-features
```

测试使用临时 SQLite 和随机回环端口，不启动外部服务、不输入真实密码。测试模拟本机 HTTPS 代理标记，未部署实际 TLS 证书。四个 API 位于 `/linkloom-account/v1` 下：`POST /login`、`GET /me`、`POST /logout`、`POST /pair`；除登录外均使用 `Authorization: Bearer ...`。同局域网免确认时，两个独立的有效登录会话向同一服务提交本次设备连接的绑定值；只有同一账号的两个相反角色匹配才授权。仅供本应用原生客户端使用，不开放 CORS。
