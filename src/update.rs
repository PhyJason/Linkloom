//! Read-only GitHub discovery and verified, size-bounded artifact downloads.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Write}, path::Path, time::Duration};
use ureq::{http::Response, Agent, Body};
use url::Url;

pub const VERSION: &str = include_str!("../release-version.txt");
const GITHUB: &str = "https://github.com/PhyJason/Linkloom";
const API: &str = "https://api.github.com/repos/PhyJason/Linkloom/releases?per_page=30";
const ASSETS: &str = "https://api.github.com/repos/PhyJason/Linkloom/releases/assets";
const MAX_META: u64 = 2 * 1024 * 1024;
const MAX_ARTIFACT: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version(u32, u32, u32, OptionOrder);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OptionOrder {
    Preview(u32),
    Stable,
}

impl Version {
    fn parse(tag: &str) -> Option<Self> {
        let tag = tag.strip_prefix('v').unwrap_or(tag);
        let (base, preview) = tag.split_once("-remote-preview.")
            .or_else(|| tag.split_once("-preview."))
            .map_or((tag, None), |(v,p)| (v, Some(p)));
        let number = |s: &str| {
            if s.len() > 9 || s.is_empty() || (s.starts_with('0') && s.len() > 1)
                || !s.bytes().all(|b| b.is_ascii_digit()) { return None; }
            s.parse::<u32>().ok()
        };
        let mut parts = base.split('.');
        let (a,b,c) = (number(parts.next()?)?, number(parts.next()?)?, number(parts.next()?)?);
        if parts.next().is_some() { return None; }
        let channel = match preview {
            Some(p) => OptionOrder::Preview(number(p)?),
            None => OptionOrder::Stable,
        };
        Some(Self(a,b,c,channel))
    }
    fn display(self) -> String {
        let Self(a,b,c,channel) = self;
        let stable = format!("{a}.{b}.{c}");
        match channel {
            OptionOrder::Stable => stable,
            OptionOrder::Preview(p) => format!("{stable}-preview.{p}"),
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    id: u64,
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

#[derive(Clone, Serialize)]
pub struct Candidate {
    pub version: String,
    #[serde(skip)]
    url: String,
    #[serde(skip)]
    asset_id: u64,
    #[serde(skip)]
    length: u64,
    #[serde(skip)]
    sha256: String,
}

fn select(releases: Vec<Release>, current: Version) -> Option<Candidate> {
    releases.into_iter().filter_map(|r| {
        if r.draft || (current.3 == OptionOrder::Stable && r.prerelease) { return None; }
        let target = Version::parse(&r.tag_name)?;
        if target <= current || r.prerelease != matches!(target.3, OptionOrder::Preview(_)) { return None; }
        let version = target.display();
        // Refuse old portable builds, installers for other projects or an optional
        // single-ABI APK. All supported Android ABIs use the universal package.
        let assets = if cfg!(target_os = "android") {
            vec![format!("Linkloom-Android-{version}.apk")]
        } else {
            vec![format!("Linkloom-Setup-{version}-x64.exe"), format!("AISlope-Setup-{version}-x64.exe")]
        };
        let candidate = assets.iter().find_map(|name| {
            let url = format!("{GITHUB}/releases/download/{}/{name}", r.tag_name);
            let found = r.assets.iter().find(|a| &a.name == name && a.state == "uploaded"
                && a.id != 0 && (1..=MAX_ARTIFACT).contains(&a.size) && a.browser_download_url == url)?;
            let digest = found.digest.as_deref()?.strip_prefix("sha256:")?.to_ascii_lowercase();
            if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
            Some(Candidate { version: version.clone(), url, asset_id: found.id, length: found.size, sha256: digest })
        })?;
        Some((target, candidate))
    }).max_by_key(|p|p.0).map(|p|p.1)
}

fn agent(timeout: Duration) -> Agent {
    #[allow(deprecated)] // Match the ring provider used by the Android account client.
    let provider = rustls::crypto::ring::default_provider();
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(provider))
        .build();
    Agent::config_builder().tls_config(tls).https_only(true).max_redirects(0)
        .max_redirects_will_error(false).http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(6))).timeout_global(Some(timeout))
        .user_agent(format!("Linkloom/{}", VERSION.trim())).build().into()
}

pub fn check() -> Result<Option<Candidate>> {
    let current = Version::parse(VERSION.trim()).context("本机版本号无效")?;
    let response = agent(Duration::from_secs(14)).get(API)
        .header("accept", "application/vnd.github+json").call().context("无法连接 GitHub")?;
    ensure!(response.status().is_success(), "GitHub 暂时无法检查更新");
    let mut bytes = Vec::new();
    response.into_body().into_reader().take(MAX_META + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_META, "GitHub 更新列表超出大小限制");
    Ok(select(serde_json::from_slice(&bytes).context("无法读取 GitHub 更新列表")?, current))
}

