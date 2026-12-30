//! 앱 안에서 새 판으로 바꾸기 (2026-12-30 「앱 켜놓으면 배너뜨면서 업데이트 하라고 뜨던데 그거 어케 하는거임?」 → 캔버스 「업데이트 배너 (12-30)」 시안 1
//! 「다 다운로드 받으면 알아서 껐다 켜지도록」). 저장소 맨 위 `install.sh`가 하던 일을 앱 안에서 한다:
//! 1. 확인 `check`: GitHub의 `releases/latest`가 넘겨주는 주소 끝의 태그(`skein-v0.15.0`)만 본다. API가 아니라서 시간당 60번 한도가 없다.
//! 2. 받기 `fetch`: 이 맥의 칩에 맞는 zip을 `<앱 데이터 폴더>/update/`에 받아 풀고, 지금 앱과 같은 이름 + 우리 인증서(`CERT`)로 서명한 것인지 본다.
//!    curl로 받아서 macOS 격리 표시가 붙지 않는다 (브라우저로 받은 dmg처럼 「확인할 수 없음」 창이 뜨지 않는다).
//! 3. 바꾸기 `restart`: 지금 앱을 옆으로 치우고 새 앱을 그 자리에 놓는다 (이름만 바꾸는 것이라 순간이고, 못 놓으면 되돌린다).
//!    그다음 앱이 꺼지기를 기다렸다가 새 앱을 켜는 셸 하나를 남기고 끈다.
//! 에이전트는 키퍼 · 홀더가 쥐고 있어서 그대로 돈다 (새 앱이 켜지면서 키퍼를 새 판으로 바꾼다, `keep.rs`의 `needs_swap`).
//! 앱만 쥐고 있던 것(열어 둔 탭 · 쓰던 글 · 창 자리)은 `update-resume.json`에 적어 두고 새 앱이 한 번 읽는다.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/NeatKYU/skein/releases";
/// 릴리스를 서명하는 자체 인증서의 지문 (`codesign -d -r- Skein.app`의 `certificate leaf`). 인증서를 새로 만들면(`scripts/sign-app.sh`) 여기도 바꾼다:
/// 안 바꾸면 새 판을 「우리 것이 아니다」로 보고 거절한다
const CERT: &str = "cf8f4792341ba5addd5c7dbb786b634338b86ff9";
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
/// 이보다 오래된 이어 열기 기록은 버린다 (바꾸고 나서 못 켜진 뒤 며칠 있다 켠 것)
const RESUME_SECS: u64 = 600;

static DIR: OnceLock<PathBuf> = OnceLock::new();
/// 받는 중인가 (한 번에 하나)
static FETCHING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
/// 다 받아서 바꾸기만 남은 판
static READY: Mutex<Option<String>> = Mutex::new(None);
/// 업데이트하고 처음 켜졌으면 이어 열 것 (화면이 한 번 가져간다)
static RESUMED: Mutex<Option<Resume>> = Mutex::new(None);

/// 못 한 까닭. `kind`로 배너의 글과 단추가 달라진다
#[derive(Debug, Serialize)]
pub struct Failed {
    /// `net` 못 받음 · `bad` 받은 것이 깨졌거나 우리 것이 아님 · `place` 앱이 있는 자리를 바꿀 수 없음 · `stopped` 그만 받기
    pub kind: &'static str,
    pub text: String,
}

fn failed(kind: &'static str, text: impl Into<String>) -> Failed {
    Failed { kind, text: text.into() }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub fullscreen: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Resume {
    /// 바꾼 판
    pub version: String,
    at: u64,
    pub frame: Option<Frame>,
    /// 화면이 적어 둔 것 (탭 · 쓰던 글 …). 여기서는 안을 보지 않는다
    keep: Value,
}

pub fn set_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| std::env::temp_dir().join("skein"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// 받는 곳 (시험은 `SKEIN_UPDATE_FROM`으로 이 맥의 서버를. 서명은 똑같이 본다)
fn from() -> String {
    std::env::var("SKEIN_UPDATE_FROM").unwrap_or_else(|_| RELEASES.into())
}

/// `0.15.0` → (0, 15, 0). 숫자 셋이 아니면 None (주소에 그대로 들어가니 다른 글자는 받지 않는다)
fn numbers(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.split('.').map(|n| if n.bytes().all(|b| b.is_ascii_digit()) { n.parse().ok() } else { None });
    let got = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(got)
}

/// 태그 주소(`…/releases/tag/skein-v0.15.0`)에서 지금보다 새 판만
fn newer(url: &str, current: &str) -> Option<String> {
    let v = url.trim().rsplit_once("/tag/skein-v")?.1;
    (numbers(v)? > numbers(current)?).then(|| v.to_string())
}

/// 새 판이 나왔으면 그 번호. 개발 빌드(번들이 아닌 것)는 바꿀 앱이 없으니 묻지 않는다
pub fn check() -> Result<Option<String>, String> {
    if bundle().is_none() {
        return Ok(None);
    }
    let out = Command::new("/usr/bin/curl")
        .args(["-sS", "-I", "-o", "/dev/null", "-w", "%{redirect_url}", "--max-time", "15"])
        .arg(format!("{}/latest", from()))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(newer(&String::from_utf8_lossy(&out.stdout), VERSION))
}

/// 지금 떠 있는 앱의 번들 (`/Applications/Skein.app`). 개발 빌드처럼 번들이 아니면 None
fn bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.ancestors().nth(3)?;
    (app.extension()? == "app").then(|| app.to_path_buf())
}

fn writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(p.as_os_str().as_bytes()).is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 })
}

