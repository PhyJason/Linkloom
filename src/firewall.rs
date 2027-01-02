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
    task(app, None, None, None)
}

pub fn change(app: &Shared, enable: bool) -> Result<()> {
    task(app, Some(enable), None, None)
}

pub fn trust_and_repair(app: &Shared, index: u32, fingerprint: String) -> Result<()> {
    task(app, Some(true), Some((index, fingerprint)), None)
}

pub fn one_click(app: &Shared, target: Option<crate::session::Target>) -> Result<()> {
    task(app, None, None, Some(target))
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

fn task(
    app: &Shared, change: Option<bool>, trust: Option<(u32, String)>,
    one_click: Option<Option<crate::session::Target>>,
) -> Result<()> {
    let mut m = app.lock().unwrap();
    ensure!(
        !m.stopped && !m.mini && m.link.phase.is_empty() && m.sharing.is_none(),
        "请先断开设备，再调整防火墙"
    );
    ensure!(!m.net_busy, "请等待本次防火墙操作结束");
    if let Some((index, fingerprint)) = trust.as_ref() {
        ensure!(m.config.visible, "请先开启局域网可见");
        ensure!(
            m.net_candidates.iter().any(|net| net.index == *index && net.fingerprint == *fingerprint),
            "所选网络已变化，请重新运行诊断并核对网络"
        );
    }
    if one_click.is_some() {
        if !m.config.visible {
            let mut config = m.config.clone();
            config.visible = true;
            config.save()?;
            m.config = config;
        }
        m.network_epoch = m.network_epoch.wrapping_add(1);
    }
    let repair = one_click.is_some();
    m.net_busy = true;
    m.net_report.clear();
    m.net_candidates.clear();
    let app = app.clone();
    thread::Builder::new()
        .name("firewall".into())
        .spawn(move || {
            let target = trust.as_ref().map(|(index, fingerprint)| (*index, fingerprint.as_str()));
            let result = if repair {
                let scan = inspect().unwrap_or_default();
                let has = |key: &str| scan.lines().any(|s| s.trim() == key);
                if scan.lines().any(|line| line.starts_with("port-owner ")) {
                    Some(Err(anyhow::anyhow!("端口被其他进程占用，添加防火墙规则无法释放端口")))
                } else if has("private") && has("tcp") && has("udp") {
                    Some(Ok("已刷新网卡、重绑监听并重新广播；本机专用网络已有 TCP/UDP 放行，无需重复修改".into()))
                } else {
                    Some(run(true, None).map(|msg| format!("已刷新网卡、重绑监听并重新广播；{msg}")))
                }
            } else {
                change.map(|enable| run(enable, target))
            };
            let rescan = (change == Some(true) || repair) && matches!(result, Some(Ok(_)));
            let scan = if result.is_none() || rescan || trust.is_some() || repair {
                Some(inspect().unwrap_or_default())
            } else {
                None
            };
            let mut m = app.lock().unwrap();
            m.net_busy = false;
            if let Some(data) = scan {
                m.net_report = report(&m, &data);
                m.net_candidates = candidates(&m, &data);
                if rescan {
                    let message = result.and_then(Result::ok).unwrap_or_default();
                    m.net_report.insert_str(0, &format!("{message}。以下是本机复查，尚未验证对端连接。\n"));
                    m.note("本机修复已完成；若仍找不到，请在对端也运行修复，或用对端 IPv4 直连");
                } else if let Some(Err(error)) = result {
                    let message = error.to_string();
                    m.net_report.insert_str(0, &format!("{message}\n"));
                    m.note(message);
                } else {
                    m.note("本机诊断已完成，可在「连接修复」查看结果");
                }
            } else if let Some(message) = result {
                let message = message.unwrap_or_else(|e| e.to_string());
                m.net_report = message.clone();
                m.note(message);
            }
            drop(m);
            if rescan {
                if let Some(Some(target)) = one_click {
                    if let Err(e) = crate::session::connect(&app, target) {
                        app.lock().unwrap().note(format!("本机已复查，无法重试连接：{e}"));
                    }
                }
            }
        })
        .inspect_err(|_| m.net_busy = false)?;
    m.note(if repair {
        "正在刷新网卡和监听；缺少本机专用网络规则时会请求管理员确认"
    } else if change.is_some() {
        "请确认 Windows PowerShell 的管理员授权，等待系统返回结果"
    } else {
        "正在检查本机端口与防火墙策略，不更改设置"
    });
    Ok(())
}

// No remote probing, rule edits, elevation or export of system identifiers.
// Output is deliberately restricted to a small vocabulary of status tokens.
const INSPECT: &str = include_str!("network_status.ps1");
const NETWORK_IDENTITY: &str = include_str!("network_identity.ps1");
fn inspect() -> Result<String> {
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
        loop {
            if child.try_wait()?.is_some() { break; }
            if start.elapsed() > Duration::from_secs(15) {
                let _ = child.kill();
                let _ = child.wait();
                bail!("系统策略查询超时")
            }
            thread::sleep(Duration::from_millis(80));
        }
        let bytes = reader.join().map_err(|_| anyhow::anyhow!("诊断读取中断"))??;
        Ok(String::from_utf8(bytes)?)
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
            lines.push("若双方都在同一个可信专用网络，可尝试「一键修复」补充本机入站规则");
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
$local = @(Get-NetFirewallRule -PolicyStore PersistentStore | Where-Object { $_.Name.StartsWith($prefix) })
$create = @()
$remove = @()
foreach ($proto in 'TCP','UDP') {
    $r = @($local | Where-Object { $_.Name -eq ($prefix + $proto) })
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
        _ => "系统防火墙操作失败，请确认管理员权限和系统策略",
    };
    ensure!(code == 0, "{message}");
    Ok(message.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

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
