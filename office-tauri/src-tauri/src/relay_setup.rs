//! 내 중계 서버 만들기 (2026-12-21 「2번을 굉장히 쉽게」): 다른 Skein 사용자가 단추 하나로 자기 Cloudflare 계정(무료)에
//! 중계 서버(`office-tauri/relay`, 이 파일이 실행 파일에 그대로 넣어 간다)를 올리고 이 맥만 허락한다.
//! 기본 중계 서버는 그 주인의 맥만 받아서 (ALLOWED_MACS) 다른 사람은 자기 서버가 있어야 밖에서 붙는다.
//!
//! - Cloudflare 공식 도구 wrangler를 `npx`로 부른다 (판 고정 `WRANGLER`, Node.js가 있어야 한다). 로그인도 wrangler가 브라우저로 한다.
//! - wrangler 로그인은 Skein 전용 폴더(`<브리지 폴더>/cloudflare/config`, `XDG_CONFIG_HOME`)에 두어 사용자가 따로 쓰는 wrangler 로그인을
//!   덮어쓰지 않는다. 권한은 `SCOPES`만 달라고 한다 (wrangler 기본은 KV · D1 · Pages · AI까지 달라고 한다).
//! - 새 계정은 workers.dev 주소가 없는데 wrangler는 그때 화면에서 묻기만 해서 (뒤에서 부르면 거절), 그때만 Skein이 Cloudflare API
//!   (`PUT /accounts/<계정>/workers/subdomain`)를 한 번 불러 `skein-<16진수 8>`을 만든다. 그 한 번에만 위 전용 폴더의 토큰을 읽어
//!   Cloudflare에 보낸다 (다른 곳에는 안 보내고 따로 저장하지 않는다).
//! - 허락은 맥마다 따로 된 비밀 값 `ALLOWED_MAC_<해시 앞 8>` (값 = 맥 토큰의 해시). 비밀 값은 다시 읽을 수 없어서 하나의 목록에 덧붙일
//!   수 없다: 같은 계정에서 두 번째 맥이 같은 단추를 누르면 앞 맥은 그대로 두고 더해진다 (서버는 같은 worker를 다시 올린다).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// 부를 wrangler 판 (npm에서 이 판만 받는다)
pub const WRANGLER: &str = "wrangler@4.175.0";
/// 로그인할 때 달라고 하는 권한: 계정 · 사용자 읽기, Workers 스크립트(Durable Object · workers.dev 주소 · 비밀 값 포함) 쓰기, 새로 고침
pub const SCOPES: [&str; 4] = ["account:read", "user:read", "workers_scripts:write", "offline_access"];
/// 올릴 worker 이름 (같은 계정의 다른 맥도 같은 이름으로 다시 올린다). 시험은 `SKEIN_RELAY_WORKER`로 바꾼다
const WORKER: &str = "skein-relay";
const SERVER_JS: &str = include_str!("../../relay/src/index.js");

trait LockOk<T> {
    fn lock_ok(&self) -> MutexGuard<'_, T>;
}
impl<T> LockOk<T> for Mutex<T> {
    fn lock_ok(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// 한 번에 하나만. 그만두기는 돌고 있는 wrangler(그 프로세스 무리)를 끈다
pub struct Setup {
    running: AtomicBool,
    stop: AtomicBool,
    child: Mutex<Option<u32>>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup { running: AtomicBool::new(false), stop: AtomicBool::new(false), child: Mutex::new(None) }
    }
}

impl Setup {
    /// 그만둔다 (브라우저 로그인을 기다리는 중이어도)
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(pid) = *self.child.lock_ok() {
            unsafe { libc::killpg(pid as i32, libc::SIGTERM) };
        }
    }

