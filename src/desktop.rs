use crate::{
    folder, lan,
    model::*,
    session::{self, Target},
};
use anyhow::{bail, ensure, Context, Result};
use rfd::FileDialog;
use serde::Deserialize;
use std::{
    borrow::Cow,
    fs,
    path::PathBuf,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
    window::{Icon, UserAttentionType, Window, WindowBuilder},
};
use wry::http::{Method, Request, Response, StatusCode};
use wry::{DragDropEvent, WebContext, WebViewBuilder};

enum Ui {
    Action(String),
    Drop(Vec<PathBuf>, (i32, i32)),
    Dropped(Vec<PathBuf>, u32, bool),
    Drag(bool),
    Frame,
    Tray(crate::tray::Action),
    UpdateReady(PathBuf),
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Action {
    op: String,
    value: String,
    extra: String,
    room: String,
    pin: String,
    id: u32,
    ok: bool,
    sid: u32,
}
pub(crate) fn edit_queue(m: &mut Model, clear: bool, id: u32) -> Result<()> {
    ensure!(m.outgoing.is_none(), "发送中不能更改队列");
    ensure!(m.link.extra.published == 0, "请先撤回共享文件列表");
    if clear {
        m.clear();
    } else if (id as usize) < m.queue.len() {
        let path = m.paths.remove(id as usize);
        m.queue.remove(id as usize);
        m.packs.retain(|tmp| !path.starts_with(tmp.path()));
    }
    Ok(())
}
fn add(app: &Shared, paths: Vec<PathBuf>) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut m = app.lock().unwrap();
    ensure!(!m.packing && m.outgoing.is_none(), "请等待当前任务完成");
    if !paths.iter().any(|p| p.is_dir()) {
        return m.stage(paths);
    }
    ensure!(paths.len() == 1, "文件夹请逐个添加");
    let stop = Arc::new(AtomicBool::new(false));
    m.pack_stop = stop.clone();
    m.packing = true;
    let app = app.clone();
    thread::spawn(move || {
        let result = folder::pack(&paths[0], &stop);
        let mut m = app.lock().unwrap();
        m.packing = false;
        match result.and_then(|(temp, path)| {
            ensure!(!stop.load(Ordering::Relaxed), "已取消打包");
            m.stage(vec![path])?;
            m.packs.push(temp);
            Ok(())
        }) {
            Ok(()) => m.note("文件夹已打包成 ZIP，原目录保持不变"),
            Err(e) => m.note(e.to_string()),
        }
    });
    Ok(())
}
fn action(app: &Shared, a: Action, window: &Window) -> Result<()> {
    match a.op.as_str() {
        "usbPhone" => {
            {
                let m = app.lock().unwrap();
                ensure!(
                    !m.stopped && !m.mini && m.link.phase.is_empty() && m.sid == a.sid,
                    "请先断开连屿连接，再启动独立的 USB 调试窗口"
                );
            }
            if let Some(path) = FileDialog::new()
                .set_title("选择从 Genymobile 官方发布包解压的 scrcpy.exe")
                .add_filter("应用程序", &["exe"])
                .pick_file()
            {
                let path = path.canonicalize()?;
                let full = path.to_str().context("无法识别应用路径")?;
                let drive = full.strip_prefix(r"\\?\").unwrap_or(full).as_bytes();
                ensure!(
                    path.is_file()
                        && path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("scrcpy.exe"))
                        && drive.len() >= 3 && drive[0].is_ascii_alphabetic() && &drive[1..3] == b":\\",
                    "请选择本机磁盘上的官方 scrcpy.exe"
                );
                let folder = path.parent().context("应用目录不存在")?;
                let adb = folder.join("adb.exe");
                ensure!(
                    adb.is_file() && folder.join("scrcpy-server").is_file(),
                    "请完整解压 scrcpy 的官方 Windows 包，再选择其中的 scrcpy.exe"
                );
                Command::new(&path)
                    .current_dir(folder)
                    .env("ADB", adb)
                    .env_remove("ADB_SERVER_SOCKET")
                    .env_remove("ANDROID_ADB_SERVER_ADDRESS")
                    .env_remove("ANDROID_ADB_SERVER_PORT")
                    .env_remove("ANDROID_SERIAL")
                    .env_remove("SCRCPY_SERVER_PATH")
                    .args(["--select-usb", "--no-audio", "--no-clipboard-autosync",
                        "--video-codec=h264", "--max-fps=60", "--no-downsize-on-error"])
                    .spawn().context("无法启动 scrcpy，请完整解压官方 Windows 发布包")?;
                app.lock().unwrap().note("已启动独立 USB 控制窗口；请在手机上确认 USB 调试");
            }
        }
        "bookWake" => {
            let packet = lan::wake_packet(&a.value)?;
            let target = {
                let mut m = app.lock().unwrap();
                ensure!(
                    !m.stopped && !m.mini && m.sid == a.sid && m.link.phase.is_empty()
                        && m.sharing.is_none() && m.unattended_seconds == 0 && !m.book_busy,
                    "请先断开连接并展开主窗口，再唤醒设备"
                );
                let entry = m.book.get(a.id).context("设备已移除，请刷新设备簿")?;
                let crate::address_book::Target::Lan { ip } = entry.target else {
                    bail!("中继设备不支持局域网唤醒");
                };
                ensure!(
                    m.last_wake.is_none_or(|at| at.elapsed() >= Duration::from_secs(2)),
                    "唤醒操作过快，请稍后再试"
                );
                m.last_wake = Some(Instant::now());
                ip
            };
            lan::wake(target, &packet)?;
            app.lock().unwrap().note("已发送局域网唤醒包；设备是否上线需另行确认");
        }
        "bookSave" | "bookRemove" | "bookReload" => {
            let draft = if a.op == "bookSave" {
                Some(serde_json::from_str::<crate::address_book::Draft>(&a.value)
                    .context("设备地址或格式无效")?)
            } else {
                None
            };
            let mut m = app.lock().unwrap();
            ensure!(!m.stopped && !m.mini && m.sid == a.sid && m.sharing.is_none()
                    && m.unattended_seconds == 0,
                    "请先结束共享并关闭临时无人值守，再修改本机设备簿");
            ensure!(!m.book_busy, "设备簿正在处理，请稍后再试");
            let mut book = m.book.clone();
            let app = app.clone();
            m.book_busy = true;
            thread::Builder::new().name("address-book".into()).spawn(move || {
                let result = if let Some(draft) = draft {
                    book.save(a.id, draft).map(|_| "已保存到本机设备簿")
                } else if a.op == "bookRemove" {
                    book.remove(a.id).map(|_| "已移除本机收藏")
                } else {
                    book.reload().map(|_| "已重新读取本机设备簿")
                };
                let mut m = app.lock().unwrap();
                m.book_busy = false;
                m.book = book;
                m.note(result.map(str::to_owned).unwrap_or_else(|reason| reason.to_string()));
            }).inspect_err(|_| m.book_busy = false)?;
        }
        "accountLogin" | "accountRefresh" | "accountLogout" => {
            crate::account::action(app, &a.op, a.sid, a.value, a.extra, a.pin)?;
        }
        "udpStun" => {
            crate::udp_session::configure(&mut app.lock().unwrap(), a.sid, &a.value)?;
        }
        "rtcToggle" => {
            crate::rtc_session::configure(&mut app.lock().unwrap(), a.sid, a.ok)?;
        }
        "setPassword" => {
            let pw = a.value.trim();
            ensure!(pw.is_empty() || usable_password(pw), "请设置非默认密码，或留空使用手动授权");
            let mut m = app.lock().unwrap();
            ensure!(m.link.phase.is_empty(), "请先断开连接");
            m.config.password = pw.into();
            m.config.save()?;
            m.note(if pw.is_empty() {
                "已关闭密码直连"
            } else {
                "连接密码已更新"
            });
        }
        "screenSelect" => {
            let mut m = app.lock().unwrap();
            ensure!(!m.stopped && !m.mini && m.sid == a.sid && m.sharing.is_none() &&
                    m.unattended_seconds == 0, "请先停止共享并撤销临时无人值守");
            ensure!(a.value.is_empty() || m.screens.iter().any(|s| s.id == a.value),
                    "显示器已断开，请重新选择");
            m.screen_selection = a.value;
            m.note("已更新本次运行的共享屏幕；尚未开始共享");
        }
        "diagnose" | "firewall" | "trustNetwork" | "repairConnect" => {
            {
                let m = app.lock().unwrap();
                ensure!(
                    !m.mini && m.link.phase.is_empty() && m.sid == a.sid && m.sharing.is_none(),
                    "请先断开连接再修改本机规则"
                );
            }
            if a.op == "diagnose" {
                crate::firewall::diagnose(app)?;
            } else if a.op == "repairConnect" {
                let target = if a.value.trim().is_empty() { None } else {
                    Some(Target::Direct { ip: lan::parse_direct_ip(&a.value)?,
                        password: (!a.pin.is_empty()).then_some(a.pin) })
                };
                crate::firewall::one_click(app,target)?;
            } else if a.op == "trustNetwork" {
                crate::firewall::trust_and_repair(app, a.id, a.value)?;
            } else {
                crate::firewall::change(app, a.ok)?;
            }
        }
        "clearError" => app.lock().unwrap().last_error.clear(),
        "side" => {
            ensure!(valid_side(&a.value), "无效屏幕位置");
            let mut m = app.lock().unwrap();
            ensure!(m.sharing.is_none(), "请先停止共享再改变屏幕位置");
            m.config.side = a.value;
            m.config.save()?;
        }
        "copyLast" => {
            let mut m = app.lock().unwrap();
            let paths = m.last_files.clone();
            crate::clip_sync::place(&mut m, paths)?;
        }
        "pick" => {
            if let Some(p) = FileDialog::new()
                .set_parent(window)
                .set_title("选择要发送的文件")
                .pick_files()
            {
                add(app, p)?
            }
        }
        "folder" => {
            if let Some(p) = FileDialog::new()
                .set_parent(window)
                .set_title("选择文件夹并暂存为 ZIP")
                .pick_folder()
            {
                add(app, vec![p])?
            }
        }
        "unpack" => app.lock().unwrap().pack_stop.store(true, Ordering::Relaxed),
        "remove" | "clear" => {
            edit_queue(&mut app.lock().unwrap(), a.op == "clear", a.id)?;
        }
        "manualMd" => {
            let exe = std::env::current_exe()?;
            let path = exe.with_file_name("README.md");
            if path.is_file() {
                Command::new("notepad.exe").arg(path).spawn()?;
            } else {
                Command::new("explorer.exe")
                    .arg("https://github.com/PhyJason/Linkloom/blob/feature/device-book-0.7/README.md")
                    .spawn()?;
            }
        }
        "open" => {
            let dir = app.lock().unwrap().config.dir.clone();
            fs::create_dir_all(&dir).context("接收文件夹不可用")?;
            Command::new("explorer.exe").arg(dir).spawn()?;
        }
        "dir" => {
            if let Some(dir) = FileDialog::new()
                .set_parent(window)
                .set_title("选择接收目录")
                .pick_folder()
            {
                let mut m = app.lock().unwrap();
                ensure!(m.incoming.is_none(), "请先处理接收任务");
                m.config.dir = dir;
                m.config.save()?;
                m.note("接收目录已更新");
            }
        }
        "rename" => {
            let name = a.value.trim();
            ensure!(
                valid_name(name),
                "名称限 1–24 个字，支持中英文、数字、空格和 . _ - ·"
            );
            let mut m = app.lock().unwrap();
            ensure!(m.link.phase.is_empty(), "断开连接后才能改名");
            m.config.name = name.into();
            m.config.save()?;
            m.note("名称已更新");
        }
        "visible" => {
            let mut m = app.lock().unwrap();
            m.config.visible = a.ok;
            m.config.save()?;
        }
        "erase" => {
            let mut m = app.lock().unwrap();
            m.history.clear();
            m.last_files.clear();
        }
        "dial" => session::connect(
            app,
            Target::Direct {
                ip: lan::parse_direct_ip(&a.value)?,
                password: (!a.pin.is_empty()).then_some(a.pin),
            },
        )?,
        "invite" => session::connect(
            app,
            Target::Invite {
                server: a.value,
                secret: a.extra,
                dial: a.ok,
                room: a.room,
                pin: a.pin,
            },
        )?,
        "relay" => {
            let server = a.value.trim();
            ensure!(
                server.len() <= 255 && server.contains(':'),
                "请填写中继地址和端口"
            );
            session::connect(
                app,
                Target::Relay {
                    server: server.into(),
                    secret: a.extra,
                    dial: a.ok,
                },
            )?
        }
        _ => {
            let m = app.lock().unwrap();
            ensure!(m.sid == a.sid, "连接已更换，请重新确认");
            match a.op.as_str() {
                "chat" | "publish" | "fetch" | "answerFetch" | "quality" | "frameRate" | "bitrate" | "audioConsent" | "audioPlayback" | "pictureMode" | "resolution" | "switchDisplay" =>
                    crate::features::action(&m, &a.op, a.id, a.value, a.ok)?,
                "quit" => {
                    m.link.cancel.store(true, Ordering::Release);
                }
                "confirm" => m.command(Cmd::Confirm)?,
                "send" => m.command(Cmd::Send)?,
                "clip" => m.command(Cmd::Clip(a.ok))?,
                "phoneNav" | "phoneTouch" => {
                    if !m.mini
                        && m.sharing.as_ref().is_some_and(|k| {
                            k.id == a.id && k.phase == "sending" && k.side == "phone" && k.touch
                        })
                    {
                        if a.op == "phoneNav" {
                            let nav = match a.value.as_str() {
                                "home" => crate::wire::Navigation::Home,
                                "back" => crate::wire::Navigation::Back,
                                _ => bail!("不支持此导航操作"),
                            };
                            m.command(Cmd::Navigate(a.id, nav))?;
                        } else {
                            m.command(Cmd::Touch(a.id, serde_json::from_str(&a.value)?))?;
                        }
                    }
                }
                "viewInput" => {
                    // A late blur or point may arrive after the peer has stopped.
                    if m.mini
                        || !m.sharing.as_ref().is_some_and(|k| {
                            k.id == a.id && k.phase == "sending" && k.side == "view"
                        })
                    {
                        return Ok(());
                    }
                    let input = serde_json::from_str(&a.value)?;
                    if m.command(Cmd::ViewInput(a.id, input)).is_err() {
                        // Never silently drop a button-up or release on congestion.
                        m.link.cancel.store(true, Ordering::Release);
                        bail!("控制通道拥堵，正在断开连接");
                    }
                }
                "reply" => m.command(Cmd::Reply(a.id, a.ok))?,
                "cancel" => m.command(Cmd::Cancel(a.id))?,
                "request" => m.command(Cmd::Request(a.value))?,
                "permit" => m.command(Cmd::Permit(a.id, a.ok))?,
                "unattended" => {
                    if a.ok {
                        ensure!(
                            !m.mini && m.link.phase == "ready" && m.link.encrypted,
                            "请先核对并建立加密连接，再在主窗口开启"
                        );
                    }
                    if m.command(Cmd::Unattended(a.ok)).is_err() {
                        ensure!(!a.ok, "暂时无法开启，请重试");
                        // Revocation must work even when the command channel is full.
                        m.link.cancel.store(true, Ordering::Release);
                    }
                }
                "stop" => {
                    if m.command(Cmd::Stop(a.id)).is_err() {
                        m.link.cancel.store(true, Ordering::Release);
                    }
                }
                _ => bail!("操作不可用"),
            }
        }
    }
    Ok(())
}
fn shutdown(app: &Shared, window: &Window) -> bool {
    let busy = {
        let m = app.lock().unwrap();
        m.incoming.is_some() || m.outgoing.is_some() || m.sharing.is_some() || m.packing
    };
    if busy
        && rfd::MessageDialog::new()
            .set_parent(window)
            .set_title("退出连屿？")
            .set_description("当前传输或共享将被中断。已完整接收的文件会保留。")
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            != rfd::MessageDialogResult::Yes
    {
        return false;
    }
    {
        let mut m = app.lock().unwrap();
        m.config.visible = false;
        m.link.cancel.store(true, Ordering::Release);
        m.pack_stop.store(true, Ordering::Release);
    }
    for _ in 0..100 {
        let mut m = app.lock().unwrap();
        if !m.packing && m.link.phase.is_empty() {
            m.clear();
            return true;
        }
        drop(m);
        thread::sleep(Duration::from_millis(25));
    }
    app.lock().unwrap().clear();
    true
}
fn viewing(m: &Model) -> Option<(u32, u32)> {
    m.sharing
        .as_ref()
        .filter(|s| {
            !m.stopped && !m.mini && s.phase == "sending" && matches!(s.side.as_str(), "view" | "phone")
        })
        .map(|s| (m.sid, s.id))
}

