//! The text configuration is intentionally non-secret. Never echo argument
//! values, environment variables, file contents or paths into diagnostics.
use linkloom_relay::{generate_secret, rendezvous_id, serve_with_limit, DEFAULT_ROOMS, MAX_ROOMS};
use std::{
    env,
    fs::{File, OpenOptions},
    io::{Read, Write},
    net::{SocketAddr, TcpListener},
    path::Path,
    process::ExitCode,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_CONFIG: &str = "linkloom-relay.conf";
const HELP: &str = r#"Linkloom Relay
  init [--config FILE] [--bind IP:PORT] [--max-pairs 1..64] [--json]
  check [--config FILE] [--require-secret] [--json]
  selftest [--json]               仅检查本机回环
  serve [--config FILE] [--allow-remote] [--json]
  help | version [--json]
  keygen                          私密终端专用：输出新密钥，禁用 JSON
  [IP:PORT]                       兼容旧版显式地址

默认配置文件：linkloom-relay.conf。未指定文件且默认文件不存在时，check 和 serve
使用 127.0.0.1:47831、16 个房间。serve 非回环地址须 --allow-remote。
密钥仅从环境变量 LINKLOOM_RELAY_SECRET 读取，不能写入配置文件或参数。"#;

type Cli<T> = Result<T, &'static str>;
const USAGE: &str = "invalid_arguments";
const INVALID: &str = "invalid_config";
const KEY: &str = "invalid_secret";

#[derive(Copy, Clone)]
struct Config {
    bind: SocketAddr,
    limit: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 47831)),
            limit: DEFAULT_ROOMS,
        }
    }
}

fn bind_addr(s: &str) -> Cli<SocketAddr> {
    let addr: SocketAddr = s.parse().map_err(|_| "invalid_bind")?;
    if addr.port() == 0 || addr.ip().is_multicast() {
        return Err("invalid_bind");
    }
    Ok(addr)
}

fn pairs(s: &str) -> Cli<usize> {
    s.parse()
        .ok()
        .filter(|n| (1..=MAX_ROOMS).contains(n))
        .ok_or("invalid_max_pairs")
}

impl Config {
    fn read(path: Option<&str>) -> Cli<Self> {
        let source = match File::open(path.unwrap_or(DEFAULT_CONFIG)) {
            Err(e) if path.is_none() && e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            open => open.map_err(|_| "config_unreadable")?,
        };
        if !source.metadata().is_ok_and(|m| m.is_file()) {
            return Err(INVALID);
        }
        let mut contents = String::new();
        source
            .take(4097)
            .read_to_string(&mut contents)
            .map_err(|_| INVALID)?;
        if contents.len() > 4096 {
            return Err(INVALID);
        }
        let (mut bind, mut limit) = (None, None);
        for line in contents
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
        {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (field, value) = line.split_once('=').ok_or(INVALID)?;
            match field.trim() {
                "bind" if bind.is_none() => bind = Some(bind_addr(value.trim())?),
                "max_pairs" if limit.is_none() => limit = Some(pairs(value.trim())?),
                _ => return Err(INVALID),
            }
        }
        Ok(Self {
            bind: bind.ok_or(INVALID)?,
            limit: limit.ok_or(INVALID)?,
        })
    }

    fn create(self, path: &Path) -> Cli<()> {
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    "config_exists"
                } else {
                    "config_unwritable"
                }
            })?;
        writeln!(
            f,
            "# Linkloom Relay - do not put secrets here.\nbind={}\nmax_pairs={}",
            self.bind, self.limit
        )
        .and_then(|_| f.sync_all())
        .map_err(|_| "config_unwritable")
    }

    fn report(self, json: bool, event: &str, key_ready: bool) {
        let remote = !self.bind.ip().is_loopback();
        if json {
            println!(
                r#"{{"ok":true,"version":"{VERSION}","event":"{event}","bind":"{}","max_pairs":{},"requires_remote_opt_in":{remote},"secret_ready":{key_ready}}}"#,
                self.bind, self.limit
            );
        } else {
            println!(
                "Linkloom Relay {VERSION} · {event} · {} · 最多 {} 对 · 密钥：{}",
                self.bind,
                self.limit,
                if key_ready {
                    "已设置"
                } else {
                    "未检查或未设置"
                }
            );
            if event == "checked" && remote {
                println!("非回环监听，启动前确认网络范围并显式传入 --allow-remote。")
            }
        }
    }
}

fn secret(required: bool) -> Cli<Option<String>> {
    match env::var("LINKLOOM_RELAY_SECRET") {
        Ok(s) if s.trim().len() == 32 && s.trim().bytes().all(|b| b.is_ascii_hexdigit()) => {
            Ok(Some(s))
        }
        Err(env::VarError::NotPresent) if !required => Ok(None),
        _ => Err(KEY),
    }
}