    /// `dir`(브리지 폴더 아래 cloudflare)에서 서버를 올리고 이 맥(`mac_hash` = 맥 토큰의 해시)을 허락한다.
    /// 다 되면 wss:// 주소. 단계마다 `on`에 사람 말.
    pub fn run(&self, dir: &Path, mac_hash: &str, on: &dyn Fn(&str)) -> Result<String, String> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Err("이미 만드는 중이에요".into());
        }
        self.stop.store(false, Ordering::SeqCst);
        let r = self.steps(dir, mac_hash, on);
        self.running.store(false, Ordering::SeqCst);
        *self.child.lock_ok() = None;
        if self.stop.load(Ordering::SeqCst) {
            return Err("그만뒀어요".into());
        }
        r
    }

    fn steps(&self, dir: &Path, mac_hash: &str, on: &dyn Fn(&str)) -> Result<String, String> {
        on("Node.js를 찾는 중");
        let node = find_npx().ok_or(
            "Node.js가 필요해요. https://nodejs.org 에서 받거나 터미널에서 `brew install node`로 깐 뒤 다시 눌러 주세요",
        )?;
        let worker = std::env::var("SKEIN_RELAY_WORKER").ok().filter(|w| !w.is_empty()).unwrap_or_else(|| WORKER.into());
        let config = dir.join("config");
        let project = dir.join("worker");
        write_project(&project, &worker).map_err(|e| format!("서버 파일을 쓰지 못했어요: {e}"))?;
        let w = Wrangler { node: &node, config: &config, project: &project, setup: self };

        on("Cloudflare 로그인을 확인하는 중 (처음이면 wrangler를 받느라 조금 걸려요)");
        let mut who = w.run(&["whoami"], &[], None, Duration::from_secs(180))?;
        if !logged_in(&who) {
            on("브라우저에서 Cloudflare에 로그인하고 「Allow」를 눌러 주세요 (계정이 없으면 거기서 무료로 만들어요)");
            let mut args = vec!["login", "--scopes"];
            args.extend(SCOPES);
            let out = w.run(&args, &[], None, Duration::from_secs(600))?;
            if self.stop.load(Ordering::SeqCst) {
                return Err("그만뒀어요".into());
            }
            who = w.run(&["whoami"], &[], None, Duration::from_secs(60))?;
            if !logged_in(&who) {
                return Err(format!("Cloudflare 로그인을 마치지 못했어요 ({})", last_line(&out)));
            }
        }
        let accounts = parse_accounts(&who);
        let (account_name, account) = accounts.first().cloned().ok_or("Cloudflare 계정을 찾지 못했어요")?;
        let env = [("CLOUDFLARE_ACCOUNT_ID", account.as_str())];

        on("workers.dev 주소를 확인하는 중");
        ensure_subdomain(&config, &account)?;

        on(&format!("서버를 올리는 중 ({account_name})"));
        let out = w.run(&["deploy"], &env, None, Duration::from_secs(300))?;
        let url = deployed_url(&out, &worker).ok_or_else(|| why(&out, "서버를 올리지 못했어요"))?;

        on("이 맥을 허락하는 중");
        let key = format!("ALLOWED_MAC_{}", &mac_hash[..8]);
        let out = w.run(&["secret", "put", &key], &env, Some(mac_hash), Duration::from_secs(120))?;
        if !out.ok {
            return Err(why(&out, "이 맥을 허락 목록에 넣지 못했어요"));
        }
        Ok(url.replacen("https://", "wss://", 1))
    }
}

/// wrangler 한 번 부른 결과
struct Out {
    ok: bool,
    text: String,
}

struct Wrangler<'a> {
    node: &'a (String, String),
    config: &'a Path,
    project: &'a Path,
    setup: &'a Setup,
}