/// 바꿀 수 있는 자리인지 받기 전에 본다: dmg 안에서 바로 켰거나(읽기 전용) macOS가 옮겨 놓고 켠 앱(AppTranslocation)은 바꿀 수 없다
fn place() -> Result<PathBuf, Failed> {
    let app = bundle().ok_or_else(|| failed("place", "앱으로 켠 Skein만 바꿀 수 있어요"))?;
    let parent = app.parent().unwrap_or(Path::new("/"));
    if app.to_string_lossy().contains("/AppTranslocation/") || !writable(parent) || !writable(&app) {
        return Err(failed("place", format!("{}에는 쓸 수 없어요. Skein을 응용 프로그램 폴더로 옮겨 주세요", parent.display())));
    }
    Ok(app)
}

fn plist(app: &Path, key: &str) -> Option<String> {
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// 받은 앱이 `id`라는 이름으로 우리 인증서가 서명한 `version`인지 (안의 홀더까지, 한 글자도 안 바뀌었는지)
fn verify(app: &Path, id: &str, version: &str) -> Result<(), String> {
    let out = Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(format!("-R=identifier \"{id}\" and certificate leaf = H\"{CERT}\""))
        .arg(app)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("서명이 맞지 않아요: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    match plist(app, "CFBundleShortVersionString") {
        Some(v) if v == version => Ok(()),
        got => Err(format!("{version}을 받았는데 안에는 {}이 들어 있어요", got.unwrap_or_else(|| "모르는 판".into()))),
    }
}

/// curl이 적어 둔 답 머리에서 받을 크기 (넘겨준 주소마다 머리가 하나씩이라 마지막 것)
fn length(headers: &str) -> Option<u64> {
    headers.lines().rev().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case("content-length").then(|| v.trim().parse().ok())?
    })
}

/// 이 맥의 칩에 맞는 파일 이름. Apple Silicon에서 Intel용을 잘못 깔아 Rosetta로 돌고 있어도 다음 판부터는 맞는 것을 받게, 앱이 아니라 하드웨어를 본다
fn chip() -> &'static str {
    let mut arm: libc::c_int = 0;
    let mut len = std::mem::size_of::<libc::c_int>();
    // Intel 맥에는 이 값이 없어서 실패한다 (0으로 남는다)
    let ok = unsafe { libc::sysctlbyname(c"hw.optional.arm64".as_ptr(), &mut arm as *mut libc::c_int as *mut libc::c_void, &mut len, std::ptr::null_mut(), 0) };
    if ok == 0 && arm == 1 { "apple-silicon" } else { "intel" }
}

/// 받을 zip. 이름은 `scripts/make-dmg.sh`와 같아야 한다
fn zip_url(from: &str, version: &str, chip: &str) -> String {
    format!("{from}/download/skein-v{version}/Skein-{version}-macos-{chip}.zip")
}

/// 새 판을 받아 풀고 확인한다. `on`은 받은 % (바뀔 때만)
pub fn fetch(version: &str, on: impl Fn(u8)) -> Result<(), Failed> {
    if numbers(version).is_none() {
        return Err(failed("bad", format!("모르는 판이에요: {version}")));
    }
    let app = place()?;
    if FETCHING.swap(true, Ordering::SeqCst) {
        return Err(failed("net", "이미 받고 있어요"));
    }
    CANCEL.store(false, Ordering::SeqCst);
    // 받아 두고 「나중에」를 누른 판이면 다시 받지 않는다
    let have = READY.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(version) && dir().join("update/Skein.app").is_dir();
    if have {
        FETCHING.store(false, Ordering::SeqCst);
        return Ok(());
    }
    let got = fetch_into(&dir().join("update"), &app, version, on);
    FETCHING.store(false, Ordering::SeqCst);
    if got.is_err() {
        let _ = std::fs::remove_dir_all(dir().join("update"));
    }
    *READY.lock().unwrap_or_else(|e| e.into_inner()) = got.is_ok().then(|| version.to_string());
    got
}

