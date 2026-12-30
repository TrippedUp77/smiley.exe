//! Native HTTPS updater with shared, hourly, rate-limited release checks.
use crate::{
    control::{QUIT, host, send},
    desktop::wide,
    library::hash_file,
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    ffi::c_void,
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    process::Command,
    ptr::{null, null_mut},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
    Networking::WinHttp::*,
    System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    UI::WindowsAndMessaging::GetWindowThreadProcessId,
};

mod startup;
pub use startup::{Startup, begin};
const OWNER: &str = "TrippedUp77";
const REPO: &str = "smiley.exe";
const MAX_META: u64 = 2 * 1024 * 1024;
const MAX_INSTALLER: u64 = 128 * 1024 * 1024;
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version(u32, u32, u32, Option<u32>);
// Stable sorts higher than release candidates of the same core version.
fn version(s: &str) -> Option<Version> {
    let (core, pre) = s.split_once('-').map_or((s, None), |(a, b)| (a, Some(b)));
    fn number(s: &str) -> Option<u32> {
        if s.is_empty()
            || !s.bytes().all(|b| b.is_ascii_digit())
            || s.len() > 1 && s.starts_with('0')
        {
            return None;
        }
        s.parse().ok()
    }
    let mut fields = core.split('.');
    let a = number(fields.next()?)?;
    let b = number(fields.next()?)?;
    let c = number(fields.next()?)?;
    if fields.next().is_some() {
        return None;
    }
    let rank = match pre {
        None => Some(u32::MAX),
        Some(p) => Some(number(p.strip_prefix("rc.")?)?),
    };
    if pre.is_some() && rank == Some(u32::MAX) {
        return None;
    }
    Some(Version(a, b, c, rank))
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub size: u64,
    digest: String,
}
impl Release {
    pub fn version(&self) -> &str {
        &self.tag[1..]
    }
    fn object(&self) -> String {
        format!(
            "/{OWNER}/{REPO}/releases/download/{}/SmileySetup.exe",
            self.tag
        )
    }
}
fn select_release(bytes: &[u8], installed: &str) -> Result<Option<Release>> {
    let all: Vec<Value> =
        serde_json::from_slice(bytes).context("Invalid GitHub release response")?;
    select_items(&all, installed)
}
fn select_items(all: &[Value], installed: &str) -> Result<Option<Release>> {
    let current = version(installed).context("Unsupported installed version")?;
    let accept_rc = installed.contains('-');
    let mut best = None;
    for item in all {
        if item["draft"].as_bool() != Some(false) {
            continue;
        }
        let Some(tag) = item["tag_name"].as_str() else {
            continue;
        };
        let Some(v) = tag.strip_prefix('v').and_then(version) else {
            continue;
        };
        let is_rc = tag.contains('-');
        if item["prerelease"].as_bool() != Some(is_rc) || is_rc && !accept_rc || v <= current {
            continue;
        }
        if best.as_ref().is_none_or(|(old, _)| v > *old) {
            best = Some((v, item));
        }
    }
    let Some((_, item)) = best else {
        return Ok(None);
    };
    let tag = item["tag_name"].as_str().context("Missing tag")?.to_owned();
    let assets = item["assets"].as_array().context("Release has no assets")?;
    let mut matches = assets.iter().filter(|a| {
        a["name"].as_str() == Some("SmileySetup.exe") && a["state"].as_str() == Some("uploaded")
    });
    let asset = matches.next().context("Update has no uploaded installer")?;
    ensure!(matches.next().is_none(), "Ambiguous installer");
    let size = asset["size"].as_u64().context("Missing installer size")?;
    ensure!(
        (1..=MAX_INSTALLER).contains(&size),
        "Installer size is outside the allowed range"
    );
    let digest = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .context("Release does not provide SHA-256; download it manually from GitHub")?;
    ensure!(
        digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid installer digest"
    );
    let release = Release {
        tag,
        size,
        digest: digest.to_ascii_lowercase(),
    };
    ensure!(
        asset["browser_download_url"].as_str()
            == Some(&format!("https://github.com{}", release.object())),
        "Unexpected installer download URL"
    );
    Ok(Some(release))
}