impl Wrangler<'_> {
    fn run(&self, args: &[&str], env: &[(&str, &str)], stdin: Option<&str>, limit: Duration) -> Result<Out, String> {
        if self.setup.stop.load(Ordering::SeqCst) {
            return Err("그만뒀어요".into());
        }
        let (npx, path) = self.node;
        let mut cmd = Command::new(npx);
        cmd.args(["--yes", WRANGLER])
            .args(args)
            .current_dir(self.project)
            .env("PATH", path)
            .env("XDG_CONFIG_HOME", self.config)
            .env("WRANGLER_SEND_METRICS", "false")
            .env("WRANGLER_HIDE_BANNER", "true")
            .env("NO_COLOR", "1")
            .env("FORCE_COLOR", "0")
            .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in env {
            cmd.env(k, v);
        }
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        let mut child: Child = cmd.spawn().map_err(|e| format!("wrangler를 켜지 못했어요: {e}"))?;
        *self.setup.child.lock_ok() = Some(child.id());
        if let (Some(text), Some(mut w)) = (stdin, child.stdin.take()) {
            let _ = w.write_all(text.as_bytes());
        }
        let read = |r: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut s = String::new();
                if let Some(mut r) = r {
                    let _ = r.read_to_string(&mut s);
                }
                s
            })
        };
        let out = read(child.stdout.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
        let err = read(child.stderr.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
        let until = Instant::now() + limit;
        let status = loop {
            if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
                break Some(s);
            }
            if Instant::now() > until || self.setup.stop.load(Ordering::SeqCst) {
                unsafe { libc::killpg(child.id() as i32, libc::SIGTERM) };
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        *self.setup.child.lock_ok() = None;
        let text = format!("{}\n{}", out.join().unwrap_or_default(), err.join().unwrap_or_default());
        match status {
            Some(s) => Ok(Out { ok: s.success(), text }),
            None if self.setup.stop.load(Ordering::SeqCst) => Err("그만뒀어요".into()),
            None => Err(format!("wrangler가 너무 오래 걸려요 ({})", last_line(&Out { ok: false, text }))),
        }
    }
}

/// npx와 그걸 돌릴 PATH (Finder에서 켠 앱은 PATH에 Homebrew · nvm이 없어서 로그인 셸에 묻는다). 깐 뒤 다시 누를 수 있게 기억하지 않는다
fn find_npx() -> Option<(String, String)> {
    let out = Command::new("/bin/zsh").args(["-lc", "printf '%s\\n%s' \"$(command -v npx)\" \"$PATH\""]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut lines = text.lines();
    let bin = lines.next().unwrap_or_default().trim().to_string();
    let path = lines.next().unwrap_or_default().trim().to_string();
    let bin = if bin.starts_with('/') {
        bin
    } else {
        ["/opt/homebrew/bin/npx", "/usr/local/bin/npx"].into_iter().find(|p| Path::new(p).is_file())?.to_string()
    };
    let dir = Path::new(&bin).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    Some((bin, if path.is_empty() { format!("{dir}:/usr/bin:/bin") } else { format!("{dir}:{path}") }))
}

/// 「내 중계 서버 만들기」 창의 체크리스트: Node.js 판(없으면 None)과 Cloudflare에 닿는지
#[derive(serde::Serialize)]
pub struct Ready {
    pub node: Option<String>,
    pub online: bool,
}

/// 둘을 같이 본다 (로그인 셸 약 1초 · Cloudflare 5초까지)
pub fn ready() -> Ready {
    std::thread::scope(|s| {
        let node = s.spawn(node_version);
        let online = Command::new("/usr/bin/curl")
            .args(["-sS", "-o", "/dev/null", "-m", "5", "-w", "%{http_code}", "https://api.cloudflare.com/client/v4/"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u16>().unwrap_or(0) > 0)
            .unwrap_or(false);
        Ready { node: node.join().ok().flatten(), online }
    })
}

/// 이 맥의 Node.js 판 (`node -v`, 예: v22.19.0). 없으면 None
pub fn node_version() -> Option<String> {
    let (npx, path) = find_npx()?;
    let node = Path::new(&npx).with_file_name("node");
    let out = Command::new(if node.is_file() { node.into_os_string() } else { "node".into() }).arg("-v").env("PATH", path).output().ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && v.starts_with('v')).then_some(v)
}

/// 올릴 폴더: 실행 파일에 넣어 온 서버 코드 + wrangler 설정 (저장소의 relay/wrangler.toml과 같은 내용, 이름만)
fn write_project(dir: &Path, worker: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir.join("src"))?;
    std::fs::write(dir.join("src/index.js"), SERVER_JS)?;
    std::fs::write(
        dir.join("wrangler.toml"),
        format!(
            "# Skein이 「내 중계 서버 만들기」로 올리는 중계 서버 (원본은 Skein 저장소의 office-tauri/relay)\n\
             name = \"{worker}\"\nmain = \"src/index.js\"\ncompatibility_date = \"2026-12-01\"\n\
             observability = {{ enabled = false }}\n\n\
             [[durable_objects.bindings]]\nname = \"ROOMS\"\nclass_name = \"Room\"\n\n\
             [[migrations]]\ntag = \"v1\"\nnew_sqlite_classes = [\"Room\"]\n"
        ),
    )
}

fn logged_in(out: &Out) -> bool {
    out.ok && !out.text.contains("not authenticated") && !parse_accounts(out).is_empty()
}

/// `wrangler whoami`의 계정 표에서 (이름, 계정 ID)
fn parse_accounts(out: &Out) -> Vec<(String, String)> {
    out.text
        .lines()
        .filter_map(|l| {
            let cells: Vec<&str> = l.split(['│', '|']).map(str::trim).filter(|c| !c.is_empty()).collect();
            match cells.as_slice() {
                [name, id] if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) => Some((name.to_string(), id.to_string())),
                _ => None,
            }
        })
        .collect()
}