fn download_host(url: &Url) -> bool {
    url.scheme() == "https" && url.port_or_known_default() == Some(443)
        && url.username().is_empty() && url.password().is_none() && url.fragment().is_none()
        && matches!(url.host_str(), Some("api.github.com" | "github.com" | "release-assets.githubusercontent.com"
            | "objects.githubusercontent.com" | "github-releases.githubusercontent.com"))
}

fn response(url: &str) -> Result<Response<Body>> {
    let agent = agent(Duration::from_secs(180));
    let mut url = Url::parse(url)?;
    for _ in 0..4 {
        ensure!(download_host(&url), "更新下载跳转到了不受信任的地址");
        let response = agent.get(url.as_str()).header("accept", "application/octet-stream")
            .call().context("无法从 GitHub 下载安装包")?;
        match response.status().as_u16() {
            200 => return Ok(response),
            301 | 302 | 303 | 307 | 308 => {
                let location = response.headers().get("location").context("缺少更新下载地址")?;
                url = url.join(location.to_str()?)?;
            }
            _ => bail!("GitHub 安装包暂不可下载"),
        }
    }
    bail!("更新下载跳转次数过多")
}

fn write_verified(mut body: impl Read, mut out: impl Write, c: &Candidate) -> Result<()> {
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut buf = [0u8; 32768];
    loop {
        let n = body.read(&mut buf)?;
        if n == 0 { break; }
        total += n as u64;
        ensure!(total <= c.length, "安装包长度与 GitHub 不符");
        hash.update(&buf[..n]);
        out.write_all(&buf[..n])?;
    }
    ensure!(total == c.length && format!("{:x}",hash.finalize()) == c.sha256,
        "安装包 SHA-256 校验失败，没有启动安装");
    Ok(())
}

pub fn download(c: &Candidate, path: &Path) -> Result<()> {
    let parent = path.parent().context("更新目录无效")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    // The public asset API can serve the binary directly, including when
    // the web download's CDN route is unavailable on the current network.
    let response = response(&format!("{ASSETS}/{}", c.asset_id))
        .and_then(|r| {
            // Some intermediaries return the asset JSON instead of its file.
            let is_json = r.headers().get("content-type").and_then(|x| x.to_str().ok())
                .is_some_and(|t| t.starts_with("application/json") || t.starts_with("application/vnd.github"));
            ensure!(!is_json, "GitHub 尚未返回安装包");
            Ok(r)
        }).or_else(|_| response(&c.url))?;
    write_verified(response.into_body().into_reader(), &mut temp, c)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

#[cfg(windows)]
#[derive(Serialize)]
pub struct State {
    pub current: &'static str,
    pub next: Option<Candidate>,
    pub busy: bool,
    pub status: &'static str,
}

#[cfg(windows)]
impl Default for State {
    fn default() -> Self {
        Self { current: VERSION.trim(), next: None, busy: false, status: "" }
    }
}

#[cfg(windows)]
pub fn check_background(app: &crate::model::Shared) {
    {
        let mut m = app.lock().unwrap();
        if m.update.busy { return; }
        m.update.busy = true;
        m.update.status = "正在检查 GitHub…";
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let result = check();
        let mut m = app.lock().unwrap();
        m.update.busy = false;
        match result {
            Ok(next) => {
                m.update.status = if next.is_some() { "有新版本" } else { "暂无可安装的新版本" };
                m.update.next = next;
            }
            Err(_) => m.update.status = "暂时无法检查更新，请确认能访问 GitHub 后重试",
        }
    });
}

