//! The Android bridge reuses the same pairing, file streaming and session code.
#[path = "../../../src/update.rs"]
mod update;
#[path = "../../../src/account.rs"]
mod account;
#[path = "../../../src/address_book.rs"]
mod address_book;
#[allow(dead_code)]
#[path = "../../../src/audio_queue.rs"]
mod audio_queue;
#[path = "../../../src/clip_sync.rs"]
mod clip_sync;
#[path = "../../../src/features.rs"]
mod features;
#[path = "../../../src/files.rs"]
mod files;
mod frame_signal;
mod input;
#[path = "../../../src/lan.rs"]
mod lan;
pub(crate) mod mobile_kvm;
#[path = "../../../src/model.rs"]
mod model;
#[path = "../../../src/rtc_session.rs"]
mod rtc_session;
#[path = "../../../src/session.rs"]
mod session;
#[path = "../../../src/udp_session.rs"]
mod udp_session;
#[path = "../../../src/video.rs"]
mod video;
#[path = "../../../src/wire.rs"]
mod wire;

use anyhow::{bail, ensure, Context, Result};
use input::InputEvent;
use jni::{
    objects::{JByteArray, JClass, JString},
    sys::{jboolean, jbyteArray, jint, jlong, jstring, JNI_FALSE},
    JNIEnv,
};
use model::{Cmd, Config, Model, Shared};
use serde::Deserialize;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Mutex},
    time::{Duration, Instant},
};

// Only the service owns a session. Activity recreation does not replace it.
static CURRENT: Mutex<Option<Shared>> = Mutex::new(None);
static VIEW_FRAME: frame_signal::Pulse = frame_signal::Pulse::new();
// Book mutations are serialized across service instances. Input, projection,
// and network sessions never need this lock.
static BOOK_IO: Mutex<()> = Mutex::new(());

pub(crate) fn frame_changed() {
    VIEW_FRAME.posted();
}

fn current() -> Option<Shared> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn stop() {
    VIEW_FRAME.end(None);
    let previous = CURRENT.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(app) = previous {
        let mut m = app.lock().unwrap_or_else(|e| e.into_inner());
        m.stopped = true;
        m.config.visible = false;
        m.link.cancel.store(true, Ordering::Release);
        m.pack_stop.store(true, Ordering::Release);
        m.sharing = None;
        m.frame = None;
        m.gesture = None;
        m.clip = Default::default();
    }
}

fn init(name: String, dir: PathBuf, private_files: PathBuf) -> Result<()> {
    ensure!(model::valid_name(&name), "无效设备名称");
    // BridgeService passes getCanonicalFile() for either app-private downloads path.
    ensure!(
        dir.is_absolute()
            && dir.is_dir()
            && fs::canonicalize(&dir).is_ok_and(|p| p == dir)
            && (dir.ends_with("app.linkloom/files/Download/Linkloom")
                || dir.ends_with("app.linkloom/files/Downloads/Linkloom")),
        "接收目录不可用"
    );
    stop();
    let app = Model::new(Config {
        name,
        dir,
        visible: true,
        encrypted: true,
        side: model::default_side(),
        password: model::default_password(),
    });
    let private_path = private_files.to_str().is_some_and(|raw| {
        let app_user_dir = |tail: &str| {
            tail.split_once('/')
                .is_some_and(|(user, tail)| digits(user) && tail == "app.linkloom/files")
        };
        raw == "/data/data/app.linkloom/files"
            || raw.strip_prefix("/data/user/").is_some_and(app_user_dir)
            || raw
                .strip_prefix("/mnt/expand/")
                .and_then(|tail| tail.split_once("/user/"))
                .is_some_and(|(volume, tail)| {
                    volume.len() == 36
                        && volume.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit())
                        && app_user_dir(tail)
                })
    });
    {
        let mut m = app.lock().unwrap();
        if private_path
            && private_files.is_dir()
            && fs::canonicalize(&private_files).is_ok_and(|p| p == private_files)
        {
            m.book = address_book::Book::open(private_files.join("address-book.json"));
        } else {
            // An unusual OS mount can make the address book unavailable,
            // but must not disable direct transfer or remote assistance.
            m.note("未找到应用私有目录，无法保存设备簿");
        }
    }
    lan::start(app.clone());
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(app);
    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum BookEdit {
    Reload,
    Save { id: u32, draft: address_book::Draft },
    Remove { id: u32 },
}