/// `wrangler deploy` 출력에서 이 worker의 workers.dev 주소
fn deployed_url(out: &Out, worker: &str) -> Option<String> {
    if !out.ok {
        return None;
    }
    let prefix = format!("https://{worker}.");
    out.text.split_whitespace().find(|w| w.starts_with(&prefix) && w.ends_with(".workers.dev")).map(str::to_string)
}

fn last_line(out: &Out) -> String {
    out.text.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("까닭을 알 수 없어요").chars().take(200).collect()
}

/// 실패 글: 자주 나오는 것은 사람 말로
fn why(out: &Out, what: &str) -> String {
    let t = &out.text;
    if t.contains("10034") || t.to_lowercase().contains("verify your email") {
        return format!("{what}: Cloudflare 계정 이메일 인증을 먼저 해 주세요 (가입할 때 온 메일)");
    }
    if t.contains("10000") || t.contains("Authentication error") {
        return format!("{what}: Cloudflare 권한이 모자라요. 다시 눌러 로그인해 주세요");
    }
    format!("{what} ({})", last_line(out))
}

/// 계정에 workers.dev 주소가 없으면 `skein-<16진수 8>`로 만든다 (wrangler는 이때 화면에서 묻기만 한다)
fn ensure_subdomain(config: &Path, account: &str) -> Result<(), String> {
    let token = std::fs::read_to_string(config.join(".wrangler/config/default.toml"))
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix("oauth_token").map(|v| v.trim_start_matches([' ', '=']).trim().trim_matches('"').to_string())))
        .filter(|t| !t.is_empty())
        .ok_or("Cloudflare 로그인 정보를 읽지 못했어요")?;
    let url = format!("https://api.cloudflare.com/client/v4/accounts/{account}/workers/subdomain");
    let (code, body) = cf_api(&token, "GET", &url, None)?;
    if code == 200 {
        return Ok(());
    }
    // 10007 = 아직 없음
    if !body.contains("10007") {
        return Err(format!("workers.dev 주소를 확인하지 못했어요 (HTTP {code})"));
    }
    for _ in 0..3 {
        let name = format!("skein-{}", crate::mobile::hex(&rand_bytes(4)));
        let (code, body) = cf_api(&token, "PUT", &url, Some(&format!("{{\"subdomain\":\"{name}\"}}")))?;
        if code == 200 {
            return Ok(());
        }
        // 10031 = 이미 남이 쓰는 이름 → 다른 이름으로
        if !body.contains("10031") {
            return Err(format!("workers.dev 주소를 만들지 못했어요 (HTTP {code})"));
        }
    }
    Err("workers.dev 주소를 만들지 못했어요 (이름이 모두 쓰이고 있어요)".into())
}

/// Cloudflare API 한 번 (curl, 토큰은 표준 입력의 머리로 넘겨 `ps`에 안 보이게) → (HTTP 번호, 본문)
fn cf_api(token: &str, method: &str, url: &str, body: Option<&str>) -> Result<(u16, String), String> {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args(["-sS", "-m", "30", "-X", method, "-H", "@-", "-H", "Content-Type: application/json", "-w", "\n%{http_code}"]);
    if let Some(b) = body {
        cmd.args(["--data", b]);
    }
    let mut child = cmd.arg(url).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    if let Some(mut w) = child.stdin.take() {
        let _ = writeln!(w, "Authorization: Bearer {token}");
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body, code) = text.rsplit_once('\n').unwrap_or((&text, "0"));
    Ok((code.trim().parse().unwrap_or(0), body.to_string()))
}

fn rand_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("운영체제 난수(/dev/urandom)를 읽지 못했어요");
    b
}