fn ui_response(app: &Shared, req: &Request<Vec<u8>>, html: &str) -> Response<Cow<'static, [u8]>> {
    let response = Response::builder()
        .header("Cache-Control", "no-store")
        .header("Cross-Origin-Resource-Policy", "same-origin")
        .header("X-Content-Type-Options", "nosniff");
    let missing = || {
        Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header("Cache-Control", "no-store")
            .body(Cow::Borrowed(&[][..]))
            .unwrap()
    };
    let uri = req.uri();
    if req.method() != Method::GET
        || uri.scheme_str() != Some("linkloom")
        || uri.authority().map(|host| host.as_str()) != Some("localhost")
        || uri.query().is_some()
    {
        return missing();
    }
    if uri.path() == "/" {
        return response
            .header("Content-Type", "text/html; charset=utf-8")
            .body(Cow::Owned(html.as_bytes().to_vec()))
            .unwrap();
    }
    if req
        .headers()
        .get("sec-fetch-site")
        .is_some_and(|site| site != "same-origin")
    {
        return missing();
    }
    let Some((sid, id)) = uri.path().strip_prefix("/frame/").and_then(|path| {
        let (sid, id) = path.split_once('/')?;
        Some((sid.parse::<u32>().ok()?, id.parse::<u32>().ok()?))
    }) else {
        return missing();
    };
    // This is a WebView2 resource handler, not a local HTTP server. Consume
    // the latest slot only for the still-authorized viewer, under the same lock.
    let (frame, pulse) = {
        let mut m = app.lock().unwrap();
        if viewing(&m) != Some((sid, id)) {
            return missing();
        }
        let frame = m.frame.take();
        let pulse = if let Some(frame) = &frame {
            let tag = blake3::hash(&frame.jpeg);
            m.frame_tag = Some(tag);
            m.frame_cursor = None;
            Some((tag, frame.x, frame.y))
        } else {
            m.frame_tag.zip(m.frame_cursor.take()).map(|(tag, (x, y))| (tag, x, y))
        };
        (frame, pulse)
    };
    if let Some((tag, x, y)) = pulse {
        let tag = tag.to_hex();
        let matches = req
            .headers()
            .get("X-Linkloom-Jpeg")
            .is_some_and(|shown| shown == tag.as_str());
        if let Some(frame) = frame.filter(|_| !matches) {
            let mut builder = response
                .header("X-Linkloom-Jpeg", tag.as_str())
                .header("X-Linkloom-X", x.to_string())
                .header("X-Linkloom-Y", y.to_string());
            let content_type = match frame.codec {
                crate::video::FrameCodec::H264 => {
                    builder = builder
                        .header("X-Linkloom-Codec", "h264")
                        .header("X-Linkloom-Encoded-Bytes", frame.encoded_bytes.to_string());
                    "image/bmp"
                }
                crate::video::FrameCodec::Jpeg => {
                    builder = builder.header("X-Linkloom-Codec", "jpeg");
                    "image/jpeg"
                }
            };
            return builder
                .header("Content-Type", content_type)
                .body(Cow::Owned(frame.jpeg))
                .unwrap();
        }
        // A cursor-only update must not keep an older or failed decode alive.
        // The sender will also refresh the full frame periodically.
        if matches {
            return response
                .header("X-Linkloom-Jpeg", tag.as_str())
                .header("X-Linkloom-X", x.to_string())
                .header("X-Linkloom-Y", y.to_string())
                .status(StatusCode::NO_CONTENT)
                .body(Cow::Borrowed(&[][..]))
                .unwrap();
        }
    }
    response
        .status(StatusCode::NO_CONTENT)
        .body(Cow::Borrowed(&[][..]))
        .unwrap()
}