fn fetch_into(at: &Path, app: &Path, version: &str, on: impl Fn(u8)) -> Result<(), Failed> {
    let io = |e: std::io::Error| failed("net", e.to_string());
    let _ = std::fs::remove_dir_all(at);
    std::fs::create_dir_all(at).map_err(io)?;
    let (zip, head) = (at.join("Skein.zip"), at.join("head"));
    let mut curl = Command::new("/usr/bin/curl")
        .args(["-fsSL", "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "30"])
        .arg("-D")
        .arg(&head)
        .arg("-o")
        .arg(&zip)
        .arg(zip_url(&from(), version, chip()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(io)?;
    let mut last = 0;
    on(0);
    let status = loop {
        if CANCEL.load(Ordering::SeqCst) {
            let _ = curl.kill();
            let _ = curl.wait();
            return Err(failed("stopped", "그만 받았어요"));
        }
        if let Some(s) = curl.try_wait().map_err(io)? {
            break s;
        }
        let total = std::fs::read_to_string(&head).ok().and_then(|h| length(&h)).filter(|n| *n > 0);
        if let (Some(total), Ok(m)) = (total, std::fs::metadata(&zip)) {
            // 100%는 확인까지 마친 뒤의 몫
            let pct = (m.len() * 100 / total).min(99) as u8;
            if pct != last {
                last = pct;
                on(pct);
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    };
    if !status.success() {
        let mut why = String::new();
        if let Some(mut e) = curl.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut e, &mut why);
        }
        return Err(failed("net", why.trim().to_string()));
    }
    on(99);
    let new = at.join("Skein.app");
    // ditto는 .app 안의 서명 · 권한 · 고친 시각을 그대로 둔다 (키퍼는 고친 시각으로 새 빌드인지 본다)
    let ok = Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(&zip).arg(at).stderr(Stdio::null()).status().map_err(io)?.success();
    if !ok || !new.is_dir() {
        return Err(failed("bad", "받은 파일을 풀지 못했어요"));
    }
    let _ = std::fs::remove_file(&zip);
    let id = plist(app, "CFBundleIdentifier").unwrap_or_else(|| "com.neatkyu.skein".into());
    verify(&new, &id, version).map_err(|e| failed("bad", e))?;
    on(100);
    Ok(())
}

pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// `app` 자리에 `new`를 놓고, 있던 앱은 `spare`로 치운다. 못 놓으면 있던 앱을 되돌린다. 돌려주는 것 = 치운 앱의 자리
fn swap(new: &Path, app: &Path, spare: &Path) -> std::io::Result<PathBuf> {
    let parent = app.parent().ok_or(ErrorKind::NotFound)?;
    let (mut new, mut spare) = (new.to_path_buf(), spare.to_path_buf());
    // 앱이 다른 디스크에 있으면 이름만 바꿔서는 못 옮긴다: 새 앱을 먼저 그 옆에 복사해 둔다
    if std::fs::metadata(&new)?.dev() != std::fs::metadata(app)?.dev() {
        let near = parent.join(".Skein-new.app");
        let _ = std::fs::remove_dir_all(&near);
        if !Command::new("/usr/bin/ditto").arg(&new).arg(&near).status()?.success() {
            let _ = std::fs::remove_dir_all(&near);
            return Err(ErrorKind::Other.into());
        }
        new = near;
        spare = parent.join(".Skein-old.app");
    }
    let _ = std::fs::remove_dir_all(&spare);
    std::fs::rename(app, &spare)?;
    if let Err(e) = std::fs::rename(&new, app) {
        let _ = std::fs::rename(&spare, app);
        return Err(e);
    }
    Ok(spare)
}

/// 받아 둔 판으로 바꾸고, 이 앱이 꺼지면 새 앱을 켤 셸을 남긴다. 부른 쪽은 바로 앱을 끈다.
/// `front`면 앞에, 아니면 뒤에서 켠다 (다른 앱을 쓰는 중이면 화면을 가리지 않게)
pub fn restart(keep: Value, frame: Option<Frame>, front: bool) -> Result<(), Failed> {
    let version = READY.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or_else(|| failed("bad", "받아 둔 판이 없어요"))?;
    let app = place()?;
    let at = dir().join("update");
    let note = dir().join("update-resume.json");
    let resume = Resume { version, at: now(), frame, keep };
    std::fs::write(&note, serde_json::to_vec(&resume).unwrap_or_default()).map_err(|e| failed("place", e.to_string()))?;
    if let Err(e) = swap(&at.join("Skein.app"), &app, &at.join("old.app")) {
        let _ = std::fs::remove_file(&note);
        return Err(failed("place", format!("{}을 바꾸지 못했어요: {e}", app.display())));
    }
    reopen(&app, front).map_err(|e| failed("place", e.to_string()))
}

/// 이 프로세스가 끝나기를 기다렸다가 `app`을 켠다. 환경은 기본만 준다: `open`은 부른 쪽의 환경을 새 앱에 넘긴다.
/// `-n`(늘 새로 켜기)이 꼭 있어야 한다: 프로세스가 끝난 뒤에도 macOS는 0.4초쯤 그 앱이 떠 있는 줄 알아서, 그 사이의 `open`은 새 앱을 켜지 않고
/// 꺼지는 앱을 부르고 만다 (2026-12-30 끝까지 돌려 본 두 번 가운데 한 번, 바꾸기만 되고 앱이 다시 안 켜졌다)
fn reopen(app: &Path, front: bool) -> std::io::Result<()> {
    let wait = "n=0; while kill -0 \"$1\" 2>/dev/null && [ $n -lt 150 ]; do sleep 0.1; n=$((n+1)); done; \"$4\" -f \"$2\"; \
                for i in 1 2 3 4 5; do /usr/bin/open -n $3 \"$2\" && exit; sleep 1; done";
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", wait, "sh"]).arg(std::process::id().to_string()).arg(app).arg(if front { "" } else { "-g" }).arg(LSREGISTER);
    cmd.env_clear().env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    for k in ["HOME", "USER", "LOGNAME", "TMPDIR", "SKEIN_UPDATE_FROM"] {
        if let Some(v) = std::env::var_os(k) {
            cmd.env(k, v);
        }
    }
    cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ())
}

/// 앱이 켜질 때 한 번: 업데이트하고 처음 켜졌으면 적어 둔 것을 읽고 (창 자리를 돌려준다), 치워 둔 예전 앱을 지운다
pub fn wake() -> Option<Frame> {
    let note = dir().join("update-resume.json");
    let got = std::fs::read(&note).ok().and_then(|b| serde_json::from_slice::<Resume>(&b).ok());
    let _ = std::fs::remove_file(&note);
    let app = bundle();
    std::thread::spawn(move || {
        let _ = std::fs::remove_dir_all(dir().join("update"));
        if let Some(parent) = app.as_deref().and_then(Path::parent) {
            let _ = std::fs::remove_dir_all(parent.join(".Skein-old.app"));
        }
    });
    let got = got.filter(|r| now().saturating_sub(r.at) < RESUME_SECS)?;
    let frame = got.frame.clone();
    *RESUMED.lock().unwrap_or_else(|e| e.into_inner()) = Some(got);
    frame
}

/// 이어 열 것 (한 번만 준다)
pub fn resumed() -> Option<Resume> {
    RESUMED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_newer_versions() {
        let tag = |v: &str| format!("https://github.com/NeatKYU/skein/releases/tag/skein-v{v}\n");
        assert_eq!(newer(&tag("0.15.0"), "0.14.0").as_deref(), Some("0.15.0"));
        assert_eq!(newer(&tag("0.14.10"), "0.14.9").as_deref(), Some("0.14.10"));
        assert_eq!(newer(&tag("0.14.0"), "0.14.0"), None);
        assert_eq!(newer(&tag("0.13.9"), "0.14.0"), None);
        // 다른 태그 · 주소에 끼워 넣은 글 · 릴리스가 없을 때(`…/releases`)
        for odd in ["https://github.com/NeatKYU/skein/releases/tag/v0.99.0", "https://github.com/NeatKYU/skein/releases", ""] {
            assert_eq!(newer(odd, "0.14.0"), None);
        }
        for odd in ["0.15", "0.15.0.1", "0.15.0/../x", "0.15.+1", "0.15.0-beta", "0..1"] {
            assert_eq!(newer(&tag(odd), "0.14.0"), None, "{odd}");
        }
    }

    #[test]
    fn picks_the_file_for_this_chip() {
        // 이 시험을 도는 맥의 칩 (Rosetta로 돌린 시험이면 다를 수 있다)
        assert_eq!(chip(), if cfg!(target_arch = "aarch64") { "apple-silicon" } else { "intel" });
        assert_eq!(zip_url(RELEASES, "0.17.0", "intel"), "https://github.com/NeatKYU/skein/releases/download/skein-v0.17.0/Skein-0.17.0-macos-intel.zip");
        // 올리는 쪽과 이름이 같은지
        let make = include_str!("../../scripts/make-dmg.sh");
        assert!(make.contains("CHIPS=(apple-silicon intel)") && make.contains("NAME=\"Skein-$VERSION-macos\"") && make.contains("$NAME-$chip.zip"));
    }

    #[test]
    fn reads_the_last_length() {
        let h = "HTTP/2 302 \r\ncontent-length: 0\r\nlocation: x\r\n\r\nHTTP/2 200 \r\nContent-Length: 11548984\r\n\r\n";
        assert_eq!(length(h), Some(11548984));
        assert_eq!(length("HTTP/2 200\r\n\r\n"), None);
    }

    #[test]
    fn swaps_and_puts_back() {
        let d = std::env::temp_dir().join(format!("skein-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let make = |p: &Path, t: &str| {
            std::fs::create_dir_all(p).unwrap();
            std::fs::write(p.join("v"), t).unwrap();
        };
        let (new, app, old) = (d.join("in/Skein.app"), d.join("Apps/Skein.app"), d.join("in/old.app"));
        make(&new, "새것");
        make(&app, "예전");
        assert_eq!(swap(&new, &app, &old).unwrap(), old);
        assert_eq!(std::fs::read_to_string(app.join("v")).unwrap(), "새것");
        assert_eq!(std::fs::read_to_string(old.join("v")).unwrap(), "예전");
        // 새 앱이 없으면 있던 앱은 그대로
        assert!(swap(&d.join("in/none.app"), &app, &old).is_err());
        assert_eq!(std::fs::read_to_string(app.join("v")).unwrap(), "새것");
        // 치우기까지 했는데 놓지 못하면 되돌린다 (새 앱이 있는 폴더에 쓸 수 없다)
        let locked = d.join("locked");
        make(&locked.join("Skein.app"), "더 새것");
        let mode = |m: u32| std::fs::set_permissions(&locked, std::os::unix::fs::PermissionsExt::from_mode(m)).unwrap();
        mode(0o555);
        let got = swap(&locked.join("Skein.app"), &app, &old);
        mode(0o755);
        assert!(got.is_err());
        assert_eq!(std::fs::read_to_string(app.join("v")).unwrap(), "새것");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// 진짜 GitHub: 지금 릴리스를 받아 풀고 서명을 본다, 한 글자라도 바꾸면 거절한다 (네트워크 11MB)
    #[test]
    #[ignore]
    fn takes_only_our_release() {
        let url = String::from_utf8(
            Command::new("/usr/bin/curl").args(["-sI", "-o", "/dev/null", "-w", "%{redirect_url}", &format!("{RELEASES}/latest")]).output().unwrap().stdout,
        )
        .unwrap();
        let v = newer(&url, "0.0.0").unwrap();
        let d = std::env::temp_dir().join(format!("skein-fetch-{}", std::process::id()));
        let seen = Mutex::new(vec![]);
        fetch_into(&d, Path::new("/없는 앱"), &v, |p| seen.lock().unwrap().push(p)).unwrap();
        println!("{v}: {:?}", seen.lock().unwrap());
        let app = d.join("Skein.app");
        let id = "com.neatkyu.skein";
        assert!(verify(&app, id, &v).is_ok());
        assert!(verify(&app, "com.neatkyu.other", &v).is_err());
        assert!(verify(&app, id, "9.9.9").is_err());
        // 다른 사람이 서명한 앱
        let other = d.join("other/Skein.app");
        assert!(Command::new("/usr/bin/ditto").arg(&app).arg(&other).status().unwrap().success());
        assert!(Command::new("/usr/bin/codesign").args(["--force", "--deep", "-s", "-", "-i", id]).arg(&other).stderr(Stdio::null()).status().unwrap().success());
        assert!(verify(&other, id, &v).is_err());
        // 안의 홀더를 바꿔치기한 것
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(app.join("Contents/MacOS/skein-hold")).unwrap().write_all(b"x").unwrap();
        assert!(verify(&app, id, &v).is_err());
        // 없는 판
        assert_eq!(fetch_into(&d, Path::new("/없는 앱"), "0.0.1", |_| {}).unwrap_err().kind, "net");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