struct Internet(*mut c_void);
impl Internet {
    fn new(h: *mut c_void) -> Result<Self> {
        if h.is_null() {
            Err(std::io::Error::last_os_error().into())
        } else {
            Ok(Self(h))
        }
    }
}
impl Drop for Internet {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn ok(b: i32) -> Result<()> {
    if b == 0 {
        Err(std::io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}
fn get(hostname: &str, object: &str, limit: u64, mut output: impl Write) -> Result<u64> {
    get_response(hostname, object, limit, &mut output, false)?.context("Missing GitHub response")
}
fn get_response(
    hostname: &str,
    object: &str,
    limit: u64,
    mut output: impl Write,
    missing_is_empty: bool,
) -> Result<Option<u64>> {
    unsafe {
        let session = Internet::new(WinHttpOpen(
            wide("Smiley-Updater/1.0").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 15000))?;
        let protocols = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        ok(WinHttpSetOption(
            session.0,
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            (&protocols as *const u32).cast(),
            4,
        ))?;
        let conn = Internet::new(WinHttpConnect(session.0, wide(hostname).as_ptr(), 443, 0))?;
        let req = Internet::new(WinHttpOpenRequest(
            conn.0,
            wide("GET").as_ptr(),
            wide(object).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let policy = if hostname == "api.github.com" {
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER
        } else {
            WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
        };
        ok(WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        ))?;
        let flags = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        ok(WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&flags as *const u32).cast(),
            4,
        ))?;
        let headers = if hostname == "api.github.com" {
            wide("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n")
        } else {
            wide("Accept: application/octet-stream\r\n")
        };
        let start = Instant::now();
        ok(WinHttpSendRequest(
            req.0,
            headers.as_ptr(),
            u32::MAX,
            null(),
            0,
            0,
            0,
        ))?;
        ok(WinHttpReceiveResponse(req.0, null_mut()))?;
        let mut status = 0u32;
        let mut len = 4u32;
        ok(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut len,
            null_mut(),
        ))?;
        if status == 404 && missing_is_empty {
            return Ok(None);
        }
        ensure!(status == 200, "GitHub returned HTTP {status}");
        let mut buf = [0u8; 32768];
        let mut total = 0;
        loop {
            ensure!(
                start.elapsed() < Duration::from_secs(120),
                "Update request timed out"
            );
            let mut count = 0;
            ok(WinHttpReadData(
                req.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut count,
            ))?;
            if count == 0 {
                break;
            }
            total += u64::from(count);
            ensure!(total <= limit, "GitHub response exceeds size limit");
            output.write_all(&buf[..count as usize])?;
        }
        Ok(Some(total))
    }
}
const CACHE_FILE: &str = "update-check.json";
const INTERVAL_SECS: u64 = 3600;
pub const INTERVAL_MS: u32 = 3_600_000;
pub const CACHE_CHANGED: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 83;

fn now_secs() -> Result<u64> {
    Ok(UNIX_EPOCH.elapsed()?.as_secs())
}
fn recent(attempt: u64, now: u64) -> bool {
    attempt <= now && now - attempt < INTERVAL_SECS
}
#[derive(Debug)]
struct Cached {
    at: u64,
    offer: Option<Release>,
}
fn parse_cache(bytes: &[u8], installed: &str) -> Option<Cached> {
    if bytes.len() > 4096 {
        return None;
    }
    let data: Value = serde_json::from_slice(bytes).ok()?;
    if data["installed"].as_str()? != installed {
        return None;
    }
    let at = data["attempted"].as_u64()?;
    let offer = if data["offer"].is_null() {
        None
    } else {
        let tag = data["offer"]["tag"].as_str()?;
        let size = data["offer"]["size"].as_u64()?;
        let digest = data["offer"]["sha256"].as_str()?;
        let v = tag.strip_prefix('v').and_then(version)?;
        if v <= version(installed)?
            || tag.contains('-') && !installed.contains('-')
            || !(1..=MAX_INSTALLER).contains(&size)
            || digest.len() != 64
            || !digest.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        Some(Release {
            tag: tag.into(),
            size,
            digest: digest.to_ascii_lowercase(),
        })
    };
    Some(Cached { at, offer })
}
fn read_cache() -> Option<Cached> {
    let path = crate::library::home().join(CACHE_FILE);
    if fs::metadata(&path).ok()?.len() > 4096 {
        return None;
    }
    parse_cache(&fs::read(path).ok()?, VERSION)
}
pub fn cached() -> Option<Release> {
    let c = read_cache()?;
    let now = now_secs().ok()?;
    if recent(c.at, now) { c.offer } else { None }
}
fn write_cache(at: u64, release: Option<&Release>) -> Result<()> {
    let offer = release.map(|r| serde_json::json!({"tag":r.tag,"size":r.size,"sha256":r.digest}));
    let json = serde_json::json!({"installed":VERSION,"attempted":at,"offer":offer});
    crate::library::save(CACHE_FILE, &serde_json::to_vec(&json)?)
}
struct CheckLock(HANDLE);
impl Drop for CheckLock {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::Threading::ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}
fn lock_check(wait: u32) -> Result<Option<CheckLock>> {
    lock_named(r"Local\Smiley.UpdateCheck.1", wait)
}
fn lock_named(name: &str, wait: u32) -> Result<Option<CheckLock>> {
    use windows_sys::Win32::{Foundation::WAIT_ABANDONED_0, System::Threading::CreateMutexW};
    let mutex = unsafe { CreateMutexW(null(), 0, wide(name).as_ptr()) };
    ensure!(!mutex.is_null(), "Cannot reserve update check");
    let r = unsafe { WaitForSingleObject(mutex, wait) };
    if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED_0 {
        Ok(Some(CheckLock(mutex)))
    } else {
        unsafe {
            CloseHandle(mutex);
        }
        Ok(None)
    }
}
fn scheduled_check(manual: bool) -> Result<Option<Release>> {
    if !manual && read_cache().is_some_and(|c| recent(c.at, now_secs().unwrap_or(0))) {
        return Ok(cached());
    }
    let Some(_lock) = lock_check(if manual { 20000 } else { 0 })? else {
        if manual {
            anyhow::bail!("An update check is already in progress. Try again shortly.");
        }
        return Ok(cached());
    };
    let now = now_secs()?;
    if !manual && read_cache().is_some_and(|c| recent(c.at, now)) {
        return Ok(cached());
    }
    // Record this attempt before networking, even if disconnected or interrupted.
    // A failed check will not cause a retry storm on reopen.
    write_cache(now, None)?;
    let offer = check_version(VERSION)?;
    write_cache(now, offer.as_ref())?;
    if !manual && let Err(e) = startup::stage(offer.as_ref()) {
        let _ = crate::library::save("update-error.txt", format!("{e:#}").as_bytes());
    }
    Ok(offer)
}
pub fn check() -> Result<Option<Release>> {
    scheduled_check(true)
}
pub fn check_silent() -> Result<Option<Release>> {
    scheduled_check(false)
}
pub fn notify_manager() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
    unsafe {
        let h = FindWindowW(crate::control::ui_name().as_ptr(), null());
        if !h.is_null() {
            PostMessageW(h, CACHE_CHANGED, 0, 0);
        }
    }
}
// Re-fetch the exact release before downloading a cached offer. A stale or
// altered cache may change the indicator but cannot authorize a different binary.
fn recheck_release(release: &Release) -> Result<()> {
    ensure!(
        release.tag.strip_prefix('v').and_then(version).is_some(),
        "Invalid release tag"
    );
    let mut bytes = Vec::new();
    get(
        "api.github.com",
        &format!("/repos/{OWNER}/{REPO}/releases/tags/{}", release.tag),
        MAX_META,
        &mut bytes,
    )?;
    let item: Value = serde_json::from_slice(&bytes)?;
    let actual = select_release(&serde_json::to_vec(&vec![item])?, "0.0.0-rc.0")?
        .context("Release is no longer available")?;
    ensure!(
        &actual == release,
        "Release metadata changed. Check for updates again."
    );
    Ok(())
}