fn ui_builder(context: &mut WebContext, app: Shared) -> WebViewBuilder<'_> {
    let html = include_str!("../ui/index.html")
        .replace("/*STYLE*/", include_str!("../ui/style.css"))
        .replace("<!--ILLUSTRATION-->", include_str!("../ui/art.svg"))
        .replace("/*APP*/", include_str!("../ui/app.js"));
    WebViewBuilder::new_with_web_context(context)
        .with_devtools(false)
        .with_background_color((245, 247, 251, 255))
        .with_navigation_handler(|url| {
            #[cfg(test)]
            eprintln!("navigation: {}", url.chars().take(55).collect::<String>());
            matches!(
                url.as_str(),
                "http://linkloom.localhost/"
                    | "https://linkloom.localhost/"
                    | "linkloom://localhost/"
            )
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_custom_protocol("linkloom".into(), move |_, req| ui_response(&app, &req, &html))
        .with_url("linkloom://localhost/")
}

#[test]
fn frame_resource_is_private_current_and_consumed_once() -> Result<()> {
    let app = Model::new(Config {
        name: "Test".into(),
        dir: PathBuf::new(),
        visible: false,
        encrypted: true,
        side: default_side(),
        password: default_password(),
    });
    let fixture = crate::screen::capture()?;
    let (x, y, jpeg) = (fixture.x, fixture.y, fixture.jpeg.clone());
    {
        let mut m = app.lock().unwrap();
        m.sid = 4;
        m.sharing = Some(Sharing {
            id: 2,
            phase: "sending",
            side: "view".into(),
            touch: false,
        });
        m.frame = Some(fixture);
    }
    let get = |uri: &str, site: &str| {
        let req = Request::builder()
            .uri(uri)
            .header("Sec-Fetch-Site", site)
            .body(Vec::new())
            .unwrap();
        ui_response(&app, &req, "")
    };
    let path = "linkloom://localhost/frame/4/2";
    assert_eq!(get(path, "cross-site").status(), StatusCode::NOT_FOUND);
    for uri in [
        "linkloom://localhost/frame/3/2",
        "linkloom://localhost/frame/4/1",
        "linkloom://localhost/frame/4/2?cache=1",
        "linkloom://other/frame/4/2",
    ] {
        assert_eq!(get(uri, "same-origin").status(), StatusCode::NOT_FOUND);
    }
    app.lock().unwrap().mini = true;
    assert_eq!(get(path, "same-origin").status(), StatusCode::NOT_FOUND);
    app.lock().unwrap().mini = false;
    let frame = get(path, "same-origin");
    assert_eq!(frame.status(), StatusCode::OK);
    assert_eq!(frame.headers()["Cache-Control"], "no-store");
    assert_eq!(frame.headers()["Content-Type"], "image/jpeg");
    assert_eq!(frame.headers()["X-Linkloom-X"], x.to_string());
    assert_eq!(frame.headers()["X-Linkloom-Y"], y.to_string());
    assert_eq!(frame.body().as_ref(), jpeg);
    let tag = frame.headers()["X-Linkloom-Jpeg"].clone();
    let same_frame = Request::builder()
        .uri(path)
        .header("Sec-Fetch-Site", "same-origin")
        .header("X-Linkloom-Jpeg", &tag)
        .body(Vec::new())?;
    assert!(!ui_response(&app, &same_frame, "")
        .headers()
        .contains_key("X-Linkloom-Jpeg"));
    app.lock().unwrap().frame = Some(crate::video::Frame::jpeg(jpeg, x + 1, y));
    let same = ui_response(&app, &same_frame, "");
    assert_eq!(same.status(), StatusCode::NO_CONTENT);
    assert_eq!(same.headers()["X-Linkloom-Jpeg"], tag);
    assert_eq!(same.headers()["X-Linkloom-X"], (x + 1).to_string());
    assert!(same.body().is_empty());
    let different_tag = Request::builder()
        .uri(path)
        .header("X-Linkloom-Jpeg", "unrecognized")
        .body(Vec::new())?;
    app.lock().unwrap().frame_cursor = Some((x + 2, y));
    assert!(!ui_response(&app, &different_tag, "").headers().contains_key("X-Linkloom-Jpeg"));
    app.lock().unwrap().frame_cursor = Some((x + 3, y));
    let cursor = ui_response(&app, &same_frame, "");
    assert_eq!(cursor.status(), StatusCode::NO_CONTENT);
    assert_eq!(cursor.headers()["X-Linkloom-X"], (x + 3).to_string());
    assert!(cursor.body().is_empty());
    app.lock().unwrap().frame = Some(crate::screen::capture()?);
    assert_eq!(
        ui_response(&app, &different_tag, "").status(),
        StatusCode::OK
    );
    let mut m = app.lock().unwrap();
    m.sharing = None;
    m.frame = Some(crate::screen::capture()?);
    drop(m);
    assert_eq!(get(path, "same-origin").status(), StatusCode::NOT_FOUND);
    Ok(())
}

#[test]
fn frame_resource_serves_h264_bmp_headers_and_cursor_pulse() -> Result<()> {
    let app = Model::new(Config {
        name: "Test".into(),
        dir: PathBuf::new(),
        visible: false,
        encrypted: true,
        side: default_side(),
        password: default_password(),
    });
    let bmp = b"BM\x3a\x00\x00\x00\x00\x00\x00\x00\x36\x00\x00\x00\x28\x00\x00\x00\x01\x00\x00\x00\x01\x00\x00\x00\x01\x00\x18\x00\x00\x00\x00\x00\x04\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x10\x20\x30\x00".to_vec();
    {
        let mut m = app.lock().unwrap();
        m.sid = 7;
        m.sharing = Some(Sharing {
            id: 5,
            phase: "sending",
            side: "view".into(),
            touch: false,
        });
        m.frame = Some(crate::video::Frame::h264_bmp(bmp.clone(), 4321, 120, 240));
    }
    let path = "linkloom://localhost/frame/7/5";
    let req = Request::builder()
        .uri(path)
        .header("Sec-Fetch-Site", "same-origin")
        .body(Vec::new())?;
    let resp = ui_response(&app, &req, "");
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()["Content-Type"], "image/bmp");
    assert_eq!(resp.headers()["X-Linkloom-Codec"], "h264");
    assert_eq!(resp.headers()["X-Linkloom-Encoded-Bytes"], "4321");
    assert_eq!(resp.headers()["X-Linkloom-X"], "120");
    assert_eq!(resp.headers()["X-Linkloom-Y"], "240");
    assert_eq!(resp.body().as_ref(), bmp.as_slice());
    let tag = resp.headers()["X-Linkloom-Jpeg"].clone();

    app.lock().unwrap().frame_cursor = Some((300, 400));
    let pulse_req = Request::builder()
        .uri(path)
        .header("Sec-Fetch-Site", "same-origin")
        .header("X-Linkloom-Jpeg", &tag)
        .body(Vec::new())?;
    let pulse = ui_response(&app, &pulse_req, "");
    assert_eq!(pulse.status(), StatusCode::NO_CONTENT);
    assert_eq!(pulse.headers()["X-Linkloom-Jpeg"], tag);
    assert_eq!(pulse.headers()["X-Linkloom-X"], "300");
    assert_eq!(pulse.headers()["X-Linkloom-Y"], "400");
    assert!(pulse.body().is_empty());
    Ok(())
}