#[cfg(windows)]
pub fn installed() -> bool {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
    use windows_sys::Win32::{Foundation::ERROR_SUCCESS, System::Registry::*};
    let key: Vec<_> = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Linkloom".encode_utf16().chain([0]).collect();
    let name: Vec<_> = "InstallLocation".encode_utf16().chain([0]).collect();
    let mut path = vec![0u16; 32768];
    let mut size = (path.len()*2) as u32;
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER,key.as_ptr(),name.as_ptr(),
        RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,null_mut(),path.as_mut_ptr().cast(),&mut size) };
    if result != ERROR_SUCCESS || size < 4 { return false; }
    let install_dir = OsString::from_wide(&path[..size as usize / 2 - 1]);
    let installed = Path::new(&install_dir).join("linkloom.exe").canonicalize();
    let running = std::env::current_exe().and_then(|p|p.canonicalize());
    matches!((installed,running),(Ok(a),Ok(b)) if a==b)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str, name: &str, declared_url: Option<String>) -> Release {
        Release {
            tag_name: tag.into(), draft: false, prerelease: tag.contains("-preview."),
            assets: vec![Asset { id: 12, name: name.into(), state: "uploaded".into(), size: 100,
                digest: Some(format!("sha256:{}", "b".repeat(64))),
                browser_download_url: declared_url.unwrap_or_else(|| format!("{GITHUB}/releases/download/{tag}/{name}")),
            }],
        }
    }

    #[test]
    fn previews_compare_numerically_keep_stable_clients_on_stable_and_ignore_portables() {
        let releases = || vec![
            release("v0.7.0-remote-preview.9", "AISlope-Setup-0.7.0-preview.9-x64.exe", None),
            release("v0.7.0-remote-preview.12", "AISlope-Setup-0.7.0-preview.12-x64.exe", None),
            release("v0.7.1-remote-preview.13", "AISlope-Preview-13-x64.exe", None),
        ];
        let current = Version::parse("0.7.0-preview.10").unwrap();
        assert_eq!(select(releases(),current).unwrap().version, "0.7.0-preview.12");
        assert!(select(releases(),Version::parse("0.6.9").unwrap()).is_none());
        let stable = release("v0.7.0", "AISlope-Setup-0.7.0-x64.exe", None);
        assert_eq!(select(vec![stable],current).unwrap().version,"0.7.0");
        assert!(Version::parse("v0.07.0-remote-preview.12").is_none());
        assert!(Version::parse("0.7.0-preview.+12").is_none());
    }

    #[test]
    fn prefers_new_installer_name_and_accepts_legacy_bridge() {
        let tag = "v0.7.0-remote-preview.16";
        let legacy = "AISlope-Setup-0.7.0-preview.16-x64.exe";
        let renamed = "Linkloom-Setup-0.7.0-preview.16-x64.exe";
        let current = Version::parse("0.7.0-preview.15").unwrap();
        let mut dual = release(tag, legacy, None);
        dual.assets.extend(release(tag, renamed, None).assets);
        assert!(select(vec![dual], current).unwrap().url.ends_with(renamed));
        assert!(select(vec![release(tag, legacy, None)], current).unwrap().url.ends_with(legacy));
    }

    #[test]
    fn reject_wrong_repository_draft_missing_digest_and_non_github_redirects() {
        let current = Version::parse("0.7.0-preview.11").unwrap();
        let fixture = || release("v0.7.0-remote-preview.12", "AISlope-Setup-0.7.0-preview.12-x64.exe", None);
        let mut wrong = fixture();
        wrong.assets[0].browser_download_url = "https://github.com/other/repo/file.exe".into();
        let mut draft = fixture();
        draft.draft = true;
        let mut unsigned_meta = fixture();
        unsigned_meta.assets[0].digest = None;
        assert!(select(vec![wrong,draft,unsigned_meta],current).is_none());
        assert!(download_host(&Url::parse("https://release-assets.githubusercontent.com/signed?x=a").unwrap()));
        for url in ["http://github.com/file", "https://github.com:700/file",
            "https://evil.example/github.com/file", "https://github.com@evil.example/file"] {
            assert!(!download_host(&Url::parse(url).unwrap()));
        }
    }

    #[test]
    #[ignore = "contacts the public GitHub Release and downloads only its checksum text"]
    fn github_transport_and_checksum_smoke() -> Result<()> {
        let response = agent(Duration::from_secs(18)).get(API).call()?;
        ensure!(response.status().is_success(), "release API unavailable");
        let mut data = Vec::new();
        response.into_body().into_reader().take(MAX_META).read_to_end(&mut data)?;
        let releases: Vec<Release> = serde_json::from_slice(&data)?;
        let found = releases.into_iter().find(|r| r.tag_name == "v0.7.0-remote-preview.10")
            .and_then(|r| r.assets.into_iter().find(|a| a.name == "SHA256SUMS-AISlope-preview.10.txt"))
            .context("published fixture is missing")?;
        let expected = Candidate { version: "0.7.0-preview.10".into(), url: found.browser_download_url,
            asset_id: found.id, length: found.size, sha256: found.digest.context("missing digest")?.trim_start_matches("sha256:").into() };
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("sums.txt");
        download(&expected,&path)?;
        assert!(fs::read_to_string(path)?.contains("AISlope-Preview-10-x64.exe"));
        Ok(())
    }

    #[test]
    fn verify_digest_and_exact_size_before_replacement() {
        let data = b"verified fixture";
        let c = Candidate { version: String::new(),url: String::new(),asset_id: 12,length: data.len() as u64,sha256:format!("{:x}",Sha256::digest(data)) };
        let mut sink = Vec::new();
        write_verified(data.as_slice(),&mut sink,&c).unwrap();
        assert_eq!(data,&sink[..]);
        for bad in [b"short".as_slice(), b"modified bytes!!", b"too long payload here"] {
            assert!(write_verified(bad,Vec::new(),&c).is_err());
        }
    }
}
