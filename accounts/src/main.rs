use anyhow::{bail, ensure, Result};
use linkloom_accounts::server::{serve_loopback, Database};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

fn new_password() -> Result<Zeroizing<String>> {
    let password = Zeroizing::new(rpassword::prompt_password("新密码（输入不回显）：")?);
    let again = Zeroizing::new(rpassword::prompt_password("请重新输入密码：")?);
    ensure!(*password == *again, "两次输入不同");
    Ok(password)
}

fn run() -> Result<()> {
    // Passwords are intentionally not command-line arguments, environment
    // variables, configuration values, or accepted over a remote API.
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    let db = if args.first().is_some_and(|arg| arg == "--db") {
        ensure!(args.len() >= 3, "--db 需要数据库文件路径");
        let path = PathBuf::from(&args[1]);
        args.drain(..2);
        path
    } else {
        Path::new("accounts.sqlite3").to_owned()
    };
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    match args.as_slice() {
        [] | ["help"] | ["--help"] => println!(
            "linkloom-accounts [--db path] <init|add-user 用户名|reset-password 用户名|disable-user 用户名|enable-user 用户名|serve 端口|version>"
        ),
        ["version"] | ["--version"] => println!("linkloom-accounts {}", env!("CARGO_PKG_VERSION")),
        ["init"] => {
            Database::init(&db)?;
            println!("账号数据库已初始化");
        }
        ["add-user", user] | ["reset-password", user] => {
            let db = Database::open(&db)?;
            let password = new_password()?;
            if args[0] == "add-user" {
                db.add_user(user, &password)?;
            } else {
                db.reset_password(user, &password)?;
            }
            println!("账号已更新");
        }
        ["disable-user", user] | ["enable-user", user] => {
            Database::open(&db)?.set_active(user, args[0] == "enable-user")?;
            println!("账号状态已更新");
        }
        ["serve", port] => tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?
            .block_on(serve_loopback(port.parse()?, Database::open(&db)?))?,
        _ => bail!("参数不受支持；请运行 linkloom-accounts help"),
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("操作失败：{e}");
        std::process::exit(1);
    }
}