fn edit_book(app: &Shared, edit: BookEdit) -> Result<serde_json::Value> {
    // This mutex only serializes file operations, not the session model.
    let _io = BOOK_IO.lock().unwrap_or_else(|e| e.into_inner());
    let mut book = {
        let m = app.lock().unwrap();
        ensure!(!m.stopped, "连接服务已停止");
        m.book.clone()
    };
    // No file work under the model lock. Reload makes a restarted service
    // observe any completed write from its predecessor before modifying it.
    let status = book.reload().and_then(|()| match edit {
        BookEdit::Reload => Ok(()),
        BookEdit::Save { id, draft } => book.save(id, draft).map(|_| ()),
        BookEdit::Remove { id } => book.remove(id),
    });
    let payload = match status {
        Ok(()) => serde_json::json!({ "ok": true, "book": book }),
        Err(e) => serde_json::json!({ "ok": false, "book": book, "message": e.to_string() }),
    };
    let mut m = app.lock().unwrap();
    ensure!(!m.stopped, "连接服务已停止");
    m.book = book;
    Ok(payload)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    op: String,
    id: u32,
    sid: u32,
    value: String,
    ok: bool,
    #[serde(default)]
    extra: String,
    #[serde(default)]
    room: String,
    #[serde(default)]
    pin: String,
    #[serde(default)]
    paths: Vec<PathBuf>,
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

fn stage_path(path: &Path) -> Result<()> {
    let raw = path.to_str().context("文件路径编码无效")?;
    let nested = if let Some(rest) = raw.strip_prefix("/data/user/") {
        let (user, nested) = rest.split_once('/').context("缓存路径无效")?;
        ensure!(digits(user), "无效用户目录");
        nested
    } else {
        raw.strip_prefix("/data/data/")
            .context("不在应用的私有缓存中")?
    };
    let mut parts = nested
        .strip_prefix("app.linkloom/cache/outbox/")
        .context("只允许系统文件选择器暂存的文件")?
        .split('/');
    let batch = parts.next().unwrap_or_default();
    let index = parts.next().unwrap_or_default();
    let name = parts.next().unwrap_or_default();
    ensure!(
        batch.strip_prefix("batch-").is_some_and(digits)
            && digits(index)
            && index.parse::<u32>().is_ok_and(|n| n < 64)
            && parts.next().is_none(),
        "无效的暂存文件"
    );
    files::check_name(name)?;
    // The OS can alias /data/data to /data/user/0. Only trust ancestors above
    // the app's cache directory; refuse links anywhere below that boundary.
    for parent in path.ancestors().skip(1).take(4) {
        ensure!(parent.symlink_metadata()?.is_dir(), "暂存文件夹不可用");
    }
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_file() && meta.nlink() == 1, "不支持特殊文件或链接");
    Ok(())
}