/// 브리지 폴더 아래 전용 폴더
pub fn dir_in(bridge_dir: &Path) -> PathBuf {
    bridge_dir.join("cloudflare")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(text: &str) -> Out {
        Out { ok: true, text: text.into() }
    }

    #[test]
    fn reads_wrangler_output() {
        let who = out(
            "👋 You are logged in with an OAuth Token, associated with the email a@b.c\n\
             ┌──────────────┬──────────────────────────────────┐\n\
             │ Account Name │ Account ID                       │\n\
             ├──────────────┼──────────────────────────────────┤\n\
             │ a@b.c's Account │ d37005aad3ebdfa40bddcf9f648d315a │\n\
             └──────────────┴──────────────────────────────────┘\n",
        );
        assert_eq!(parse_accounts(&who), vec![("a@b.c's Account".into(), "d37005aad3ebdfa40bddcf9f648d315a".into())]);
        assert!(logged_in(&who));
        assert!(!logged_in(&out("You are not authenticated. Please run `wrangler login`.")));
        let dep = out("Uploaded skein-relay (1.99 sec)\nDeployed skein-relay triggers (0.54 sec)\n  https://skein-relay.skein-ab12cd34.workers.dev\nCurrent Version ID: x");
        assert_eq!(deployed_url(&dep, "skein-relay").as_deref(), Some("https://skein-relay.skein-ab12cd34.workers.dev"));
        assert_eq!(deployed_url(&dep, "other"), None);
        assert!(why(&out("✘ [ERROR] code: 10034"), "서버를 올리지 못했어요").contains("이메일 인증"));
    }

    /// 진짜 Cloudflare에 시험 worker(skein-relay-test)를 올리고 이 시험 맥 토큰으로 붙어 본 뒤 지운다.
    /// 로그인은 묻지 않게 wrangler 로그인이 든 XDG 폴더를 준다. 복사하지 않고 그 폴더를 그대로 가리킨다 (링크): 2026-12-21 복사본으로
    /// 돌렸더니 복사본이 토큰을 새로 고치며 Cloudflare가 원래 파일의 새로 고침 토큰을 무효로 해서 원래 wrangler 로그인이 풀렸다:
    /// `GGL_CF_CONFIG=<폴더> cargo test relay_setup::tests::deploys_a_real_relay -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn deploys_a_real_relay() {
        use std::sync::mpsc;
        let from = PathBuf::from(std::env::var("GGL_CF_CONFIG").expect("GGL_CF_CONFIG"));
        let dir = std::env::temp_dir().join(format!("skein-relay-setup-real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(&from, dir.join("config")).unwrap();
        std::env::set_var("SKEIN_RELAY_WORKER", "skein-relay-test");
        let token = crate::relay::token(&[9u8; 32]);
        let t = Instant::now();
        let url = Setup::default().run(&dir, &crate::relay::hash(&token), &|s| eprintln!("· {s}")).expect("서버를 만든다");
        eprintln!("올리기까지 {:?}: {url}", t.elapsed());
        assert!(url.starts_with("wss://skein-relay-test.") && url.ends_with(".workers.dev"));
        // 붙어 본다 (방금 넣은 허락이 퍼지기 전이면 403이라 몇 번 다시)
        let mut up = false;
        for _ in 0..12 {
            let (tx, rx) = mpsc::channel();
            let r = crate::relay::Relay::start(&url, &crate::relay::room(&token), &token, move |e| {
                let _ = tx.send(format!("{e:?}"));
            });
            let got = rx.recv_timeout(Duration::from_secs(15)).unwrap_or_default();
            r.stop();
            eprintln!("  붙기: {got}");
            if got == "Up" {
                up = true;
                break;
            }
            std::thread::sleep(Duration::from_secs(5));
        }
        // 지운다
        let node = find_npx().unwrap();
        let del = Command::new(&node.0)
            .args(["--yes", WRANGLER, "delete", "--name", "skein-relay-test", "--force"])
            .current_dir(dir.join("worker"))
            .env("PATH", &node.1)
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("WRANGLER_SEND_METRICS", "false")
            .output()
            .unwrap();
        eprintln!("지우기: {}", String::from_utf8_lossy(&del.stdout).lines().last().unwrap_or_default());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(up, "새 서버에 붙었다");
    }

    #[test]
    fn writes_the_worker_project() {
        let dir = std::env::temp_dir().join(format!("skein-relay-setup-{}", std::process::id()));
        write_project(&dir, "skein-relay-test").unwrap();
        let toml = std::fs::read_to_string(dir.join("wrangler.toml")).unwrap();
        assert!(toml.contains("name = \"skein-relay-test\"") && toml.contains("new_sqlite_classes = [\"Room\"]"));
        assert!(std::fs::read_to_string(dir.join("src/index.js")).unwrap().contains("ALLOWED_MAC_"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
