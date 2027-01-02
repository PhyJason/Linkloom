//! User-confirmed, reversible exception for this executable on a private LAN.
//! Only the fixed NetSecurity task receives elevation, not the network client.
use crate::model::Shared;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    mem::size_of,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0},
        Storage::FileSystem::GetDriveTypeW,
        System::{
            SystemInformation::GetSystemDirectoryW,
            Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
            WindowsProgramming::DRIVE_FIXED,
        },
        UI::{
            Shell::{
                ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
            },
            WindowsAndMessaging::SW_HIDE,
        },
    },
};

pub fn diagnose(app: &Shared) -> Result<()> {
    task(app, None, None)
}

pub fn change(app: &Shared, enable: bool) -> Result<()> {
    task(app, Some(enable), None)
}

pub fn trust_and_repair(app: &Shared, index: u32, fingerprint: String) -> Result<()> {
    task(app, Some(true), Some((index, fingerprint)))
}

const QUICK_LIMIT: Duration = Duration::from_millis(1200);

fn refresh_received(applied: u64, requested: u64) -> bool {
    applied == requested
}

pub fn one_click(app: &Shared, target: Option<crate::session::Target>) -> Result<()> {
    let mut m = app.lock().unwrap();
    ensure!(!m.stopped && !m.mini && m.link.phase.is_empty() && m.sharing.is_none(),
        "请先断开设备，再刷新连接");
    ensure!(!m.net_busy, "网络操作正在进行");
    if !m.config.visible {
        let mut config = m.config.clone();
        config.visible = true;
        config.save()?;
        m.config = config;
    }
    m.network_epoch = m.network_epoch.wrapping_add(1);
    let epoch = m.network_epoch;
    m.net_busy = true;
    m.net_report = "正在刷新网卡和局域网广播…".into();
    let app = app.clone();
    thread::Builder::new().name("lan-refresh".into()).spawn(move || {
        let start = Instant::now();
        let (seen, local_ready) = loop {
            let mut m = app.lock().unwrap();
            let seen = refresh_received(m.network_applied, epoch);
            if seen || m.stopped || start.elapsed() >= QUICK_LIMIT {
                m.net_busy = false;
                let (message, ready) = if !seen {
                    ("尚未收到本机刷新结果，后台会继续刷新。", false)
                } else if !m.listening.0 || !m.listening.1 {
                    ("TCP 或 UDP 47830 未能监听。请退出旧版重复实例，或点「详细检测」看占用者。", false)
                } else if m.nics.is_empty() {
                    ("监听已就绪，但没有可用内网 IPv4。请检查 Wi‑Fi 或网线。", false)
                } else if !m.discovery_error.is_empty() {
                    ("监听已就绪，广播发送有异常；也可用对端 IPv4 直连。", true)
                } else {
                    ("监听已就绪，已刷新网卡并重新广播。尚未验证对端网络。", true)
                };
                m.net_report = format!("{message}（本机刷新 {} ms）\n没有修改防火墙；需要放行时点「修复防火墙」。",
                    start.elapsed().as_millis());
                m.note(message);
                break (seen, ready);
            }
            drop(m);
            thread::sleep(Duration::from_millis(25));
        };
        if seen && local_ready {
            if let Some(target) = target {
                if let Err(e) = crate::session::connect(&app,target) {
                    app.lock().unwrap().note(format!("本机已刷新，重试未能发起：{e}"));
                }
            }
        }
    }).inspect_err(|_|m.net_busy=false)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkCandidate {
    index: u32,
    name: String,
    alias: String,
    addresses: Vec<std::net::Ipv4Addr>,
    fingerprint: String,
}

fn valid_identity(index: u32, fingerprint: &str) -> bool {
    index != 0 && fingerprint.len() == 64 && fingerprint.bytes().all(|b| b.is_ascii_hexdigit())
}

fn candidates(m: &crate::model::Model, raw: &str) -> Vec<NetworkCandidate> {
    raw.lines()
        .filter_map(|line| serde_json::from_str::<NetworkCandidate>(line.strip_prefix("candidate ")?).ok())
        .filter(|n| {
            valid_identity(n.index, &n.fingerprint)
                && [&n.name, &n.alias].iter().all(|s| {
                    !s.is_empty() && s.chars().count() <= 80
                        && !s.chars().any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
                })
                && (1..=8).contains(&n.addresses.len())
                && n.addresses.iter().any(|ip| {
                    let address = ip.to_string();
                    m.nics.iter().any(|nic| {
                        nic.ip == address && matches!(nic.route.as_str(), "局域网" | "链路直连" | "USB4 / 雷电")
                    })
                })
        })
        .take(8)
        .collect()
}

fn task(app: &Shared, change: Option<bool>, trust: Option<(u32, String)>) -> Result<()> {
    let mut m = app.lock().unwrap();
    ensure!(
        !m.stopped && !m.mini && m.link.phase.is_empty() && m.sharing.is_none(),
        "请先断开设备，再操作防火墙"
    );
    ensure!(!m.net_busy, "网络操作正在进行");
    if let Some((index, fingerprint)) = trust.as_ref() {
        ensure!(m.config.visible, "请先开启局域网可见");
        ensure!(
            m.net_candidates.iter().any(|net| net.index == *index && net.fingerprint == *fingerprint),
            "所选网络已变化，请重新运行诊断并核对网络"
        );
    }
    let ports_ok = m.listening.0 && m.listening.1;
    m.net_busy = true;
    m.net_report = if change.is_some() {
        "正在等待管理员确认或 Windows 防火墙返回结果…".into()
    } else {
        "正在运行详细检测（只读）…".into()
    };
    m.net_candidates.clear();
    let app = app.clone();
    thread::Builder::new().name("firewall".into()).spawn(move || {
        if let Some(enable) = change {
            let target = trust.as_ref().map(|(index, fingerprint)| (*index, fingerprint.as_str()));
            // The elevated command verifies the active rules itself. Don't rerun
            // the slower read-only diagnostic before or after that operation.
            let result = run(enable, target);
            let mut m = app.lock().unwrap();
            m.net_busy = false;
            let message = match result {
                Ok(message) if enable => {
                    m.network_epoch = m.network_epoch.wrapping_add(1);
                    format!("{message}。规则已在系统中复核，正在重新广播；尚未验证对端。")
                }
                Ok(message) => message,
                Err(e) => e.to_string(),
            };
            m.net_report = message.clone();
            m.note(message);
        } else {
            let result = inspect(ports_ok);
            let mut m = app.lock().unwrap();
            m.net_busy = false;
            match result {
                Ok((raw, timed_out)) => {
                    m.net_report = report(&m, &raw);
                    m.net_candidates = candidates(&m, &raw);
                    if timed_out {
                        m.net_report.insert_str(0, "详细检测已到时间上限；以下为已返回的部分结果。\n");
                    }
                    m.note(if timed_out { "已显示部分诊断结果" } else { "详细检测已完成" });
                }
                Err(e) => {
                    m.net_report = format!("无法读取系统策略：{e}");
                    m.note("无法读取系统策略");
                }
            }
        }
    }).inspect_err(|_| m.net_busy = false)?;
    Ok(())
}

// No remote probing, rule edits, elevation or export of system identifiers.
// Output is deliberately restricted to a small vocabulary of status tokens.
const INSPECT: &str = include_str!("network_status.ps1");
const NETWORK_IDENTITY: &str = include_str!("network_identity.ps1");
fn inspect(ports_ok: bool) -> Result<(String, bool)> {
    if cfg!(test) {
        bail!("测试不读取真实防火墙")
    }
    let mut system = [0u16; 512];
    let len = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    ensure!(len > 0 && len < system.len(), "无法定位系统目录");
    let dir = std::path::PathBuf::from(String::from_utf16(&system[..len])?);
    let script = INSPECT.replace("@NETWORK_IDENTITY@", NETWORK_IDENTITY);
    let mut child = Command::new(dir.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .current_dir(&dir)
        .env("LINKLOOM_PROGRAM", std::env::current_exe()?)
        .env("LINKLOOM_PID", std::process::id().to_string())
        .env("LINKLOOM_PORTS_OK", if ports_ok {"1"} else {"0"})
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &script,
        ])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take().context("无法读取本机诊断结果")?;
    thread::scope(|scope| {
        use std::io::Read;
        let reader = scope.spawn(move || {
            let mut output = Vec::new();
            stdout.take(16 * 1024).read_to_end(&mut output)?;
            Ok::<_, std::io::Error>(output)
        });
        let start = Instant::now();
        let timed_out = loop {
            if child.try_wait()?.is_some() { break false; }
            if start.elapsed() >= Duration::from_secs(6) {
                let _ = child.kill();
                let _ = child.wait();
                break true;
            }
            thread::sleep(Duration::from_millis(50));
        };
        let bytes = reader.join().map_err(|_| anyhow::anyhow!("诊断读取中断"))??;
        Ok((String::from_utf8_lossy(&bytes).into_owned(), timed_out))
    })
}