fn dispatch(app: &Shared, a: Action) -> Result<()> {
    if matches!(
        a.op.as_str(),
        "accountLogin" | "accountRefresh" | "accountLogout"
    ) {
        return account::action(app, &a.op, a.sid, a.value, a.extra, a.pin);
    }
    if a.op == "stage" {
        ensure!((1..=64).contains(&a.paths.len()), "请选择 1–64 项文件");
        for p in &a.paths {
            stage_path(p)?;
        }
    }
    let mut m = app.lock().unwrap();
    ensure!(!m.stopped, "连接服务已停止");
    if a.op == "deviceId" {
        ensure!(
            m.device_id.is_empty() && model::valid_id(&a.value),
            "设备 ID 无效"
        );
        m.device_id = a.value;
        return Ok(());
    }
    if a.op == "initPassword" {
        ensure!(m.link.phase.is_empty(), "请先断开连接");
        if model::usable_password(&a.value) {
            m.config.password = a.value;
        }
        return Ok(());
    }
    if a.op == "exported" {
        // The original is left untouched even if the next session has started.
        let p = Path::new(&a.value);
        ensure!(
            a.ok && p.is_absolute() && p.parent() == Some(&m.config.dir),
            "无效导出路径"
        );
        m.exports.retain(|item| item.as_os_str() != p.as_os_str());
        return Ok(());
    }
    ensure!(m.sid == a.sid, "连接已更换，请重新确认");
    match a.op.as_str() {
        "udpStun" => udp_session::configure(&mut m, a.sid, &a.value)?,
        "rtcToggle" => rtc_session::configure(&mut m, a.sid, a.ok)?,
        "setPassword" => {
            let pw = a.value.trim();
            ensure!(pw.is_empty() || model::usable_password(pw), "请设置非默认密码，或留空使用手动授权");
            ensure!(m.link.phase.is_empty(), "请先断开连接");
            m.config.password = pw.into();
            m.note(if pw.is_empty() {
                "已关闭密码直连"
            } else {
                "连接密码已更新"
            });
        }
        "clearError" => m.last_error.clear(),
        "invite" => {
            drop(m);
            return session::connect(
                app,
                session::Target::Invite {
                    server: a.value,
                    secret: a.extra,
                    dial: a.ok,
                    room: a.room,
                    pin: a.pin,
                },
            );
        }
        "dial" => {
            let ip = lan::parse_direct_ip(&a.value)?;
            let password = (!a.pin.is_empty()).then_some(a.pin);
            drop(m);
            return session::connect(app, session::Target::Direct { ip, password });
        }
        "relay" => {
            let server = a.value.trim();
            ensure!(
                server.len() <= 255 && server.contains(':'),
                "请填写中继地址和端口"
            );
            drop(m);
            return session::connect(
                app,
                session::Target::Relay {
                    server: server.to_owned(),
                    secret: a.extra,
                    dial: a.ok,
                },
            );
        }
        "quit" => {
            m.link.cancel.store(true, Ordering::Release);
            frame_changed();
        }
        "stage" => m.stage(a.paths)?,
        "clear" => {
            ensure!(m.outgoing.is_none(), "发送中不能清空列表");
            ensure!(m.link.extra.published == 0, "请先撤回共享文件列表");
            m.clear();
        }
        "confirm" if matches!(m.link.phase, "verify" | "approve") => m.command(Cmd::Confirm)?,
        "stop" => {
            if m.link.phase == "ready" && m.command(Cmd::Stop(a.id)).is_err() {
                // Never let a saturated motion queue defeat an emergency stop.
                m.link.cancel.store(true, Ordering::Release);
                frame_changed();
            }
        }
        _ => {
            ensure!(
                m.link.phase == "ready" && !m.link.cancel.load(Ordering::Acquire),
                "请先完成配对"
            );
            match a.op.as_str() {
                "chat" | "publish" | "fetch" | "answerFetch" | "quality" | "frameRate" | "bitrate" | "pictureMode" | "resolution" | "switchDisplay" =>
                    features::action(&m, &a.op, a.id, a.value, a.ok)?,
                "send" => m.command(Cmd::Send)?,
                "reply" => m.command(Cmd::Reply(a.id, a.ok))?,
                "cancel" => m.command(Cmd::Cancel(a.id))?,
                "clip" => m.command(Cmd::Clip(a.ok))?,
                "text" => {
                    ensure!(m.clip.enabled, "请先在两台设备开启剪贴板共享");
                    ensure!(
                        !a.value.is_empty() && !a.value.contains('\0') && a.value.len() <= 16384,
                        "仅支持 16 KiB 以内的纯文本"
                    );
                    m.command(Cmd::Text(a.value))?;
                }
                "request" if matches!(a.value.as_str(), "mobile" | "view") && !m.link.mobile => {
                    m.command(Cmd::Request(a.value))?
                }
                "hostPermit" => {
                    if m.sharing
                        .as_ref()
                        .is_some_and(|s| s.id == a.id && s.side == "phone" && s.phase == "offer")
                        && m.command(Cmd::HostPermit(a.id, a.ok, a.ok && a.value == "touch"))
                            .is_err()
                    {
                        m.link.cancel.store(true, Ordering::Release);
                    }
                }
                "event" => {
                    let Some(k) = m.sharing.as_ref().filter(|s| {
                        s.id == a.id
                            && matches!(s.side.as_str(), "mobile" | "view")
                            && s.phase == "sending"
                    }) else {
                        return Ok(());
                    };
                    let ev: InputEvent = serde_json::from_str(&a.value)?;
                    ensure!(
                        !matches!(ev, InputEvent::Begin)
                            && !(k.side == "mobile" && matches!(ev, InputEvent::Point { .. } | InputEvent::Click { .. }))
                            && !(k.side == "view" && matches!(ev, InputEvent::Move { .. })),
                        "无效的键鼠事件"
                    );
                    let motion = matches!(ev, InputEvent::Move { .. } | InputEvent::Wheel { .. });
                    if m.command(Cmd::MobileEvent(a.id, ev)).is_err() && !motion {
                        // Key and button releases must never get lost.
                        m.link.cancel.store(true, Ordering::Release);
                    }
                }
                _ => bail!("该操作不可用"),
            }
        }
    }
    Ok(())
}