#[test]
#[ignore = "requires a Windows desktop with WebView2; renders an isolated hidden window"]
fn native_ui_smoke() -> Result<()> {
    use tao::platform::{run_return::EventLoopExtRunReturn, windows::EventLoopBuilderExtWindows};
    let temp = tempfile::tempdir()?;
    let mut events = EventLoopBuilder::<String>::with_user_event()
        .with_any_thread(true)
        .build();
    let proxy = events.create_proxy();
    let window = WindowBuilder::new().with_visible(false).build(&events)?;
    let mut context = WebContext::new(Some(temp.path().join("webview")));
    let state = Model::new(Config {
        name: "Test".into(),
        dir: temp.path().to_owned(),
        visible: false,
        encrypted: false,
        side: default_side(),
        password: default_password(),
    });
    let view = ui_builder(&mut context, state.clone())
        .with_on_page_load_handler(|_, url| eprintln!("page: {url}"))
        .with_ipc_handler(move |r| {
            eprintln!("ipc: {}", r.body());
            let _ = proxy.send_event(r.body().clone());
        })
        .build(&window)?;
    let initial_state = serde_json::to_string(&*state.lock().unwrap())?;
    let ready_state = {
        let mut m = state.lock().unwrap();
        m.sid = 1;
        m.link.phase = "ready";
        m.link.peer = "Peer".into();
        m.link.addr = "127.0.0.1".into();
        m.link.route = "直连".into();
        m.link.encrypted = true;
        m.link.confirmed = true;
        m.link.extra.caps = crate::features::Capabilities {
            chat: true,
            shelf: true,
            desktop: true,
            viewer: true,
            frame_pulse: true,
            quick_video: true,
            frame_rate: true,
            extended_frame_rate: true,
            custom_frame_rate: true,
            video_bitrate: true,
            audio: true,
            picture_mode: true,
            resolution: true,
            latency_probe: true,
            h264_video: true,
        };
        m.link.extra.published = 1;
        m.link.extra.remote_id = 2;
        m.link.extra.remote = vec![crate::files::Item {
            name: "doc.txt".into(),
            size: 42,
        }];
        m.link.extra.messages.push_back(crate::features::Line {
            mine: false,
            text: "hello".into(),
        });
        serde_json::to_string(&*m)?
    };
    let viewer_state = {
        let mut m = state.lock().unwrap();
        m.sharing = Some(Sharing {
            id: 1,
            phase: "sending",
            side: "view".into(),
            touch: false,
        });
        m.link.extra.view = crate::features::View {
            quality: crate::video::Quality::Balanced,
            frame_rate: crate::video::FrameRate::AUTO,
            bitrate: crate::video::Bitrate::default(),
            audio_allowed: false,
            audio_requested: false,
            audio_active: false,
            picture_mode: crate::video::PictureMode::Snapshot,
            resolution: crate::video::Resolution::Auto,
            displays: vec!["Display 1".into(), "Display 2".into()],
            current: 0,
            requested: String::new(),
        };
        m.frame = Some(crate::screen::capture()?);
        serde_json::to_string(&*m)?
    };
    let mut ok = false;
    let mut js_error = None;
    let end = Instant::now() + Duration::from_secs(10);
    events.run_return(|e,_,control|{
        if let Event::UserEvent(s)=e {
            if s=="ready"{
                let script = format!(
                    r#"(() => {{
                        window.__smokeErrors = [];
                        window.addEventListener('error', e => window.__smokeErrors.push(e.message || String(e)));
                        window.addEventListener('unhandledrejection', e => window.__smokeErrors.push(String(e.reason)));
                        try {{
                            window.sync({initial_state});
                            if (!document.querySelector('.connectionList') || !document.querySelector('#directConnect')
                                || !document.querySelector('#connectPassword[type=password]') || document.querySelector('.layoutGrid')
                                || document.title !== '连屿') {{
                                throw new Error('expected connection page on launch');
                            }}
                            go('keys');
                            if (document.querySelectorAll('.layoutCell').length !== 9 || !document.querySelector('.layoutCell.home')) {{
                                throw new Error('expected the 3x3 layout on the mouse page');
                            }}
                            act('gridSize','5');
                            if (document.querySelectorAll('.layoutCell').length !== 25) {{
                                throw new Error('expected the optional 5x5 layout');
                            }}
                            act('gridSize','0');
                            if (!document.querySelector('.layoutCanvas .canvasCell.home')) {{
                                throw new Error('expected infinite canvas with a local device');
                            }}
                            if (!document.querySelector('.layoutCanvas .canvasCell.peer')) {{
                                throw new Error('expected at least one peer or placeholder');
                            }}
                            window.sync({ready_state});
                            go('files');
                            if (document.querySelectorAll('.grid article').length !== 2
                                || document.querySelector('.chatCard,.shelfCard')) {{
                                throw new Error('expected only send and receive');
                            }}
                            window.sync({viewer_state});
                            setTimeout(async () => {{
                                try {{
                                    const viewer = document.querySelector('#viewer');
                                    const quality = document.querySelector('#viewerQuality .qualityGroup');
                                    const fps = document.querySelector('#remoteFps');
                                    const display = document.querySelector('#remoteDisplay');
                                    const resolution = document.querySelector('#remoteResolution');
                                    const direct = document.querySelector('#directText');
                                    const directRow = document.querySelector('#viewerDirect');
                                    if (!viewer || !quality || !fps || fps.value!=='' || fps.inputMode!=='numeric'
                                        || !display || !direct || !directRow || directRow.hidden
                                        || !resolution || resolution.value !== 'auto' || resolution.options.length !== 4
                                        || !viewer.querySelector('#remoteBitrate') || !viewer.querySelector('[data-op=audioPlayback]')) {{
                                        throw new Error('missing live remote viewer controls');
                                    }}
                                    act('viewOnly');
                                    if (!viewer.classList.contains('viewOnly') || !directRow.hasAttribute('inert')) {{
                                        throw new Error('watch only did not disable direct input');
                                    }}
                                    act('viewOnly');act('viewCursor');
                                    if (!viewer.classList.contains('hideRemoteCursor')) throw new Error('cursor toggle failed');
                                    act('viewCursor');
                                    await window.frame(1,1);
                                    for (let attempt=0; !viewer.classList.contains('loaded') && attempt<50; attempt++) {{
                                        await new Promise(resolve=>setTimeout(resolve,40));
                                    }}
                                    const img=document.querySelector('#displayFrame');
                                    if (!viewer.classList.contains('loaded') || img.naturalWidth!==32 || !img.src.startsWith('blob:')) {{
                                        throw new Error('binary JPEG did not decode');
                                    }}
                                    window.__repeatFrame = async () => {{
                                        try {{
                                            const src = img.src;
                                            const cursor = document.querySelector('#cursor');
                                            const left = cursor.style.left;
                                            await window.frame(1,1);
                                            if (img.src!==src || cursor.style.left===left) {{
                                                throw new Error('identical JPEG should update the cursor without a new image');
                                            }}
                                            if (window.__smokeErrors.length) {{
                                                throw new Error('JS errors: ' + window.__smokeErrors.join('; '));
                                            }}
                                            window.ipc.postMessage('rendered');
                                        }} catch (err) {{
                                            window.ipc.postMessage('error:' + (err.stack || err));
                                        }}
                                    }};
                                    window.ipc.postMessage('repeat-frame');
                                }} catch (err) {{
                                    window.ipc.postMessage('error:' + (err && err.stack ? err.stack : err));
                                }}
                            }}, 50);
                        }} catch (err) {{
                            window.ipc.postMessage('error:' + (err && err.stack ? err.stack : err));
                        }}
                    }})()"#
                );
                let _=view.evaluate_script(&script);
            }else if s=="repeat-frame"{
                state.lock().unwrap().frame_cursor=Some((42000,456));
                let _=view.evaluate_script("window.__repeatFrame()");
            }else if s=="rendered"{ok=true;}
            else if let Some(msg) = s.strip_prefix("error:") {
                js_error = Some(msg.to_owned());
            }
        }
        *control=if ok || js_error.is_some() || Instant::now()>=end{ControlFlow::Exit}else{ControlFlow::WaitUntil(end)};
    });
    if let Some(err) = js_error {
        bail!("WebView2 smoke failed: {err}");
    }
    ensure!(ok, "WebView2 did not render the expected UI states");
    Ok(())
}