fn report(m: &crate::model::Model, raw: &str) -> String {
    let has = |key: &str| raw.lines().any(|s| s.trim() == key);
    let mut lines = vec![];
    if !m.config.visible {
        lines.push("可见性已关闭 · 请先在设置中允许接收连接");
    } else {
        lines.push(if m.listening.0 {
            "TCP 47830 · 本机已监听，仍需对端能访问"
        } else {
            "TCP 47830 · 尚未监听。请关闭重复实例，稍等 3 秒后重查"
        });
        lines.push(if !m.listening.1 {
            "UDP 47830 · 未绑定，暂时无法自动发现"
        } else if m.discovery_error.is_empty() {
            "UDP 47830 · 已绑定。能发现设备不代表 TCP 连接可用"
        } else {
            "UDP 47830 · 广播异常，可以尝试手动 IP 连接"
        });
    }
    if m.nics.is_empty() {
        lines.push("未发现可用内网 IPv4。请检查 Wi-Fi、网线或虚拟网卡");
    }
    if has("private") {
        lines.push("已发现专用网络 · 一键修复只适用于专用网络");
    }
    if has("public") {
        lines.push("存在公用网络 · 专用网络放行规则在此网络不生效");
    }
    if has("domain") {
        lines.push("存在域网络 · 请向管理员确认该网络的访问权限");
    }
    if has("restricted") {
        lines.push("专用网络策略限制本地规则或入站访问，请联系管理员");
    }
    if has("outbound") {
        lines.push("专用网络默认限制出站，请向管理员核实连屿的出站授权");
    }
    if has("disabled") {
        lines.push("专用网络防火墙未启用，不会添加规则。请检查系统安全设置");
    }
    if has("deny-in") {
        lines.push("发现本程序可能冲突的入站阻止规则，单纯添加允许规则不能覆盖。请由管理员核实");
    }
    if has("deny-out") {
        lines.push("发现本程序可能冲突的出站阻止规则，请由管理员检查；入站修复对此无效");
    }
    if has("checked") {
        lines.push(match (has("tcp"), has("udp")) {
            (true, true) => "本程序 · 专用网络 TCP 和 UDP 都有候选入站允许规则",
            (true, false) => "本程序 · 未发现专用网络 UDP 允许规则，自动发现可能受限",
            (false, true) => "本程序 · 发现专用网络 UDP 允许规则，但未发现 TCP 允许规则",
            _ => "本程序 · 未发现专用网络允许规则",
        });
        if has("private")
            && !has("tcp")
            && m.config.visible
            && m.listening.0
            && !["restricted", "disabled", "deny-in", "deny-out", "outbound"]
                .iter()
                .any(|key| has(key))
        {
            lines.push("若双方都在同一个可信专用网络，可尝试「修复防火墙」补充本机入站规则");
        }
    }
    if !has("checked") || !has("profiles") {
        lines.push("部分系统策略不可读或查询超时，不能据此断定防火墙阻止");
    }
    let owners: Vec<_> = raw.lines().filter_map(|line| {
        let (pid, name) = line.strip_prefix("port-owner ")?.split_once(' ')?;
        let pid = pid.parse::<u32>().ok()?;
        if name.is_empty() || name.len() > 96 || !name.bytes().all(|b|
            b.is_ascii_alphanumeric() || b"_. ()-".contains(&b)) {return None;}
        Some(format!("{name}（PID {pid}）"))
    }).collect();
    let occupied = format!("TCP/UDP 47830 发现其他占用者：{}。若是旧版 AISlope，请从托盘退出旧版；不会自动关闭其他进程。",owners.join("、"));
    if !owners.is_empty() { lines.insert(0,&occupied); }
    lines.push(
        "以上只检查本机。请在另一台电脑也诊断；还需排除访客 Wi-Fi 隔离、地址错误或第三方安全软件。",
    );
    lines.join("\n")
}