// Frame data never travels through the JSON snapshot or persists to disk.
fn sharing(m: &Model, sid: jlong, id: jlong, side: &str, phase: &str) -> bool {
    !m.stopped
        && !m.link.cancel.load(Ordering::Acquire)
        && m.link.phase == "ready"
        && i64::from(m.sid) == sid
        && m.sharing
            .as_ref()
            .is_some_and(|s| i64::from(s.id) == id && s.phase == phase && s.side == side)
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeBeginFrameWait(
    env: JNIEnv,
    _: JClass,
) -> jlong {
    // UI thread: this only touches the tiny signal lock, never Model/CURRENT.
    guarded(env, 0, |_| Ok(VIEW_FRAME.begin()))
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeEndFrameWait(
    env: JNIEnv,
    _: JClass,
    ticket: jlong,
) {
    guarded(env, (), |_| {
        VIEW_FRAME.end(Some(ticket));
        Ok(())
    });
}

fn await_frame(app: &Shared, sid: jlong, id: jlong, ticket: jlong) -> Option<video::Frame> {
    // Use one absolute deadline even for false/missed signals. The Java
    // watchdog still expires a shown frame after five seconds without updates.
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        let revision = VIEW_FRAME.revision(ticket)?;
        let frame = {
            let mut m = app.lock().unwrap();
            if !sharing(&m, sid, id, "view", "sending") {
                return None;
            }
            VIEW_FRAME.pop(ticket, &mut m.frame)?
        };
        if frame.is_some() {
            return frame;
        }
        if !VIEW_FRAME.wait_after(ticket, revision, deadline) {
            return None;
        }
    }
    None
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeAwaitFrame(
    env: JNIEnv,
    _: JClass,
    sid: jlong,
    id: jlong,
    ticket: jlong,
) -> jbyteArray {
    guarded(env, std::ptr::null_mut(), |env| {
        let Some(app) = current() else {
            return Ok(std::ptr::null_mut());
        };
        let Some(f) = await_frame(&app, sid, id, ticket) else {
            return Ok(std::ptr::null_mut());
        };
        let [x_hi, x_lo] = f.x.to_be_bytes();
        let [y_hi, y_lo] = f.y.to_be_bytes();
        let cursor = [x_hi as i8, x_lo as i8, y_hi as i8, y_lo as i8];
        let data = env.new_byte_array(jint::try_from(4 + f.jpeg.len())?)?;
        env.set_byte_array_region(&data, 0, &cursor)?;
        // JNI jbyte is i8. u8 and i8 have the same representation and
        // alignment and every bit pattern is valid; JNI copies the bytes.
        let jpeg = unsafe { std::slice::from_raw_parts(f.jpeg.as_ptr().cast(), f.jpeg.len()) };
        if !jpeg.is_empty() {
            env.set_byte_array_region(&data, 4, jpeg)?;
        }
        Ok(data.into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeHostFrame(
    env: JNIEnv,
    _: JClass,
    sid: jlong,
    id: jlong,
    bytes: JByteArray,
    length: jint,
) -> jboolean {
    guarded(env, JNI_FALSE, |env| {
        let Some(app) = current() else {
            return Ok(JNI_FALSE);
        };
        if !(5..=409600).contains(&length) || length > env.get_array_length(&bytes)? {
            return Ok(JNI_FALSE);
        }
        let mut jpeg = vec![0u8; usize::try_from(length)?];
        // Same layout and lifetime as above; copy only the initialized JPEG
        // prefix, not the reusable Java output buffer's whole capacity.
        let used = unsafe { std::slice::from_raw_parts_mut(jpeg.as_mut_ptr().cast(), jpeg.len()) };
        env.get_byte_array_region(&bytes, 0, used)?;
        if !jpeg.starts_with(&[255, 216, 255]) || !jpeg.ends_with(&[255, 217]) {
            return Ok(JNI_FALSE);
        }
        let mut m = app.lock().unwrap();
        if !sharing(&m, sid, id, "phone", "receiving") {
            return Ok(JNI_FALSE);
        }
        m.frame = Some(video::Frame { jpeg, x: 0, y: 0 });
        Ok(1)
    })
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeHostPhase(
    env: JNIEnv,
    _: JClass,
    sid: jlong,
    id: jlong,
    offer: jboolean,
) -> jboolean {
    guarded(env, JNI_FALSE, |_| {
        Ok(current().is_some_and(|app| {
            sharing(
                &app.lock().unwrap(),
                sid,
                id,
                "phone",
                if offer == 0 { "receiving" } else { "offer" },
            )
        }) as jboolean)
    })
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeHostInterval(
    env: JNIEnv,
    _: JClass,
    sid: jlong,
    id: jlong,
) -> jint {
    let fallback = video::phone_interval_ms(false, video::FrameRate::AUTO);
    guarded(env, fallback, |_| {
        let interval = current().map_or(fallback, |app| {
            let m = app.lock().unwrap();
            if sharing(&m, sid, id, "phone", "receiving") {
                video::phone_interval_ms(m.link.quick_video(), m.link.extra.view.frame_rate)
            } else {
                fallback
            }
        });
        Ok(interval)
    })
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeHostInput(
    env: JNIEnv,
    _: JClass,
    sid: jlong,
    id: jlong,
) -> jstring {
    guarded(env, std::ptr::null_mut(), |env| {
        let mut s = String::new();
        if let Some(app) = current() {
            let mut m = app.lock().unwrap();
            if sharing(&m, sid, id, "phone", "receiving")
                && m.sharing.as_ref().is_some_and(|k| k.touch)
            {
                if let Some((_, gesture)) = m
                    .gesture
                    .take()
                    .filter(|(t, _)| t.elapsed().as_millis() < 300)
                {
                    s = serde_json::to_string(&gesture)?;
                }
            }
        }
        Ok(env.new_string(s)?.into_raw())
    })
}

// Do not unwind across JNI or clobber an exception already raised by ART.
fn guarded<T>(mut env: JNIEnv<'_>, fallback: T, f: impl FnOnce(&mut JNIEnv<'_>) -> Result<T>) -> T {
    match catch_unwind(AssertUnwindSafe(|| f(&mut env))) {
        Ok(Ok(value)) => value,
        _ => {
            if !env.exception_check().unwrap_or(true) {
                let _ = env.throw_new(
                    "java/lang/IllegalStateException",
                    "Linkloom native operation failed",
                );
            }
            fallback
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeInit(
    env: JNIEnv,
    _: JClass,
    name: JString,
    receive: JString,
    private_files: JString,
) {
    guarded(env, (), |env| {
        let name: String = env.get_string(&name)?.into();
        let path: String = env.get_string(&receive)?.into();
        let private: String = env.get_string(&private_files)?.into();
        if let Err(problem) = init(
            name,
            PathBuf::from(path),
            PathBuf::from(private),
        ) {
            // init returns fixed diagnostics only. Do not publish paths,
            // raw action data or arbitrary JNI errors to the Activity.
            env.throw_new("java/lang/IllegalStateException", problem.to_string())?;
        }
        Ok(())
    })
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeEditBook(
    env: JNIEnv,
    _: JClass,
    json: JString,
) -> jstring {
    guarded(env, std::ptr::null_mut(), |env| {
        let raw: String = env.get_string(&json)?.into();
        ensure!(raw.len() <= 4096, "设备簿请求过大");
        let edit: BookEdit = serde_json::from_str(&raw)?;
        let app = current().context("连接服务未启动")?;
        let payload = edit_book(&app, edit)?;
        Ok(env.new_string(serde_json::to_string(&payload)?)?.into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeSnapshot(
    env: JNIEnv,
    _: JClass,
) -> jstring {
    guarded(env, std::ptr::null_mut(), |env| {
        let state = match current() {
            Some(app) => serde_json::to_string(&*app.lock().unwrap())?,
            None => "{}".to_owned(),
        };
        Ok(env.new_string(state)?.into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeAction(
    env: JNIEnv,
    _: JClass,
    json: JString,
) {
    guarded(env, (), |env| {
        let raw: String = env.get_string(&json)?.into();
        ensure!(raw.len() <= 128 * 1024, "请求过大");
        let a: Action = serde_json::from_str(&raw)?;
        let app = current().context("连接服务未启动")?;
        let staging = a.op == "stage";
        if let Err(e) = dispatch(&app, a) {
            app.lock().unwrap().note(e.to_string());
            if staging {
                return Err(e);
            } // Service reclaims the rejected SAF batch.
        }
        Ok(())
    })
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_BridgeService_nativeStop(env: JNIEnv, _: JClass) {
    guarded(env, (), |_| {
        stop();
        Ok(())
    })
}

static ANDROID_UPDATE: Mutex<Option<update::Candidate>> = Mutex::new(None);

#[no_mangle]
pub extern "system" fn Java_app_linkloom_AppUpdate_nativeCheck(env: JNIEnv, _: JClass) -> jstring {
    guarded(env, std::ptr::null_mut(), |env| {
        let next = update::check()?;
        let report = serde_json::json!({
            "current": update::VERSION.trim(),
            "next": &next,
        });
        *ANDROID_UPDATE.lock().unwrap() = next;
        Ok(env.new_string(report.to_string())?.into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_app_linkloom_AppUpdate_nativeDownload(
    env: JNIEnv, _: JClass, path: JString,
) -> jboolean {
    guarded(env, JNI_FALSE, |env| {
        let next = ANDROID_UPDATE.lock().unwrap().clone().context("请先检查更新")?;
        let path: String = env.get_string(&path)?.into();
        let path = PathBuf::from(path);
        ensure!(path.is_absolute() && path.ends_with("app.linkloom/cache/aislope-update.apk"), "更新目录无效");
        update::download(&next,&path)?;
        Ok(jni::sys::JNI_TRUE)
    })
}