struct MainBounds {
    pos: Option<PhysicalPosition<i32>>,
    size: PhysicalSize<u32>,
    maximized: bool,
}
fn resize(app: &Shared, window: &Window, full: &mut Option<MainBounds>, mini: bool) {
    if full.is_some() == mini {
        return;
    }
    if mini {
        {
            let m = app.lock().unwrap();
            if let Some(k) = m.sharing.as_ref().filter(|k| {
                matches!(k.side.as_str(), "view" | "phone")
                    && matches!(k.phase, "asking" | "sending")
            }) {
                if m.command(Cmd::Stop(k.id)).is_err() {
                    m.link.cancel.store(true, Ordering::Release);
                }
            }
        }
        let maximized = window.is_maximized();
        if maximized {
            window.set_maximized(false);
        }
        *full = Some(MainBounds {
            pos: window.outer_position().ok(),
            size: window.inner_size(),
            maximized,
        });
        window.set_min_inner_size(Some(LogicalSize::new(340., 138.)));
        window.set_inner_size(LogicalSize::new(340., 138.));
        window.set_resizable(false);
        window.set_always_on_top(true);
        window.set_title("连屿 · 小组件");
        if let Some(mon) = window.current_monitor() {
            let start = mon.position();
            let size = mon.size();
            let x = start.x + size.width as i32 - (375. * window.scale_factor()) as i32;
            let y = start.y + size.height as i32 - (275. * window.scale_factor()) as i32;
            window.set_outer_position(PhysicalPosition::new(x.max(start.x), y.max(start.y)));
        }
    } else if let Some(old) = full.take() {
        window.set_always_on_top(false);
        window.set_resizable(true);
        window.set_min_inner_size(Some(LogicalSize::new(820., 580.)));
        if let Some(pos) = old.pos {
            window.set_outer_position(pos);
        }
        window.set_inner_size(old.size);
        if old.maximized {
            window.set_maximized(true);
        }
        window.set_title("连屿");
    }
    app.lock().unwrap().mini = mini;
}
pub fn run() -> Result<()> {
    let event_loop = EventLoopBuilder::<Ui>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let drag = proxy.clone();
    let drop_target = proxy.clone();
    let updater = proxy.clone();
    let frame_proxy = proxy.clone();
    let wake = Arc::new(crate::video::FrameWake::new(move || {
        let _ = frame_proxy.send_event(Ui::Frame);
    }));
    let start_hidden = std::env::args_os().skip(1).any(|arg| arg == "--tray");
    let window = WindowBuilder::new()
        .with_visible(!start_hidden)
        .with_title("连屿")
        .with_inner_size(LogicalSize::new(1120., 746.))
        .with_min_inner_size(LogicalSize::new(820., 580.))
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_taskbar_icon(Icon::from_resource(1, None).ok())
        .build(&event_loop)?;
    let tray_proxy = proxy.clone();
    let tray = crate::tray::Tray::attach(window.hwnd() as _, move |action| {
        let _ = tray_proxy.send_event(Ui::Tray(action));
    });
    if tray.is_err() {
        window.set_visible(true);
    }
    let app = Model::new(Config::load());
    app.lock().unwrap().config.save()?;
    {
        let mut m = app.lock().unwrap();
        m.autostart = crate::tray::autostart();
        if let Err(e) = &tray { m.note(e.to_string()); }
        let storage = data_dir();
        m.device_id = load_device_id(&storage)?;
        m.book = crate::address_book::Book::open(storage.join("address-book.json"));
        m.frame_wake = Some(wake.clone());
    }
    let mut context = WebContext::new(Some(data_dir().join("WebView")));
    let view = ui_builder(&mut context, app.clone())
        .with_ipc_handler(move |req| {
            if req.body().len() <= 4096 {
                let _ = proxy.send_event(Ui::Action(req.body().clone()));
            }
        })
        .with_drag_drop_handler(move |ev| {
            match ev {
                DragDropEvent::Drop { paths, position } => {
                    let _ = drag.send_event(Ui::Drop(paths, position));
                }
                DragDropEvent::Enter { .. } => {
                    let _ = drag.send_event(Ui::Drag(true));
                }
                DragDropEvent::Leave => {
                    let _ = drag.send_event(Ui::Drag(false));
                }
                _ => {}
            }
            true
        })
        .build(&window)
        .context("无法创建应用窗口，请检查 Microsoft Edge WebView2 运行时")?;
    lan::start(app.clone());
    crate::update::check_background(&app);
    let mut last = Vec::new();
    let mut current = Vec::new();
    let mut last_meters = [None, None];
    let mut last_notice = false;
    let mut initialized = false;
    let mut full = None;
    let mut next = Instant::now();
    let mut next_screen_scan = next;
    let mut last_viewer = None;
    event_loop.run(move |event, _, control| {
        let _keep_context = &context;
        let mut frame_hint = None;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if tray.is_ok() {
                    {
                        let m = app.lock().unwrap();
                        if let Some(k) = m.sharing.as_ref().filter(|k|
                            matches!(k.side.as_str(), "view" | "phone") && matches!(k.phase, "asking" | "sending"))
                        {
                            if m.command(Cmd::Stop(k.id)).is_err() {
                                m.link.cancel.store(true, Ordering::Release);
                            }
                        }
                    }
                    resize(&app, &window, &mut full, false);
                    window.set_visible(false);
                    next = Instant::now();
                } else if shutdown(&app, &window) {
                    *control = ControlFlow::Exit;
                    return;
                }
            }
            Event::UserEvent(Ui::Tray(crate::tray::Action::Open)) => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
                next = Instant::now();
            }
            Event::UserEvent(Ui::Tray(crate::tray::Action::Exit)) => {
                if shutdown(&app, &window) {
                    *control = ControlFlow::Exit;
                    return;
                }
            }
            Event::UserEvent(Ui::UpdateReady(path)) => {
                let mut m = app.lock().unwrap();
                m.update.busy = false;
                if !m.link.phase.is_empty() || m.packing {
                    m.update.status = "请先断开连接或等文件打包完成，再安装更新";
                } else {
                    let installed = crate::update::installed();
                    let mut cmd = Command::new(&path);
                    if installed { cmd.args(["/S", "/AISLOPEUPDATE"]); }
                    match cmd.spawn() {
                        Ok(_) => {
                            m.stopped = true;
                            m.config.visible = false;
                            *control = ControlFlow::Exit;
                            return;
                        }
                        Err(_) => m.update.status = "无法启动安装程序，请重试",
                    }
                }
                next = Instant::now();
            }
            Event::UserEvent(Ui::Frame) => {
                wake.ready();
                if initialized {
                    let m = app.lock().unwrap();
                    frame_hint = viewing(&m).filter(|_| m.frame.is_some() || m.frame_cursor.is_some());
                    // Establish the viewer DOM before announcing the first frame.
                    if frame_hint.is_some() && frame_hint != last_viewer {
                        next = Instant::now();
                    }
                }
            }
            Event::UserEvent(msg) => {
                let result = match msg {
                    Ui::Action(raw) => {
                        if raw == "ready" {
                            initialized = true;
                            last.clear();
                            Ok(())
                        } else {
                            serde_json::from_str::<Action>(&raw)
                                .map_err(|_| anyhow::anyhow!("无效的界面请求"))
                                .and_then(|a| match a.op.as_str() {
                                    "mini" | "restore" => {
                                        resize(&app, &window, &mut full, a.op == "mini");
                                        Ok(())
                                    }
                                    "updateCheck" => {
                                        crate::update::check_background(&app);
                                        Ok(())
                                    }
                                    "updateInstall" => {
                                        let mut m = app.lock().unwrap();
                                        ensure!(!m.mini && !m.stopped && m.sid == a.sid, "请先打开主窗口");
                                        ensure!(m.link.phase.is_empty() && !m.packing, "请先断开连接或等待打包结束");
                                        ensure!(!m.update.busy, "更新正在进行");
                                        let candidate = m.update.next.clone().context("请先检查更新")?;
                                        m.update.busy = true;
                                        m.update.status = "正在下载并校验安装包…";
                                        let app = app.clone();
                                        let proxy = updater.clone();
                                        thread::spawn(move || {
                                            let path = data_dir().join("updates").join("Linkloom-Setup-x64.exe");
                                            match crate::update::download(&candidate, &path) {
                                                Ok(()) => { let _ = proxy.send_event(Ui::UpdateReady(path)); }
                                                Err(_) => {
                                                    let mut m = app.lock().unwrap();
                                                    m.update.busy = false;
                                                    m.update.status = "下载安装包失败或校验不通过，请重试";
                                                }
                                            }
                                        });
                                        Ok(())
                                    }
                                    "autostart" => {
                                        crate::tray::set_autostart(a.ok)?;
                                        app.lock().unwrap().autostart = crate::tray::autostart();
                                        Ok(())
                                    }
                                    "exit" => {
                                        if shutdown(&app, &window) {
                                            *control = ControlFlow::Exit;
                                        }
                                        Ok(())
                                    }
                                    _ => action(&app, a, &window),
                                })
                        }
                    }
                    Ui::Drop(paths, (x,y)) => {
                        let sid = app.lock().unwrap().sid;
                        let target = drop_target.clone();
                        let request = format!("typeof sendDropAt==='function' && sendDropAt({x},{y},{sid})");
                        view.evaluate_script_with_callback(&request, move |result| {
                            let _ = target.send_event(Ui::Dropped(paths.clone(),sid,result == "true"));
                        }).map_err(Into::into)
                    }
                    Ui::Dropped(paths, sid, send_now) => {
                        let _ = view.evaluate_script("drag(false)");
                        if send_now {
                            (|| {
                                let m = app.lock().unwrap();
                                ensure!(m.sid == sid && m.link.phase == "ready" && m.link.trusted && !m.mini,
                                    "连接已变化，请重新拖到对方设备");
                                ensure!((1..=64).contains(&paths.len()), "一次最多拖入 64 个文件");
                                ensure!(paths.iter().all(|p| p.is_file()), "接收格只直接发送普通文件；文件夹请在互传页添加");
                                m.command(Cmd::SendDrop(paths))
                            })()
                        } else {
                            resize(&app, &window, &mut full, false);
                            let _ = view.evaluate_script("go('files')");
                            add(&app, paths)
                        }
                    }
                    Ui::Drag(b) => {
                        let _ = view.evaluate_script(&format!("drag({b})"));
                        Ok(())
                    }
                    Ui::Frame | Ui::Tray(_) | Ui::UpdateReady(_) => unreachable!(),
                };
                if let Err(e) = result {
                    app.lock().unwrap().note(e.to_string());
                }
                if matches!(*control, ControlFlow::Exit) {
                    return;
                }
                next = Instant::now();
            }
            _ => {}
        }
        if Instant::now() >= next {
            next = Instant::now() + Duration::from_millis(130);
            if initialized {
                if Instant::now() >= next_screen_scan {
                    next_screen_scan = Instant::now() + Duration::from_secs(1);
                    let should_scan = {
                        let m = app.lock().unwrap();
                        !m.mini && m.sharing.as_ref().is_none_or(|s| s.phase == "offer")
                    };
                    if should_scan {
                        let screens = crate::screen::choices();
                        app.lock().unwrap().screens = screens;
                    }
                }
                let mut m = app.lock().unwrap();
                let notice = matches!(m.link.phase, "verify" | "approve") && !m.link.confirmed
                    || m.sharing.as_ref().is_some_and(|k| k.phase == "offer")
                    || (m.unattended_seconds > 0
                        && m.sharing
                            .as_ref()
                            .is_some_and(|k| k.phase == "receiving" && k.side == "view"))
                    || m.incoming.as_ref().is_some_and(|j| j.phase == "wait")
                    || m.link.extra.pick.is_some();
                current.clear();
                serde_json::to_writer(&mut current, &*m).unwrap();
                let meters = [&m.outgoing, &m.incoming].map(|job| job.as_ref().map(|j| (j.id, j.done)));
                let sid = m.sid;
                let viewer = viewing(&m);
                last_viewer = viewer;
                let frame = viewer.filter(|_| m.frame.is_some() || m.frame_cursor.is_some());
                if viewer.is_none() {
                    m.clear_frame();
                }
                drop(m);
                if notice && !last_notice {
                    window.request_user_attention(Some(UserAttentionType::Informational));
                }
                last_notice = notice;
                if current != last {
                    let state = std::str::from_utf8(&current).unwrap();
                    let values = serde_json::to_string(&meters).unwrap();
                    let _ = view.evaluate_script(&format!("window.sync({state},{values})"));
                    std::mem::swap(&mut last, &mut current);
                } else if meters != last_meters {
                    let values = serde_json::to_string(&meters).unwrap();
                    let _ = view.evaluate_script(&format!("window.syncProgress({sid},{values})"));
                }
                // Keep steady-state buffers reusable without pinning the memory
                // used by a large history after the user clears it.
                if current.capacity() > 128 * 1024 && current.len() < current.capacity() / 4 {
                    current.shrink_to(current.len().max(128 * 1024));
                }
                last_meters = meters;
                if let Some((sid, id)) = frame {
                    let _ = view.evaluate_script(&format!("window.frame?.({sid},{id})"));
                }
            }
        } else if let Some((sid, id)) = frame_hint {
            // Media updates do not serialize or rebuild unrelated UI state.
            let _ = view.evaluate_script(&format!("window.frame?.({sid},{id})"));
        }
        *control = ControlFlow::WaitUntil(next);
    })
}