// Never interpolate an executable path or any user/network text into a command.
// The elevated task looks up the calling PID and verifies its full path hash.
// Keep module resolution within the OS installation. Check both rules before
// touching either; on add failure roll back only this run's new rules.
const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$env:PSModulePath = $PSHOME + '\Modules'
@NETWORK_IDENTITY@
$add = $@ADD@
$interface = @INDEX@
$fingerprint = '@FINGERPRINT@'
$exe = [Diagnostics.Process]::GetProcessById(@PID@).MainModule.FileName
if ($exe.StartsWith('\\?\')) { $exe = $exe.Substring(4) }
$bytes = [Text.Encoding]::UTF8.GetBytes($exe.ToUpperInvariant())
$hash = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($bytes)).Replace('-','')
if ($hash -ne '@HASH@') { exit 10 }
$prefix = 'Linkloom.Private.v1.' + $hash + '.'
$tag = 'Linkloom LAN v1 / ' + $hash
Import-Module ($PSHOME + '\Modules\NetSecurity\NetSecurity.psd1')
if ($add) {
    Import-Module ($PSHOME + '\Modules\NetConnection\NetConnection.psd1')
    if ($interface -eq 0 -and !(Get-NetConnectionProfile | Where-Object { $_.NetworkCategory -eq 'Private' })) { exit 11 }
    $fw = Get-NetFirewallProfile -PolicyStore ActiveStore -Name Private
    if ($fw.Enabled -ne 'True' -or $fw.AllowLocalFirewallRules -eq 'False' -or $fw.AllowInboundRules -eq 'False') { exit 12 }
}
function SelectedLanProfile {
    $matches = @(Get-NetConnectionProfile -InterfaceIndex $interface)
    if ($matches.Count -ne 1 -or $matches[0].NetworkCategory -notin 'Public','Private') { throw 'Network changed' }
    $profile = $matches[0]
    $identity = Get-LanProfileIdentity $profile @(Get-NetAdapter -Physical)
    if (!$identity -or $identity.fingerprint -ne $fingerprint) { throw 'Network changed' }
    $profile
}
if ($interface -ne 0) {
    try {
        Import-Module ($PSHOME + '\Modules\NetAdapter\NetAdapter.psd1')
        Import-Module ($PSHOME + '\Modules\NetTCPIP\NetTCPIP.psd1')
        if ((SelectedLanProfile).NetworkCategory -ne 'Public') { exit 17 }
    } catch { exit 17 }
}
function Owned($rule, $proto) {
    if ($rule.Name -ne ($prefix + $proto) -or $rule.Description -ne $tag) { return $false }
    $app = $rule | Get-NetFirewallApplicationFilter
    $port = $rule | Get-NetFirewallPortFilter
    $addr = $rule | Get-NetFirewallAddressFilter
    return (
        $app.Program -eq $exe -and $rule.Profile -eq 'Private' -and
        $rule.Enabled -eq 'True' -and $rule.Action -eq 'Allow' -and
        $rule.Direction -eq 'Inbound' -and $rule.EdgeTraversalPolicy -eq 'Block' -and
        $port.Protocol -eq $proto -and ($port.LocalPort -join ',') -eq '47830' -and
        ($addr.RemoteAddress -join ',') -eq 'LocalSubnet'
    )
}
$create = @()
$remove = @()
foreach ($proto in 'TCP','UDP') {
    try {
        $r = @(Get-NetFirewallRule -PolicyStore PersistentStore -Name ($prefix + $proto))
    } catch {
        if ($_.CategoryInfo.Category -ne 'ObjectNotFound') { exit 20 }
        $r = @()
    }
    if (!$r.Count) { $create += $proto }
    elseif ($r.Count -eq 1 -and (Owned $r[0] $proto)) { $remove += $r[0] }
    else { exit 13 }
}
if (!$add) {
    try {
        foreach ($r in $remove) { $r | Remove-NetFirewallRule -Confirm:$false }
    } catch { exit 14 }
    exit 0
}
$made = @()
$trustAttempted = $false
try {
    foreach ($proto in $create) {
        $null = New-NetFirewallRule -PolicyStore PersistentStore -Name ($prefix + $proto) -DisplayName ('Linkloom LAN private ' + $proto + ' 47830') -Description $tag -Enabled True -Action Allow -Direction Inbound -Profile Private -RemoteAddress LocalSubnet -EdgeTraversalPolicy Block -Protocol $proto -LocalPort 47830 -Program $exe
        $made += $proto
    }
    foreach ($proto in 'TCP','UDP') {
        $r = Get-NetFirewallRule -PolicyStore ActiveStore -Name ($prefix + $proto)
        if (!(Owned $r $proto)) { throw 'Not active' }
    }
    if ($interface -ne 0) {
        $target = SelectedLanProfile
        if ($target.NetworkCategory -ne 'Public') { throw 'Network category changed' }
        $trustAttempted = $true
        Set-NetConnectionProfile -InputObject $target -NetworkCategory Private
        if ((SelectedLanProfile).NetworkCategory -ne 'Private') { throw 'Network profile not applied' }
    }
} catch {
    $partial = $false
    if ($trustAttempted) {
        try {
            $target = SelectedLanProfile
            if ($target.NetworkCategory -eq 'Private') {
                Set-NetConnectionProfile -InputObject $target -NetworkCategory Public
                if ((SelectedLanProfile).NetworkCategory -ne 'Public') { throw 'Network profile not restored' }
            }
        } catch { $partial = $true }
    }
    foreach ($proto in $made) {
        try {
            $r = Get-NetFirewallRule -PolicyStore PersistentStore -Name ($prefix + $proto)
            if (!(Owned $r $proto)) { throw 'Conflicting rule' }
            $r | Remove-NetFirewallRule -Confirm:$false
        } catch { $partial = $true }
    }
    if ($partial) {
        if ($interface -ne 0) { exit 18 }
        exit 15
    }
    if ($interface -ne 0) { exit 19 }
    exit 16
}
exit 0
"#;

fn parameters(path: &str, pid: u32, enable: bool, trust: Option<(u32, &str)>) -> Result<String> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let b = path.as_bytes();
    ensure!(
        b.len() > 3
            && b[0].is_ascii_alphabetic()
            && &b[1..3] == b":\\"
            && !path[3..].contains([':', '*', '?', '%', '"', '/', '\r', '\n', '\0'])
            && path.to_ascii_lowercase().ends_with(".exe"),
        "请把连屿放到本地磁盘的普通路径再试"
    );
    let hash = format!("{:X}", Sha256::digest(path.to_uppercase().as_bytes()));
    let (index, fingerprint) = trust.unwrap_or_default();
    ensure!(trust.is_none() || enable && valid_identity(index, fingerprint), "无效的网络选择");
    let script = SCRIPT
        .replace("@NETWORK_IDENTITY@", NETWORK_IDENTITY)
        .replace("@ADD@", if enable { "true" } else { "false" })
        .replace("@PID@", &pid.to_string())
        .replace("@HASH@", &hash)
        .replace("@INDEX@", &index.to_string())
        .replace("@FINGERPRINT@", fingerprint);
    Ok(format!(
        r#"-NoLogo -NoProfile -NonInteractive -Command "{script}""#
    ))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn run(enable: bool, trust: Option<(u32, &str)>) -> Result<String> {
    if cfg!(test) {
        bail!("测试禁止触发管理员权限");
    }
    let path = std::env::current_exe()?.canonicalize()?;
    let exe = path.to_str().context("程序路径不可识别")?;
    let args = wide(&parameters(exe, std::process::id(), enable, trust)?);
    let root = &exe.strip_prefix(r"\\?\").unwrap_or(exe)[..3];
    ensure!(
        unsafe { GetDriveTypeW(wide(root).as_ptr()) } == DRIVE_FIXED,
        "只允许为本地固定磁盘上的连屿配置规则"
    );
    let mut system = [0u16; 512];
    let len = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    ensure!(len > 0 && len < system.len(), "找不到 Windows 系统目录");
    let mut shell = system[..len].to_vec();
    shell.extend(wide(r"\WindowsPowerShell\v1.0\powershell.exe"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: shell.as_ptr(),
        lpDirectory: system.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SW_HIDE applies to the console only. Normal UAC approval is mandatory.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() == Some(ERROR_CANCELLED as i32) {
            bail!("已取消管理员授权，未修改规则");
        }
        bail!("无法启动系统防火墙配置：{e}");
    }
    ensure!(
        !info.hProcess.is_null(),
        "无法确认配置结果，请检查系统防火墙"
    );
    let mut code = 0;
    let ok = unsafe {
        let done = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        done
    };
    ensure!(ok, "无法确认配置结果，请检查系统防火墙");
    let message = match code {
        0 if trust.is_some() => "已将选中的网络设为专用，并配置连屿本地子网入站规则",
        0 if enable => "已配置本机专用局域网规则",
        0 => "当前连屿的专用局域网规则已撤销或不存在",
        10 => "程序路径不一致，请在固定磁盘的非链接路径运行",
        11 => "没有专用网络，未修改规则。请连接可信的专用局域网",
        12 => "专用防火墙未启用或策略不允许本地放行，未做更改",
        13 => "发现同名但内容不符的规则，未修改，请联系管理员",
        14 => "撤销未完全成功，请重试或联系管理员",
        15 => "无法完成回滚，请检查系统防火墙中的 Linkloom LAN 规则",
        16 => "规则未能生效，已回滚本次新增项。请检查策略或联系管理员",
        17 => "网络已变化或不再是公用网络，没有更改。请重新诊断并核对所选网络",
        18 => "未能确认完整回滚。请在 Windows 设置中核对该网络类别和 Linkloom LAN 规则",
        19 => "设为专用或新增规则未成功，本次更改已回滚。请核对网络或联系管理员",
        20 => "无法读取本程序的现有防火墙规则，未做更改",
        _ => "系统防火墙操作失败，请确认管理员权限和系统策略",
    };
    ensure!(code == 0, "{message}");
    Ok(message.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_refresh_waits_for_the_listener_not_a_full_diagnostic() -> Result<()> {
        use crate::model::{default_side, Config, Model};
        let app = Model::new(Config {
            name: "Test machine".into(),
            visible: true,
            dir: Default::default(),
            side: default_side(),
            encrypted: true,
            password: String::new(),
        });
        crate::lan::start_local_test(app.clone());
        let result = (|| -> Result<()> {
            for expected in 1..=2 {
                let start = Instant::now();
                one_click(&app, None)?;
                loop {
                    let m = app.lock().unwrap();
                    if !m.net_busy {
                        assert_eq!(m.network_applied, expected);
                        assert_eq!(m.listening, (true, true));
                        assert!(m.net_report.contains("本机刷新"));
                        println!("loopback listener refresh {expected}: {} ms", start.elapsed().as_millis());
                        break;
                    }
                    ensure!(start.elapsed() < Duration::from_secs(2), "listener refresh stalled");
                    drop(m);
                    thread::sleep(Duration::from_millis(10));
                }
            }
            Ok(())
        })();
        app.lock().unwrap().stopped = true;
        result
    }

    #[test]
    fn network_candidates_require_a_known_lan_address_and_safe_identity() {
        use crate::model::{Config, Model, Nic};
        let app = Model::new(Config {
            name: "Demo".into(), visible: true, dir: Default::default(), side: "left".into(), encrypted: false,
            password: crate::model::default_password(),
        });
        let mut m = app.lock().unwrap();
        m.nics = vec![
            Nic { name: "Wi-Fi".into(), ip: "192.168.7.8".into(), route: "局域网".into() },
            Nic { name: "VPN".into(), ip: "100.90.11.8".into(), route: "Tailscale".into() },
        ];
        let entry = |index, label, ip, fingerprint| {
            format!("candidate {}", serde_json::json!({
                "index": index, "name": label, "alias": "Wi-Fi", "addresses": [ip], "fingerprint": fingerprint,
            }))
        };
        let hash = "F".repeat(64);
        let raw = [
            entry(25, "家庭网络", "192.168.7.8", hash.as_str()),
            entry(26, "公网虚拟网卡", "100.90.11.8", hash.as_str()),
            entry(0, "非法编号", "192.168.7.8", hash.as_str()),
            entry(27, "控制\u{202e}符", "192.168.7.8", hash.as_str()),
            entry(28, "没有匹配", "192.168.7.39", hash.as_str()),
            entry(29, "非法摘要", "192.168.7.8", "G"),
        ].join("\n");
        let found = candidates(&m,&raw);
        assert_eq!(found.len(),1);
        assert_eq!(found[0].index,25);
        assert_eq!(found[0].name,"家庭网络");
    }

    #[test]
    fn diagnostics_distinguish_discovery_and_access_without_querying_system() {
        use crate::model::{Config, Model};
        let app = Model::new(Config {
            name: "Demo".into(),
            visible: true,
            dir: Default::default(),
            side: "left".into(),
            encrypted: false,
            password: crate::model::default_password(),
        });
        let mut m = app.lock().unwrap();
        m.listening = (false, true);
        let s = report(&m, "profiles\npublic\nprivate\nchecked\nudp\ndeny-in\n");
        for expected in [
            "尚未监听",
            "UDP 47830 · 已绑定",
            "未发现 TCP",
            "入站阻止",
            "公用网络",
        ] {
            assert!(s.contains(expected));
        }
        assert!(report(&m, "").contains("不能据此断定"));
        assert!(report(&m, "deny-out\nrestricted").contains("出站阻止"));
        assert!(!s.contains("可尝试"));
        m.listening.0 = true;
        let missing = "profiles\nprivate\nchecked\nudp\n";
        assert!(report(&m, missing).contains("可尝试"));
        for token in [
            "deny-in",
            "deny-out",
            "disabled",
            "restricted",
            "outbound",
            "tcp",
        ] {
            assert!(!report(&m, &format!("{missing}{token}")).contains("可尝试"));
        }
        assert!(!INSPECT.contains("New-Net"));
        assert!(!INSPECT.contains("Remove-Net"));
        assert!(!INSPECT.contains("Set-Net"));
        assert!(!INSPECT.contains("Test-NetConnection"));
    }

    #[test]
    fn command_never_contains_path_or_custom_code() {
        let path = r"C:\测试\O'Brien; $(something)\Linkloom.exe";
        let add = parameters(path, 42, true, None).unwrap();
        let remove = parameters(path, 42, false, None).unwrap();
        assert!(!add.contains("something"));
        assert!(!add.contains("@PID@") && !add.contains("@HASH@"));
        assert_eq!(add.matches('"').count(), 2);
        assert_eq!(add.replace("$add = $true", "$add = $false"), remove);
        assert_eq!(add, parameters(&format!(r"\\?\{path}"), 42, true, None).unwrap());
        let hex = "A".repeat(64);
        let trust = parameters(path, 42, true, Some((25, &hex))).unwrap();
        assert!(trust.contains("$interface = 25") && trust.contains(&hex));
        assert!(parameters(path, 42, true, Some((25, "'; exit 0"))).is_err());
        assert!(parameters(path, 42, false, Some((25, &hex))).is_err());
    }

    #[test]
    fn rejects_ambiguous_and_remote_paths() {
        for path in [
            r"\\server\app.exe",
            r"\\?\UNC\share\app.exe",
            r"app.exe",
            r"C:\%TEMP%\app.exe",
            r"C:\*\app.exe",
            r"C:\file:app.exe",
            "副本",
        ] {
            assert!(parameters(path, 1, true, None).is_err());
        }
    }

    #[test]
    fn narrow_exception_only() {
        let create = SCRIPT
            .lines()
            .find(|l| l.contains("New-NetFirewallRule"))
            .unwrap();
        for flag in [
            "-Program $exe",
            "-Direction Inbound",
            "-Profile Private",
            "-RemoteAddress LocalSubnet",
            "-EdgeTraversalPolicy Block",
            "-Protocol $proto",
            &format!("-LocalPort {}", crate::lan::PORT),
        ] {
            assert!(create.contains(flag));
        }
        for forbidden in [
            "Disable-Net",
            "ExecutionPolicy",
            "-Profile Public",
            "-NetworkCategory DomainAuthenticated",
        ] {
            assert!(!SCRIPT.contains(forbidden));
        }
        assert!(SCRIPT.contains("foreach ($proto in 'TCP','UDP')"));
        assert!(SCRIPT.contains("if (!(Owned $r $proto))"));
        assert!(SCRIPT.contains("Set-NetConnectionProfile -InputObject $target -NetworkCategory Private"));
        assert!(SCRIPT.contains("Set-NetConnectionProfile -InputObject $target -NetworkCategory Public"));
    }
}