fn check_version(installed: &str) -> Result<Option<Release>> {
    check_version_with(installed, |path, missing_is_empty| {
        let mut bytes = Vec::new();
        Ok(get_response(
            "api.github.com",
            path,
            MAX_META,
            &mut bytes,
            missing_is_empty,
        )?
        .map(|_| bytes))
    })
}
fn check_version_with(
    installed: &str,
    mut fetch: impl FnMut(&str, bool) -> Result<Option<Vec<u8>>>,
) -> Result<Option<Release>> {
    version(installed).context("Unsupported installed version")?;
    let mut items: Vec<Value> = Vec::new();
    if installed.contains('-') {
        let path = format!("/repos/{OWNER}/{REPO}/releases?per_page=30");
        items = serde_json::from_slice(&fetch(&path, false)?.context("Missing release list")?)
            .context("Invalid GitHub release response")?;
        if items.len() < 30 {
            return select_items(&items, installed);
        }
        // A full first page can hide a newer stable behind 30 backport RCs.
    }
    // GitHub's latest stable endpoint is independent of the number of RCs.
    // A repo with only prereleases legitimately returns 404; other HTTP or
    // transport failures are errors, not evidence that we are up to date.
    let path = format!("/repos/{OWNER}/{REPO}/releases/latest");
    if let Some(bytes) = fetch(&path, true)? {
        let item: Value =
            serde_json::from_slice(&bytes).context("Invalid GitHub release response")?;
        ensure!(item.is_object(), "Invalid latest stable release");
        if item["prerelease"].as_bool() == Some(false) {
            items.push(item);
        }
    }
    select_items(&items, installed)
}
pub fn installed() -> bool {
    installed_role("Smiley.exe")
}
fn installed_role(name: &str) -> bool {
    if std::env::var_os("SMILEY_HOME").is_some() {
        return false;
    }
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    let expected = PathBuf::from(local)
        .join("Programs")
        .join("Smiley")
        .join(VERSION)
        .join(name);
    std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        == expected.canonicalize().ok()
        && expected.is_file()
}
#[derive(Debug)]
pub struct Staged {
    pub release: Release,
    path: PathBuf,
}
impl Staged {
    fn verify(&self) -> Result<()> {
        let meta = fs::symlink_metadata(&self.path)?;
        ensure!(
            meta.is_file() && !meta.file_type().is_symlink() && meta.len() == self.release.size,
            "Installer file or length changed"
        );
        ensure!(
            hash_file(&self.path)?.eq_ignore_ascii_case(&self.release.digest),
            "Installer SHA-256 mismatch"
        );
        Ok(())
    }
}
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        if let Some(dir) = self.path.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}
pub fn download(release: Release) -> Result<Staged> {
    recheck_release(&release)?;
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let dir = std::env::temp_dir().join(format!("Smiley-update-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir)?;
    let mut result = Staged {
        release,
        path: dir.join("SmileySetup.partial"),
    };
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&result.path)?;
    let n = get(
        "github.com",
        &result.release.object(),
        result.release.size,
        &mut file,
    )?;
    file.sync_all()?;
    drop(file);
    ensure!(n == result.release.size, "Incomplete installer download");
    result.verify()?;
    let ready = dir.join("SmileySetup.exe");
    fs::rename(&result.path, &ready)?;
    result.path = ready;
    Ok(result)
}
struct HostWait(HANDLE);
impl Drop for HostWait {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub struct Pending {
    _guard: Startup,
    stage: Staged,
    host: Option<HostWait>,
}
impl Pending {
    pub fn prepare(stage: Staged) -> Result<Self> {
        stage.verify()?;
        let guard = Startup::reserve()?;
        let h = host();
        let handle = if h.is_null() {
            None
        } else {
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(h, &mut pid);
            }
            ensure!(pid != 0, "Cannot identify wallpaper host");
            let p = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
            ensure!(!p.is_null(), "Cannot wait for wallpaper host");
            let handle = HostWait(p);
            send(QUIT)?;
            Some(handle)
        };
        Ok(Self {
            _guard: guard,
            stage,
            host: handle,
        })
    }
    pub fn run(self) -> Result<()> {
        let result = self.finish();
        if result.is_err() {
            if self.host.is_some() && host().is_null() {
                let _ = Command::new(crate::library::binary("smiley-host"))
                    .arg("--run-this-version")
                    .spawn();
            }
            let _ = Command::new(crate::library::binary("Smiley"))
                .arg("--run-this-version")
                .spawn();
        }
        result
    }
    fn finish(&self) -> Result<()> {
        if let Some(h) = &self.host {
            ensure!(
                unsafe { WaitForSingleObject(h.0, 15000) } == WAIT_OBJECT_0,
                "Wallpaper host did not exit. No update installed."
            );
        }
        ensure!(
            host().is_null(),
            "Wallpaper host is still running. No update installed."
        );
        startup::activate(
            &crate::installation::root()?,
            VERSION,
            &self.stage.path,
            &self.stage.release,
            |folder| {
                let mut roles = vec![startup::trial_role(folder, "Smiley.exe")?];
                if self.host.is_some() {
                    roles.push(startup::trial_role(folder, "smiley-host.exe")?);
                }
                Ok(roles)
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item(v: &str, prerelease: bool, digest: &str) -> Value {
        serde_json::json!({"tag_name":v,"prerelease":prerelease,"draft":false,"assets":[{"name":"SmileySetup.exe","state":"uploaded","size":8,"digest":digest,"browser_download_url":format!("https://github.com/{OWNER}/{REPO}/releases/download/{v}/SmileySetup.exe")}]})
    }
    fn select(items: Vec<Value>, v: &str) -> Result<Option<Release>> {
        select_release(&serde_json::to_vec(&items)?, v)
    }
    fn good() -> String {
        format!("sha256:{}", "a".repeat(64))
    }
    #[test]
    fn semver_and_channels() {
        let versions = vec![
            item("v0.4.1-rc.3", true, &good()),
            item("v0.4.0", false, &good()),
            item("v0.4.1-rc.10", true, &good()),
        ];
        assert_eq!(
            select(versions.clone(), "0.4.0-rc.2").unwrap().unwrap().tag,
            "v0.4.1-rc.10"
        );
        assert_eq!(
            select(versions.clone(), "0.3.2").unwrap().unwrap().tag,
            "v0.4.0"
        );
        assert!(select(versions, "0.4.1").unwrap().is_none());
        assert!(version("01.2.3").is_none());
        assert!(version("1.2.3-rc./1").is_none());
        assert!(version("1.2.3").unwrap() > version("1.2.3-rc.99").unwrap());
    }
    #[test]
    fn rc4_selects_rc5_but_stable_does_not() {
        let list = vec![
            item("v0.4.1-rc.4", true, &good()),
            item("v0.4.1-rc.5", true, &good()),
        ];
        assert_eq!(
            select(list.clone(), "0.4.1-rc.4").unwrap().unwrap().tag,
            "v0.4.1-rc.5"
        );
        assert!(select(list.clone(), "0.4.1").unwrap().is_none());
        assert!(select(list, "0.4.1-rc.5").unwrap().is_none());
    }
    #[test]
    fn stable_is_not_hidden_by_prerelease_history() {
        let rc_page: Vec<_> = (1..=30)
            .map(|i| item(&format!("v3.0.0-rc.{i}"), true, &good()))
            .collect();
        let stable = item("v2.1.0", false, &good());
        let fetch = |path: &str, optional: bool| -> Result<Option<Vec<u8>>> {
            let value = if path.ends_with("/latest") && optional {
                stable.clone()
            } else if path.ends_with("?per_page=30") && !optional {
                Value::Array(rc_page.clone())
            } else {
                anyhow::bail!("unexpected API request: {path}")
            };
            Ok(Some(serde_json::to_vec(&value)?))
        };
        assert_eq!(
            check_version_with("2.0.0", fetch).unwrap().unwrap().tag,
            "v2.1.0"
        );
        assert_eq!(
            check_version_with("2.0.0-rc.1", fetch)
                .unwrap()
                .unwrap()
                .tag,
            "v3.0.0-rc.30"
        );
        assert!(
            check_version_with("2.0.0", |_, optional| {
                assert!(optional);
                Ok(None)
            })
            .unwrap()
            .is_none()
        );
        let backports = check_version_with("2.0.0-rc.1", |path, optional| {
            if path.ends_with("/latest") && optional {
                Ok(Some(serde_json::to_vec(&item("v4.0.0", false, &good()))?))
            } else {
                fetch(path, optional)
            }
        })
        .unwrap();
        assert_eq!(backports.unwrap().tag, "v4.0.0");
        assert!(check_version_with("2.0.0", |_, _| anyhow::bail!("HTTP 403")).is_err());
        assert!(
            check_version_with("2.0.0", |_, _| Ok(Some(serde_json::to_vec(&item(
                "v2.1.0", false, "bad"
            ))?)))
            .is_err()
        );
    }
    #[test]
    fn bad_metadata_rejected() {
        assert!(select(vec![item("v0.4.1", false, "not-a-digest")], "0.4.0").is_err());
        let mut i = item("v0.4.1", false, &good());
        i["assets"][0]["browser_download_url"] =
            Value::String("https://example.org/SmileySetup.exe".into());
        assert!(select(vec![i], "0.4.0").is_err());
        let mut i = item("v0.4.1", false, &good());
        i["assets"][0]["size"] = Value::from(MAX_INSTALLER + 1);
        assert!(select(vec![i], "0.4.0").is_err());
    }
    #[test]
    fn hourly_cache_and_release_channel() {
        let now = 10_000;
        assert!(recent(now, now));
        assert!(recent(now - 3599, now));
        assert!(!recent(now - 3600, now));
        assert!(!recent(now + 1, now));
        let body = serde_json::json!({"installed":"0.4.1-rc.2","attempted":now,"offer":{"tag":"v0.4.2","size":32,"sha256":"a".repeat(64)}});
        let bytes = serde_json::to_vec(&body).unwrap();
        let cached = parse_cache(&bytes, "0.4.1-rc.2").unwrap();
        assert_eq!(cached.at, now);
        assert_eq!(cached.offer.unwrap().tag, "v0.4.2");
        assert!(parse_cache(&bytes, "0.4.1").is_none());
        let mut bad = body.clone();
        bad["offer"]["sha256"] = Value::String("bad".into());
        assert!(parse_cache(&serde_json::to_vec(&bad).unwrap(), "0.4.1-rc.2").is_none());
        let mut bad = body;
        bad["offer"]["tag"] = Value::String("v0.4.0".into());
        assert!(parse_cache(&serde_json::to_vec(&bad).unwrap(), "0.4.1-rc.2").is_none());
        let offline = serde_json::json!({"installed":"0.4.1-rc.2","attempted":now,"offer":null});
        assert!(
            parse_cache(&serde_json::to_vec(&offline).unwrap(), "0.4.1-rc.2")
                .unwrap()
                .offer
                .is_none()
        );
    }
    #[test]
    fn staged_checksum() {
        let dir = std::env::temp_dir().join(format!(
            "Smiley-update-test-{}-{}",
            std::process::id(),
            UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("SmileySetup.exe");
        fs::write(&path, b"test").unwrap();
        let stage = Staged {
            release: Release {
                tag: "v0.4.1".into(),
                size: 4,
                digest: hash_file(&path).unwrap(),
            },
            path: path.clone(),
        };
        assert!(stage.verify().is_ok());
        fs::write(&path, b"fake").unwrap();
        assert!(stage.verify().is_err());
        drop(stage);
        assert!(!dir.exists());
    }
    #[test]
    #[ignore]
    fn live_github_download_no_execution() {
        let release = check_version("0.4.0-rc.1").unwrap().expect("published RC2");
        let staged = download(release).unwrap();
        staged.verify().unwrap();
    }
}