// A bounded, ephemeral loopback smoke test. Never use the configured address,
// production key or an existing server, and never send test traffic off-host.
fn smoke() -> Cli<()> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| "bind_failed")?;
    let addr = listener
        .local_addr()
        .map_err(|_| "bind_failed")?
        .to_string();
    let key = generate_secret().map_err(|_| "random_unavailable")?;
    let stop = Arc::new(AtomicBool::new(false));
    let abort = stop.clone();
    let server_key = key.clone();
    let server = thread::spawn(move || serve_with_limit(listener, &server_key, &abort, 1));
    let (tx, rx) = mpsc::channel();
    for dial in [false, true] {
        let (addr, key, cancel, tx) = (addr.clone(), key.clone(), stop.clone(), tx.clone());
        thread::spawn(move || {
            let probe = || -> anyhow::Result<bool> {
                let mut s = rendezvous_id(&addr, &key, dial, &cancel, "000000001")?;
                s.set_write_timeout(Some(Duration::from_secs(2)))?;
                s.set_read_timeout(Some(Duration::from_secs(2)))?;
                s.write_all(&[u8::from(dial)])?;
                let mut data = [0];
                s.read_exact(&mut data)?;
                Ok(data == [u8::from(!dial)])
            };
            let _ = tx.send(probe().unwrap_or(false));
        });
    }
    drop(tx);
    let ok = (0..2).all(|_| rx.recv_timeout(Duration::from_secs(4)) == Ok(true));
    stop.store(true, Ordering::Release);
    if !matches!(server.join(), Ok(Ok(()))) || !ok {
        return Err("selftest_failed");
    }
    Ok(())
}

fn run(args: &[String], json: bool) -> Cli<()> {
    let command = args.first().map(String::as_str).unwrap_or("serve");
    let mut options = args.iter().skip(1);
    let mut path = None;
    let mut bind = None;
    let mut limit = None;
    let mut allow_remote = false;
    let mut require_secret = false;
    while let Some(opt) = options.next() {
        match opt.as_str() {
            "--config" if path.is_none() && matches!(command, "init" | "check" | "serve") => {
                path = Some(
                    options
                        .next()
                        .filter(|s| !s.is_empty() && !s.starts_with('-'))
                        .ok_or(USAGE)?
                        .as_str(),
                );
            }
            "--bind" if command == "init" && bind.is_none() => {
                bind = Some(bind_addr(options.next().ok_or(USAGE)?)?)
            }
            "--max-pairs" if command == "init" && limit.is_none() => {
                limit = Some(pairs(options.next().ok_or(USAGE)?)?)
            }
            "--allow-remote" if command == "serve" && !allow_remote => allow_remote = true,
            "--require-secret" if command == "check" && !require_secret => require_secret = true,
            _ => return Err(USAGE),
        }
    }
    match command {
        "keygen" if !json => println!("{}", generate_secret().map_err(|_| "random_unavailable")?),
        "help" | "-h" | "--help" => {
            if json {
                println!(
                    r#"{{"ok":true,"version":"{VERSION}","commands":["init","check","selftest","serve","version","help"],"default_bind":"127.0.0.1:47831","max_pairs":{MAX_ROOMS},"secret_env":"LINKLOOM_RELAY_SECRET","protocols":["LLR1","LLR2"]}}"#
                )
            } else {
                println!("{HELP}")
            }
        }
        "version" | "--version" | "-V" => {
            if json {
                println!(r#"{{"ok":true,"version":"{VERSION}"}}"#)
            } else {
                println!("{VERSION}")
            }
        }
        "selftest" => {
            smoke()?;
            if json {
                println!(r#"{{"ok":true,"event":"selftest","protocol":"LLR2","scope":"loopback"}}"#)
            } else {
                println!("本机回环认证、按 ID 配对和双向收发通过。未测试外部网络。")
            }
        }
        "init" => {
            let config = Config {
                bind: bind.unwrap_or_else(|| Config::default().bind),
                limit: limit.unwrap_or(DEFAULT_ROOMS),
            };
            config.create(Path::new(path.unwrap_or(DEFAULT_CONFIG)))?;
            config.report(json, "created", secret(false).ok().flatten().is_some());
        }
        "check" => {
            Config::read(path)?.report(json, "checked", secret(require_secret)?.is_some());
        }
        _ => {
            let config = if command == "serve" {
                let cfg = Config::read(path)?;
                if !cfg.bind.ip().is_loopback() && !allow_remote {
                    return Err("remote_opt_in_required");
                }
                cfg
            } else {
                // Keep the old, explicit address invocation for deployed scripts.
                Config {
                    bind: bind_addr(command).map_err(|_| USAGE)?,
                    ..Config::default()
                }
            };
            let key = secret(true)?.ok_or(KEY)?;
            let listener = TcpListener::bind(config.bind).map_err(|_| "bind_failed")?;
            config.report(json, "listening", true);
            serve_with_limit(listener, &key, &AtomicBool::new(false), config.limit)
                .map_err(|_| "serve_failed")?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = env::args_os()
        .skip(1)
        .map(|s| s.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let len = args.len();
    args.retain(|a| a != "--json");
    let json = len != args.len();
    let result = if len - args.len() > 1 {
        Err(USAGE)
    } else {
        run(&args, json)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => {
            if json {
                println!(r#"{{"ok":false,"error":"{code}"}}"#)
            } else {
                let detail = match code {
                    KEY => "请通过 LINKLOOM_RELAY_SECRET 环境变量设置 32 位十六进制实例密钥。",
                    "remote_opt_in_required" => "非回环监听需要明确传入 --allow-remote。",
                    "bind_failed" => "监听失败，请核对本机地址与端口占用。",
                    "config_exists" => "配置已存在，未覆盖。请检查现有文件。",
                    "invalid_bind" => "请使用数字 IP 地址和有效端口。",
                    "invalid_max_pairs" => "房间数量必须为 1–64。",
                    _ => "请检查配置并运行 help 查看说明。",
                };
                eprintln!("Linkloom Relay · {code} · {detail}");
            }
            ExitCode::FAILURE
        }
    }
}
