//! 브리지 (2026-12-09, 예전 이름 연결 다리): 폰 앱(`office-tauri/mobile`, Flutter)이 맥의 키퍼 에이전트를 보고, 글을 보내고,
//! 허락·거절한다. 키퍼는 그대로 두고 키퍼에 이미 있는 지켜보기(`keep::watch`·`list`)와 붙기(`keep::attach`)를 폰에 이어 준다.
//!
//! - 켰을 때만 TCP 포트(`PORT`, 쓰고 있으면 아무 포트)를 열고 Bonjour(`_skein._tcp`)로 알린다. 설정 › 폰 연결에서 켜고 끈다.
//! - 밖에서 (2026-12-17, 「같은 Wi-Fi가 아니어도 바로 연동」): 폰을 등록했거나 QR을 띄운 동안은 중계 서버(`relay.rs`,
//!   `office-tauri/relay`)에도 붙어 있어서 폰이 LTE · 다른 Wi-Fi에서도 붙는다. 같은 Wi-Fi면 폰은 맥에 바로 붙는다.
//!   어느 길로 붙든 아래 틀 · 암호 · 말은 같다 (`Wire`). 설정 › 폰 연결 › 밖에서도 연결에서 끄거나 서버 주소를 바꾼다.
//! - 암호화: Noise IK (`NOISE`). 맥 열쇠(처음 켤 때 만든 X25519 열쇠, `<앱 데이터>/mobile/key`)의 공개 열쇠를 QR로 건네서
//!   폰은 그 열쇠만 믿는다. 폰도 자기 열쇠를 만들어 첫 메시지에 (암호화해서) 보내고, 맥은 등록된 폰 열쇠만 받는다.
//!   처음 등록은 QR에 든 한 번 쓰는 코드(5분)로. 같은 Wi-Fi의 다른 사람이 가로채도 못 읽고, 등록 안 된 폰은 못 붙는다.
//!   2단계(중계 서버)도 이 암호화를 그대로 써서 서버는 내용을 못 읽는다.
//! - 틀: [길이 2바이트(빅 엔디언)][Noise 메시지] (중계로는 WebSocket 메시지 하나가 Noise 메시지 하나).
//!   풀린 내용은 첫 바이트가 `{`면 JSON, `OUT`이면 붙은 자리의 화면 출력, `PART` · `PART_END`면 메시지 하나에 안 들어가는
//!   큰 JSON(채팅 줄)의 조각 (폰이 `PART_END`까지 이어 붙여 JSON 하나로 푼다).
//!   폰 → 맥: attach {id, rows, cols, dark} · detach · input {data} · send {text}(글 + 잠깐 뒤 Enter) · resize {rows, cols}
//!   · answer {yes}(허락 = Enter, 거절 = Esc) · ping. 맥 → 폰: panes {panes} · attached {id} · ended {id} · error {error} · pong.
//!   2026-12-17 폰 점검(MD4 · MP1 · MP3)에서 더한 것 (악수 답의 `can`으로 알린다, 예전 맥은 없어서 폰이 예전 화면만 쓴다).
//!   붙지 않고 쓴다. 폰이 준 `q`를 답에 그대로 넣어 폰이 묻고 답을 짝짓는다:
//!   chat {id, have, epoch} → chat {chat} (`chat.rs`의 말풍선 줄, 맥 채팅 보기와 같다) · older {id, before} → older {older}
//!   · say {id, text, files} → ok (`prompt::send`, 맥 채팅 보기의 보내기와 같다) · stop {id} → ok (Esc)
//!   · choices {id} → choices {choices, tool} (허락 · 고르기 창의 보기와 기다리는 도구) · pick {id, n, text} · refuse {id} → ok
//!   · put {seq, name, data(base64), last} → put {path} (사진 한 조각씩, 다 받으면 받은 파일. 보내기는 say의 files로)
//!   2026-12-21 폰 앱 새 모양에서 더한 것:
//!   panes의 자리마다 last(목록의 둘째 줄: 허락할 명령 · 지금 하는 일 · 마지막 답) · mono(고정폭) · bg(뒤에서 도는 일의 수)
//!   · lines {} → lines {lines: {id: {text, mono}}} (목록이 보이는 동안 폰이 2초마다: 일하거나 허락을 기다리는 에이전트의 둘째 줄만)
//!   · seen {id} → ok (폰에서 대화를 봤다: 안 읽음 → 쉬는 중. 전에는 터미널로 붙을 때만 알려서 대화 보기로 읽으면 안 읽음이 그대로였다)
//!   · choices 답에 asked(무엇을 묻는지 `prompt::Asked`) · free(글을 직접 써서 답하는 보기 번호) · multi(여럿 고르는 창)
//!   · pick에 say가 있으면 그 글을 써서 답한다 (`free`로 온 보기만)
//! - 폰이 붙으면 그 자리를 폰 크기로 바꾼다. 폰이 떨어지면 `left`로 Skein 화면에 알려서 대화창이 제 크기를 다시 보낸다.
//! - Skein 앱이 켜져 있을 때만 돈다 (키퍼처럼 따로 떠 있지 않는다).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::keep;
use crate::relay::{self, Relay};
use crate::relay_setup;

pub const NOISE: &str = "Noise_IK_25519_ChaChaPoly_SHA256";
pub const PROLOGUE: &[u8] = b"skein-mobile/1";
/// 처음 고르는 포트 (쓰고 있으면 아무 포트, 고른 포트는 저장해서 다음에도 쓴다)
const PORT: u16 = 47821;
/// QR의 한 번 쓰는 코드가 살아 있는 시간
const PAIR_FOR: Duration = Duration::from_secs(300);
/// Noise 메시지 한 개의 최대 길이
const MAX_MSG: usize = 65535;
/// 화면 출력을 한 메시지에 담는 최대 길이 (암호 꼬리표 16바이트 + 종류 1바이트 자리를 남긴다)
const OUT_CHUNK: usize = 60_000;
/// 화면 출력 메시지의 첫 바이트
const OUT: u8 = 1;
/// 큰 JSON 조각의 첫 바이트: 앞 조각들은 `PART`, 마지막은 `PART_END`
const PART: u8 = 2;
const PART_END: u8 = 3;
/// 메시지 하나에 담는 글 (암호 꼬리표 16바이트를 뺀다). 넘는 JSON은 조각으로
const MAX_PLAIN: usize = MAX_MSG - 16;
/// 폰이 보내는 사진 하나의 상한 (폰은 2000px 안으로 줄여 보낸다)
const MAX_PUT: usize = 20 * 1024 * 1024;
/// 받은 사진을 두는 날 수 (새 사진을 받을 때 오래된 것을 지운다)
const PUT_DAYS: u64 = 7;
/// 이 맥의 브리지가 아는 것 (악수 답 `can`): 채팅 줄 · 보내기 · 멈추기, 허락 보기 고르기, 사진 받기, 목록의 둘째 줄, 봤다고 알리기
const CAN: [&str; 5] = ["chat", "choices", "put", "lines", "seen"];
/// 폰이 이만큼 아무 말이 없으면 끊는다 (폰은 15초마다 ping)
const IDLE: Duration = Duration::from_secs(45);
/// 폰으로 보낼 화면 출력 줄 (폰이 못 따라오면 붙기를 끊고 폰이 다시 붙는다: 다시 붙으면 지금 화면부터)
const OUT_QUEUE: usize = 512;
/// 기본 중계 서버 (`office-tauri/relay`를 올린 곳). 설정에서 바꾸거나 끌 수 있다. `SKEIN_RELAY`가 있으면 그것 (시험용)
pub const DEFAULT_RELAY: &str = "wss://skein-relay.skein-relay.workers.dev";
/// 중계로 폰이 보낸 메시지를 쌓아 두는 줄 (폰이 보내는 것은 작다: 넘치면 그 연결을 끊는다)
const RELAY_QUEUE: usize = 256;

trait LockOk<T> {
    fn lock_ok(&self) -> MutexGuard<'_, T>;
}
impl<T> LockOk<T> for Mutex<T> {
    fn lock_ok(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// 운영체제 난수. 못 읽으면 멈춘다 (예전에는 0으로 채운 채 넘어가서 등록 코드가 000…이 될 수 있었다)
fn random(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("운영체제 난수(/dev/urandom)를 읽지 못했어요");
    b
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// 등록된 폰
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Phone {
    pub id: String,
    pub name: String,
    /// 폰 공개 열쇠 (16진수)
    pub key: String,
    /// 등록한 때, 마지막으로 붙은 때 (유닉스 초)
    pub added: u64,
    pub last: u64,
    /// 중계 서버에 폰이 내는 토큰 (32바이트 16진수, 2026-12-21~). 맥이 만들어 암호 악수의 답으로 주고, 서버에는 해시만 알린다.
    /// 그 전에 등록한 폰은 다음에 붙을 때 만든다 (그때까지 그 폰은 중계로 못 붙는다: 같은 Wi-Fi에서 한 번 붙으면 받는다)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay_token: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    on: bool,
    port: Option<u16>,
    phones: Vec<Phone>,
    /// 중계 서버: 없음 = 기본(`DEFAULT_RELAY`), 빈 글 = 안 씀, 그 밖 = 직접 넣은 주소 (2026-12-17 전 파일에는 없다)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relay: Option<String>,
}

impl Saved {
    /// 쓸 중계 서버 주소 (안 쓰면 None)
    fn relay_url(&self) -> Option<String> {
        match self.relay.as_deref() {
            Some("") => None,
            Some(u) => Some(u.to_string()),
            None => Some(std::env::var("SKEIN_RELAY").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| DEFAULT_RELAY.into())),
        }
    }
}

/// 설정 화면에 보여 줄 것
#[derive(Serialize, Clone)]
pub struct Status {
    pub on: bool,
    pub port: Option<u16>,
    /// 폰이 찾아올 맥 주소들 (같은 Wi-Fi의 IPv4)
    pub addrs: Vec<String>,
    pub mac: String,
    pub phones: Vec<PhoneStatus>,
    /// QR이 살아 있으면 남은 초
    pub pairing: Option<u64>,
    pub error: Option<String>,
    pub relay: RelayStatus,
}

/// 밖에서도 연결 (중계 서버)
#[derive(Serialize, Clone)]
pub struct RelayStatus {
    /// 쓰기로 했다 (끄지 않았다)
    pub on: bool,
    pub url: String,
    /// 기본 서버가 아니다
    pub custom: bool,
    /// 지금 붙어 있으려는 중이다 (폰 연결이 켜져 있고 폰을 등록했거나 QR을 띄웠다)
    pub running: bool,
    /// 붙어 있다
    pub up: bool,
    pub error: Option<String>,
    /// 서버가 이 맥을 받지 않았다 (403, 허락된 맥 목록에 없음): 다시 붙지 않고 「내 중계 서버 만들기」를 안내한다
    pub refused: bool,
}

#[derive(Serialize, Clone)]
pub struct PhoneStatus {
    #[serde(flatten)]
    pub phone: Phone,
    pub online: bool,
    /// 중계 서버로 붙어 있다 (밖에서)
    pub relayed: bool,
    /// 지금 보고 있는 자리
    pub viewing: Option<String>,
}

struct Listening {
    stop: Arc<AtomicBool>,
    port: u16,
    _bonjour: Bonjour,
}

struct State {
    saved: Saved,
    private: Vec<u8>,
    public: Vec<u8>,
    pairing: Option<(String, Instant)>,
    listening: Option<Listening>,
    conns: HashMap<u64, Arc<Conn>>,
    error: Option<String>,
    /// 키퍼 지켜보기 스레드를 띄웠다 (하나만)
    watching: bool,
    /// 붙어 있는 중계 (없으면 안 씀)
    relay: Option<Arc<Relayed>>,
    /// 중계를 새로 띄울 때마다 늘린다 (예전 중계에서 늦게 온 알림은 버린다)
    relay_gen: u64,
    relay_up: bool,
    relay_error: Option<String>,
    relay_refused: bool,
}

pub struct Bridge {
    dir: PathBuf,
    state: Mutex<State>,
    next: AtomicU64,
    /// 폰이 자리에서 떨어졌다 (Skein 대화창이 크기를 다시 보낸다)
    left: Box<dyn Fn(&str) + Send + Sync>,
    /// 설정 화면이 다시 읽을 것이 생겼다 (폰이 붙거나 떨어지거나 등록됐다)
    changed: Box<dyn Fn() + Send + Sync>,
    /// 내 중계 서버 만들기 (한 번에 하나, 그만두기)
    setup: relay_setup::Setup,
}

impl Bridge {
    /// `dir` = `<앱 데이터>/mobile`. 켜 둔 채로 앱을 껐으면 다시 켠다.
    pub fn new(dir: PathBuf, left: impl Fn(&str) + Send + Sync + 'static, changed: impl Fn() + Send + Sync + 'static) -> Arc<Bridge> {
        let mut saved: Saved =
            std::fs::read(dir.join("phones.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // 폰은 한 대만 (2026-12-09, Orca처럼). 예전에 여러 대 등록했으면 마지막에 붙은 폰만 남긴다
        if saved.phones.len() > 1 {
            saved.phones.sort_by_key(|p| p.last);
            saved.phones.drain(..saved.phones.len() - 1);
        }
        let (private, public) = load_key(&dir);
        let on = saved.on;
        let b = Arc::new(Bridge {
            dir,
            state: Mutex::new(State {
                saved,
                private,
                public,
                pairing: None,
                listening: None,
                conns: HashMap::new(),
                error: None,
                watching: false,
                relay: None,
                relay_gen: 0,
                relay_up: false,
                relay_error: None,
                relay_refused: false,
            }),
            next: AtomicU64::new(1),
            left: Box::new(left),
            changed: Box::new(changed),
            setup: relay_setup::Setup::default(),
        });
        if on {
            let _ = b.set(true);
        }
        b
    }

    fn save(&self, st: &State) {
        let _ = std::fs::create_dir_all(&self.dir);
        let tmp = self.dir.join("phones.json.tmp");
        if let Ok(b) = serde_json::to_vec_pretty(&st.saved) {
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(&tmp, self.dir.join("phones.json"));
            }
        }
    }

    pub fn status(&self) -> Status {
        let st = self.state.lock_ok();
        let online: HashMap<&str, (bool, Option<String>)> = st
            .conns
            .values()
            .map(|c| (c.phone.as_str(), (c.relayed, c.attached.lock_ok().as_ref().map(|a| a.id.clone()))))
            .collect();
        let url = st.saved.relay_url();
        Status {
            on: st.listening.is_some(),
            port: st.listening.as_ref().map(|l| l.port),
            addrs: lan_addrs(),
            mac: mac_name(),
            phones: st
                .saved
                .phones
                .iter()
                .map(|p| {
                    let o = online.get(p.id.as_str());
                    PhoneStatus {
                        phone: Phone { relay_token: None, ..p.clone() },
                        online: o.is_some(),
                        relayed: o.is_some_and(|o| o.0),
                        viewing: o.and_then(|o| o.1.clone()),
                    }
                })
                .collect(),
            pairing: pairing_left(&st),
            error: st.error.clone(),
            relay: RelayStatus {
                on: url.is_some(),
                custom: st.saved.relay.as_deref().is_some_and(|u| !u.is_empty()),
                url: url.unwrap_or_else(|| DEFAULT_RELAY.into()),
                running: st.relay.is_some(),
                up: st.relay.is_some() && st.relay_up,
                error: st.relay.as_ref().and(st.relay_error.clone()),
                refused: st.relay.is_some() && st.relay_refused,
            },
        }
    }

    /// 중계 서버를 바꾼다: None = 기본, 빈 글 = 안 씀, 그 밖 = 그 주소 (ws:// · wss://)
    pub fn set_relay(self: &Arc<Self>, url: Option<String>) -> Result<Status, String> {
        let url = url.map(|u| u.trim().trim_end_matches('/').to_string());
        if let Some(u) = url.as_deref().filter(|u| !u.is_empty()) {
            if !relay_url_ok(u) {
                return Err("중계 서버 주소는 wss://로 시작해요 (ws://는 이 맥 안의 시험 서버만)".into());
            }
        }
        {
            let mut st = self.state.lock_ok();
            st.saved.relay = url.filter(|u| u != DEFAULT_RELAY);
            self.save(&st);
            self.sync_relay(&mut st);
        }
        (self.changed)();
        Ok(self.status())
    }

    /// 중계에 붙어 있을지 맞춘다: 폰 연결이 켜져 있고, 중계를 쓰고, 폰을 등록했거나 QR이 살아 있을 때만.
    /// (Skein만 쓰거나 폰이 없으면 중계 서버에 아무것도 가지 않는다)
    fn sync_relay(self: &Arc<Self>, st: &mut State) {
        let url = st.saved.relay_url();
        let want = st.listening.is_some() && url.is_some() && (!st.saved.phones.is_empty() || pairing_left(st).is_some());
        if want && st.relay.as_ref().is_some_and(|r| Some(&r.url) == url.as_ref()) {
            // 그대로 두어도 받아 줄 폰은 바뀌었을 수 있다 (등록 · QR · 지우기)
            self.sync_allow(st);
            return;
        }
        if let Some(old) = st.relay.take() {
            old.relay.stop();
            old.end_all();
        }
        st.relay_up = false;
        st.relay_error = None;
        st.relay_refused = false;
        let (true, Some(url)) = (want, url) else { return };
        st.relay_gen += 1;
        let gen = st.relay_gen;
        let me = Arc::downgrade(self);
        let token = relay::token(&st.private);
        let r = Relay::start(&url, &relay::room(&token), &token, move |e| {
            if let Some(b) = me.upgrade() {
                b.relay_event(gen, e);
            }
        });
        st.relay = Some(Arc::new(Relayed { relay: r, url, gen, now: Mutex::new(None) }));
        self.sync_allow(st);
    }

    /// 내 중계 서버 만들기: 내 Cloudflare 계정에 중계 서버를 올리고 이 맥만 허락한 뒤 그 주소로 바꾼다 (`relay_setup.rs`).
    /// 붙어 있어야 하는 때(폰을 등록했거나 QR을 띄움)면 새 서버에 붙을 때까지 기다린다: 방금 넣은 허락이 퍼지기 전에 붙으면
    /// 403을 받을 수 있어서 몇 번 다시 해 본다. 단계마다 `on`에 사람 말
    pub fn make_own_relay(self: &Arc<Self>, on: &dyn Fn(&str)) -> Result<Status, String> {
        let (dir, hash) = {
            let st = self.state.lock_ok();
            (relay_setup::dir_in(&self.dir), relay::hash(&relay::token(&st.private)))
        };
        let url = self.setup.run(&dir, &hash, on)?;
        self.set_relay(Some(url))?;
        if !self.state.lock_ok().relay.is_some() {
            return Ok(self.status());
        }
        on("새 서버에 붙어 보는 중");
        let until = Instant::now() + Duration::from_secs(90);
        let mut tries = 0;
        loop {
            {
                let mut st = self.state.lock_ok();
                if st.relay_up {
                    break;
                }
                if st.relay_refused && tries < 8 {
                    tries += 1;
                    if let Some(old) = st.relay.take() {
                        old.relay.stop();
                        old.end_all();
                    }
                    drop(st);
                    std::thread::sleep(Duration::from_secs(5));
                    let mut st = self.state.lock_ok();
                    self.sync_relay(&mut st);
                    continue;
                }
                if Instant::now() > until {
                    let why = st.relay_error.clone().unwrap_or_else(|| "답이 없어요".into());
                    return Err(format!("서버는 만들었는데 붙지 못했어요: {why}"));
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        (self.changed)();
        Ok(self.status())
    }

    /// 내 중계 서버 만들기를 그만둔다
    pub fn cancel_own_relay(&self) {
        self.setup.cancel();
    }

    /// 중계 서버가 받아 줄 폰을 알린다: 등록한 폰들의 토큰과 살아 있는 QR의 등록 토큰 (해시만)
    fn sync_allow(&self, st: &State) {
        let Some(link) = st.relay.as_ref() else { return };
        let phones: Vec<String> = st.saved.phones.iter().filter_map(|p| p.relay_token.as_deref()).map(relay::hash).collect();
        let pair = st.pairing.as_ref().zip(pairing_left(st)).map(|((code, _), left)| (relay::hash(&relay::pair_token(code)), left.max(1)));
        link.relay.allow(&phones, pair);
    }

    fn relay_event(self: &Arc<Self>, gen: u64, e: relay::Event) {
        let link = {
            let mut st = self.state.lock_ok();
            let Some(link) = st.relay.clone().filter(|r| r.gen == gen) else { return };
            match &e {
                relay::Event::Up => {
                    st.relay_up = true;
                    st.relay_error = None;
                }
                relay::Event::Down(why) => {
                    st.relay_up = false;
                    st.relay_error = Some(why.clone());
                }
                relay::Event::Full => st.relay_error = Some("오늘 중계 서버로 넘길 수 있는 양(1GB)을 다 썼어요. 같은 Wi-Fi에서는 그대로 돼요".into()),
                relay::Event::Refused(why) => {
                    st.relay_up = false;
                    st.relay_refused = true;
                    st.relay_error = Some(why.clone());
                }
                _ => {}
            }
            link
        };
        match e {
            relay::Event::Up | relay::Event::Full => (self.changed)(),
            relay::Event::Down(_) | relay::Event::Refused(_) => {
                link.end_all();
                (self.changed)();
            }
            relay::Event::Open(s) => {
                let (tx, rx) = mpsc::sync_channel(RELAY_QUEUE);
                if let Some((_, old)) = link.now.lock_ok().replace((s, tx)) {
                    drop(old);
                }
                let wire = Arc::new(RelayWire { link: link.clone(), s, rx: Mutex::new(rx) });
                let me = self.clone();
                std::thread::spawn(move || me.serve(wire));
            }
            relay::Event::Close(s) => link.end(s),
            relay::Event::Data(b) => {
                let mut now = link.now.lock_ok();
                if let Some((s, tx)) = now.as_ref() {
                    if tx.try_send(b).is_err() {
                        let s = *s;
                        now.take();
                        link.relay.kick(s);
                    }
                }
            }
        }
    }

    /// 켜고 끈다. 끄면 붙어 있던 폰도 끊는다 (중계에서도 내려온다).
    pub fn set(self: &Arc<Self>, on: bool) -> Result<Status, String> {
        {
            let mut st = self.state.lock_ok();
            st.saved.on = on;
            self.save(&st);
            if on && st.listening.is_none() {
                match self.listen(st.saved.port.unwrap_or(PORT), &hex(&st.public)) {
                    Ok(l) => {
                        st.saved.port = Some(l.port);
                        self.save(&st);
                        st.listening = Some(l);
                        st.error = None;
                        if !st.watching {
                            st.watching = true;
                            let me = self.clone();
                            std::thread::spawn(move || me.watch());
                        }
                    }
                    Err(e) => st.error = Some(format!("포트를 열지 못했어요: {e}")),
                }
            } else if !on {
                if let Some(l) = st.listening.take() {
                    l.stop.store(true, Ordering::SeqCst);
                    // 막혀 있는 accept를 깨운다
                    let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], l.port).into(), Duration::from_millis(300));
                }
                st.pairing = None;
                for c in st.conns.values() {
                    c.close();
                }
            }
            self.sync_relay(&mut st);
        }
        (self.changed)();
        Ok(self.status())
    }

    /// 폰을 등록할 QR에 넣을 주소: 맥 이름·주소·포트·공개 열쇠·한 번 쓰는 코드 (5분)·중계 서버. 꺼져 있으면 켠다.
    /// QR이 살아 있는 동안은 중계에도 붙어서 폰이 같은 Wi-Fi가 아니어도 등록된다.
    pub fn pair(self: &Arc<Self>) -> Result<String, String> {
        if self.state.lock_ok().listening.is_none() {
            self.set(true)?;
        }
        let qr = {
            let mut st = self.state.lock_ok();
            let port =
                st.listening.as_ref().map(|l| l.port).ok_or_else(|| st.error.clone().unwrap_or_else(|| "포트를 열지 못했어요".into()))?;
            let addrs = lan_addrs();
            let relay = st.saved.relay_url();
            if addrs.is_empty() && relay.is_none() {
                return Err("이 맥이 Wi-Fi(또는 유선)에 연결돼 있지 않아요".into());
            }
            let code = hex(&random(16));
            st.pairing = Some((code.clone(), Instant::now() + PAIR_FOR));
            self.sync_relay(&mut st);
            // 중계 서버와 그 방 (방 이름은 맥 토큰에서: 폰이 맥 열쇠로 만들 수 없다)
            let r = relay
                .map(|u| format!("&r={}&m={}", url_encode(&u), relay::room(&relay::token(&st.private))))
                .unwrap_or_default();
            format!("skein://pair?v=1&n={}&a={}&p={port}&k={}&c={code}{r}", url_encode(&mac_name()), addrs.join(","), hex(&st.public))
        };
        // QR이 만료되면 (폰을 등록하지 않았으면) 중계에서 내려온다
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            std::thread::sleep(PAIR_FOR + Duration::from_secs(1));
            if let Some(b) = me.upgrade() {
                let mut st = b.state.lock_ok();
                b.sync_relay(&mut st);
                drop(st);
                (b.changed)();
            }
        });
        (self.changed)();
        Ok(qr)
    }

    /// 그 폰을 지운다 (붙어 있으면 끊는다)
    pub fn forget(self: &Arc<Self>, id: &str) {
        {
            let mut st = self.state.lock_ok();
            st.saved.phones.retain(|p| p.id != id);
            self.save(&st);
            for c in st.conns.values().filter(|c| c.phone == id) {
                c.close();
            }
            self.sync_relay(&mut st);
        }
        (self.changed)();
    }

    fn listen(self: &Arc<Self>, port: u16, public: &str) -> std::io::Result<Listening> {
        let l = TcpListener::bind(("0.0.0.0", port)).or_else(|_| TcpListener::bind(("0.0.0.0", 0)))?;
        let port = l.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let me = self.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                if quit.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(s) = s {
                    let me = me.clone();
                    std::thread::spawn(move || {
                        if let Ok(w) = TcpWire::new(s) {
                            me.serve(Arc::new(w));
                        }
                    });
                }
            }
        });
        Ok(Listening { stop, port, _bonjour: Bonjour::register(&mac_name(), port, &public[..public.len().min(16)]) })
    }

    /// 자리가 생기거나 끝나거나 상태가 바뀌면 붙어 있는 폰들에 목록을 보낸다. 키퍼가 없으면 3초마다 다시 본다.
    fn watch(self: Arc<Self>) {
        loop {
            let me = self.clone();
            let _ = keep::watch(&move || me.broadcast());
            std::thread::sleep(Duration::from_secs(3));
            if self.state.lock_ok().conns.is_empty() {
                // 폰이 없으면 키퍼를 붙잡지 않게 천천히 (키퍼는 지켜보는 것이 없으면 스스로 끝난다)
                std::thread::sleep(Duration::from_secs(7));
            }
        }
    }

    fn broadcast(&self) {
        let conns: Vec<Arc<Conn>> = self.state.lock_ok().conns.values().cloned().collect();
        if conns.is_empty() {
            return;
        }
        let msg = json!({ "t": "panes", "panes": panes() });
        for c in conns {
            c.json(&msg);
        }
    }

    /// 등록된 폰이면 들인다. 처음 보는 폰은 QR의 코드가 맞아야 등록한다.
    fn admit(self: &Arc<Self>, key: &[u8], name: &str, code: Option<&str>) -> Result<Phone, String> {
        let mut st = self.state.lock_ok();
        let key = hex(key);
        if let Some(p) = st.saved.phones.iter_mut().find(|p| p.key == key) {
            p.last = now();
            // 중계 토큰을 받기 전에 등록한 폰이면 지금 만든다
            let fresh = p.relay_token.is_none();
            if fresh {
                p.relay_token = Some(hex(&random(32)));
            }
            let p = p.clone();
            self.save(&st);
            if fresh {
                self.sync_allow(&st);
            }
            return Ok(p);
        }
        let Some(code) = code else {
            return Err("이 폰은 등록되지 않았어요. Skein 설정 › 폰 연결에서 QR을 띄워 다시 찍어 주세요".into());
        };
        match &st.pairing {
            Some((want, until)) if want == code && Instant::now() < *until => {}
            Some((want, _)) if want == code => return Err("QR이 만료됐어요 (5분). Skein에서 QR을 다시 띄워 주세요".into()),
            _ => return Err("QR이 맞지 않아요. Skein에서 지금 띄운 QR을 찍어 주세요".into()),
        }
        st.pairing = None;
        // 폰은 한 대만: 새 폰을 등록하면 전에 등록한 폰은 지우고 그 연결도 끊는다
        st.saved.phones.clear();
        for c in st.conns.values() {
            c.close();
        }
        let name: String = name.chars().take(40).collect();
        let p = Phone {
            id: hex(&random(4)),
            name: if name.trim().is_empty() { "폰".into() } else { name },
            key,
            added: now(),
            last: now(),
            relay_token: Some(hex(&random(32))),
        };
        st.saved.phones.push(p.clone());
        self.save(&st);
        self.sync_relay(&mut st);
        Ok(p)
    }

    /// 폰 하나와의 연결 (같은 Wi-Fi의 TCP 또는 중계 세션): 악수 → 목록 보내기 → 끊길 때까지 받기
    fn serve(self: Arc<Self>, wire: Arc<dyn Wire>) {
        let (private, relay) = {
            let st = self.state.lock_ok();
            (st.private.clone(), st.saved.relay_url().map(|u| (u, relay::room(&relay::token(&st.private)))))
        };
        let relay = relay.as_ref().map(|(u, r)| (u.as_str(), r.as_str()));
        let (noise, phone) = match handshake(&*wire, &private, relay, |key, hello| {
            self.admit(key, hello["name"].as_str().unwrap_or_default(), hello["code"].as_str())
        }) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("폰 연결을 받지 않았어요: {e}");
                return;
            }
        };
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::sync_channel::<(u64, Vec<u8>)>(OUT_QUEUE);
        let conn = Arc::new(Conn {
            phone: phone.id.clone(),
            relayed: wire.relayed(),
            wire,
            out: Mutex::new(Out { noise, buf: vec![0u8; MAX_MSG] }),
            attached: Mutex::new(None),
            gen: AtomicU64::new(0),
            tx,
            put: Mutex::new(None),
        });
        {
            let mut st = self.state.lock_ok();
            // 연결도 하나만: 남아 있는 연결은 같은 폰이 끊긴 줄 모르고 남긴 것이라 닫는다
            for c in st.conns.values() {
                c.close();
            }
            st.conns.insert(id, conn.clone());
        }
        (self.changed)();
        // 화면 출력: 밀려 있는 것을 모아서 보낸다. 연결이 끝나 Conn이 사라지면 줄이 닫혀서 이 스레드도 끝난다.
        let weak: Weak<Conn> = Arc::downgrade(&conn);
        std::thread::spawn(move || {
            while let Ok((gen, mut data)) = rx.recv() {
                let Some(sender) = weak.upgrade() else { return };
                while data.len() < OUT_CHUNK {
                    match rx.try_recv() {
                        Ok((g, more)) if g == gen => data.extend_from_slice(&more),
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
                if gen != sender.gen.load(Ordering::SeqCst) {
                    continue;
                }
                for part in data.chunks(OUT_CHUNK) {
                    let mut msg = Vec::with_capacity(part.len() + 1);
                    msg.push(OUT);
                    msg.extend_from_slice(part);
                    if sender.send(&msg).is_err() {
                        sender.close();
                        return;
                    }
                }
            }
        });
        conn.json(&json!({ "t": "panes", "panes": panes() }));
        self.read_loop(&conn);
        let left = conn.detach();
        conn.close();
        self.state.lock_ok().conns.remove(&id);
        if let Some(pane) = left {
            (self.left)(&pane);
        }
        (self.changed)();
    }

    fn read_loop(self: &Arc<Self>, conn: &Arc<Conn>) {
        let mut plain = vec![0u8; MAX_MSG];
        loop {
            let Ok(frame) = conn.wire.recv(IDLE) else { return };
            let n = match conn.out.lock_ok().noise.read_message(&frame, &mut plain) {
                Ok(n) => n,
                Err(_) => return,
            };
            let Ok(v) = serde_json::from_slice::<Value>(&plain[..n]) else { continue };
            self.handle(conn, &v);
        }
    }

    fn handle(self: &Arc<Self>, conn: &Arc<Conn>, v: &Value) {
        let num = |k: &str, d: u64| v[k].as_u64().unwrap_or(d).clamp(4, 500) as u16;
        match v["op"].as_str().unwrap_or_default() {
            "attach" => {
                let id = v["id"].as_str().unwrap_or_default().to_string();
                let before = conn.detach();
                if let Some(p) = before.filter(|p| *p != id) {
                    (self.left)(&p);
                }
                let info = keep::list().ok().and_then(|l| l.into_iter().find(|p| p.id == id));
                let Some(info) = info else {
                    return conn.json(&json!({ "t": "error", "error": "그 자리가 없어요" }));
                };
                let gen = conn.gen.fetch_add(1, Ordering::SeqCst) + 1;
                let (tx, slow, end, ended, behind) = (conn.tx.clone(), conn.clone(), conn.clone(), id.clone(), id.clone());
                let attached = keep::attach(
                    &id,
                    num("rows", 40),
                    num("cols", 50),
                    v["dark"].as_bool().unwrap_or(true),
                    move |data| {
                        // 폰이 못 따라와서 줄이 차면 이 붙기는 버린다 (폰이 ended를 받고 다시 붙는다: 지금 화면부터)
                        if tx.try_send((gen, data)).is_err() && slow.gen.load(Ordering::SeqCst) == gen && slow.detach().is_some() {
                            slow.json(&json!({ "t": "ended", "id": behind, "slow": true }));
                        }
                    },
                    move || {
                        if end.gen.load(Ordering::SeqCst) == gen {
                            end.attached.lock_ok().take();
                            end.json(&json!({ "t": "ended", "id": ended }));
                        }
                    },
                );
                match attached {
                    Ok(a) => {
                        *conn.attached.lock_ok() = Some(Att { id: id.clone(), keep: a });
                        if info.status == "done" {
                            let _ = keep::seen(&id);
                        }
                        conn.json(&json!({ "t": "attached", "id": id }));
                    }
                    Err(e) => conn.json(&json!({ "t": "error", "error": e })),
                }
                (self.changed)();
            }
            "detach" => {
                if let Some(p) = conn.detach() {
                    (self.left)(&p);
                }
                (self.changed)();
            }
            "input" => conn.input(v["data"].as_str().unwrap_or_default().as_bytes()),
            "send" => {
                // 글을 넣고 조금 뒤에 Enter (한 번에 보내면 에이전트가 붙여넣기로 보고 Enter를 줄바꿈으로 넣는다)
                let text: String = v["text"].as_str().unwrap_or_default().replace(['\r', '\n'], " ");
                if !text.is_empty() {
                    conn.input(text.as_bytes());
                    std::thread::sleep(Duration::from_millis(150));
                }
                conn.input(b"\r");
            }
            "answer" => conn.input(if v["yes"].as_bool() == Some(true) { b"\r" } else { b"\x1b" }),
            "resize" => {
                if let Some(a) = conn.attached.lock_ok().as_mut() {
                    a.keep.resize(num("rows", 40), num("cols", 50));
                }
            }
            "ping" => conn.json(&json!({ "t": "pong" })),
            // ── 2026-12-17 폰 점검: 붙지 않고 쓰는 것 (`can`). 답에 폰이 준 `q`를 넣는다 ──
            "chat" => {
                let id = v["id"].as_str().unwrap_or_default();
                let have = v["have"].as_u64().unwrap_or(0) as usize;
                let chat = slot(id).map(|p| read_chat(&p, have, v["epoch"].as_u64().unwrap_or(0))).unwrap_or_default();
                conn.json(&json!({ "t": "chat", "q": v["q"], "id": id, "chat": chat }));
            }
            "older" => {
                let id = v["id"].as_str().unwrap_or_default();
                let before = v["before"].as_u64().unwrap_or(0);
                let older = slot(id)
                    .and_then(|p| {
                        let s = p.session.as_deref()?;
                        Some(if p.kind == "codex" {
                            crate::chat::older_codex(s, &p.cwd, before)
                        } else {
                            crate::chat::older(s, &p.cwd, before)
                        })
                    })
                    .unwrap_or_default();
                conn.json(&json!({ "t": "older", "q": v["q"], "id": id, "older": older }));
            }
            "say" => {
                let id = v["id"].as_str().unwrap_or_default();
                let files: Vec<String> = v["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|f| f.as_str())
                    .filter(|f| received(f))
                    .map(String::from)
                    .collect();
                let r = match slot(id) {
                    Some(p) if keep::is_keep(id) && p.busy => {
                        crate::prompt::send(id, p.kind == "codex", v["text"].as_str().unwrap_or_default(), &files)
                    }
                    _ => Err("그 에이전트가 없어요".to_string()),
                };
                conn.json(&json!({ "t": "ok", "q": v["q"], "error": r.err() }));
            }
            "stop" => {
                let id = v["id"].as_str().unwrap_or_default();
                let r = if keep::is_keep(id) { keep::write(id, "\x1b") } else { Err("그 자리가 없어요".into()) };
                conn.json(&json!({ "t": "ok", "q": v["q"], "error": r.err() }));
            }
            "choices" => {
                let id = v["id"].as_str().unwrap_or_default();
                let window = if keep::is_keep(id) { crate::prompt::window_of(id).ok().flatten() } else { None };
                let slot = window.as_ref().and_then(|_| slot(id));
                conn.json(&json!({
                    "t": "choices", "q": v["q"], "id": id,
                    "choices": window.as_ref().map(|w| w.choices.as_slice()).unwrap_or_default(),
                    // 2026-12-21 전의 폰 앱이 보는 것: 대화 기록에서 결과를 기다리는 도구
                    "tool": slot.as_ref().and_then(|p| waiting(p).pop()),
                    "asked": slot.as_ref().zip(window.as_ref()).map(|(p, w)| asked(&w.asked, waiting(p))),
                    "free": window.as_ref().and_then(|w| w.free),
                    "multi": window.as_ref().is_some_and(|w| w.multi),
                }));
            }
            "pick" | "refuse" => {
                let id = v["id"].as_str().unwrap_or_default();
                let r = if !keep::is_keep(id) {
                    Err("그 자리가 없어요".to_string())
                } else if v["op"] == "pick" {
                    let n = v["n"].as_u64().unwrap_or(0) as usize;
                    let text = v["text"].as_str().unwrap_or_default();
                    match v["say"].as_str() {
                        Some(say) => crate::prompt::pick_with(id, n, text, say),
                        None => crate::prompt::pick(id, n, text),
                    }
                } else {
                    crate::prompt::refuse(id)
                };
                conn.json(&json!({ "t": "ok", "q": v["q"], "error": r.err() }));
            }
            "seen" => {
                let id = v["id"].as_str().unwrap_or_default();
                let r = match slot(id) {
                    Some(p) if p.status == "done" => keep::seen(id),
                    Some(_) => Ok(()),
                    None => Err("그 자리가 없어요".into()),
                };
                conn.json(&json!({ "t": "ok", "q": v["q"], "error": r.err() }));
            }
            "lines" => {
                let mut lines = serde_json::Map::new();
                for p in keep::list().unwrap_or_default() {
                    if is_agent(&p) && matches!(p.status.as_str(), "working" | "blocked") {
                        if let Some(l) = last_line(&p) {
                            lines.insert(p.id, json!(l));
                        }
                    }
                }
                conn.json(&json!({ "t": "lines", "q": v["q"], "lines": lines }));
            }
            "put" => {
                let r = take_part(conn, v);
                conn.json(&match r {
                    Ok(path) => json!({ "t": "put", "q": v["q"], "path": path }),
                    Err(e) => json!({ "t": "put", "q": v["q"], "error": e }),
                });
            }
            _ => {}
        }
    }
}

/// 키퍼의 자리 하나
fn slot(id: &str) -> Option<keep::Info> {
    keep::list().ok()?.into_iter().find(|p| p.id == id)
}

/// 에이전트의 대화 기록을 말풍선 줄로 (맥 채팅 보기의 `agent_chat`과 같다, 따라 읽기도 같이 쓴다)
fn read_chat(p: &keep::Info, have: usize, epoch: u64) -> crate::chat::Chat {
    match (p.session.as_deref(), p.kind.as_str()) {
        (Some(s), "codex") => crate::chat::read_codex(s, &p.cwd, have, epoch),
        (Some(s), "claude") => crate::chat::read(s, &p.cwd, have, epoch),
        _ => crate::chat::Chat::default(),
    }
}

/// 자리의 앞에 에이전트가 떠 있다 (아니면 터미널)
fn is_agent(p: &keep::Info) -> bool {
    p.busy && p.kind != "shell"
}

/// 대화 기록에서 결과를 기다리는 도구들, 앞에서부터
fn waiting(p: &keep::Info) -> Vec<crate::chat::Tool> {
    match (p.session.as_deref(), p.kind.as_str()) {
        (Some(s), "claude" | "codex") => crate::chat::waiting(&p.kind, s, &p.cwd),
        _ => vec![],
    }
}

/// 허락 · 고르기 창이 묻는 것. 창에 보인 글이 먼저다: 나란히 부른 명령 가운데 지금 묻는 것, 팀원이 부른 허락(팀장의 대화
/// 기록에는 없다)도 맞게. 명령은 화면에서 창 폭에 맞춰 접혀 있어서 대화 기록에 같은 명령이 있으면 그 글을 쓴다.
/// 창에서 못 읽었으면 (Codex) 대화 기록에서 기다리는 도구
fn asked(seen: &crate::prompt::Asked, mut waiting: Vec<crate::chat::Tool>) -> crate::prompt::Asked {
    let squash = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let mut a = seen.clone();
    if a.what.is_empty() && a.mono {
        let shown = squash(&a.text);
        if let Some(t) = waiting.into_iter().find(|t| !t.cmd.is_empty() && squash(&t.cmd) == shown) {
            a.text = t.cmd;
        }
    } else if a.text.is_empty() {
        if let Some(t) = waiting.pop() {
            let what = match (t.cmd.is_empty(), t.group.as_str()) {
                (false, _) => "",
                (_, "write") => "파일 고치기",
                (_, "read") => "파일 읽기",
                (_, "web") => "웹 열기",
                _ => t.name.as_str(),
            };
            a = crate::prompt::Asked { what: what.into(), text: if t.cmd.is_empty() { t.target } else { t.cmd }, mono: true };
        }
    }
    a
}

/// 목록의 둘째 줄: 허락 · 고르기 창이면 묻는 것, 일하는 중이면 지금 하는 일, 아니면 마지막 답
fn last_line(p: &keep::Info) -> Option<crate::chat::Last> {
    if p.status == "blocked" && keep::is_keep(&p.id) {
        if let Ok(Some(w)) = crate::prompt::window_of(&p.id) {
            let a = asked(&w.asked, waiting(p));
            // 명령이면 알맹이 한 줄 (전체는 들어가서 허락 카드에)
            let line = if a.mono { crate::chat::gist(&a.text) } else { a.text.lines().next().unwrap_or_default().trim() };
            if !line.is_empty() {
                return Some(crate::chat::Last { text: line.chars().take(160).collect(), mono: a.mono });
            }
        }
    }
    match (p.session.as_deref(), p.kind.as_str()) {
        (Some(s), "claude" | "codex") => crate::chat::last(&p.kind, s, &p.cwd, matches!(p.status.as_str(), "working" | "blocked")),
        _ => None,
    }
}

/// 폰이 보낸 사진을 두는 곳 (`~/Library/Caches/com.neatkyu.skein/phone`: 빈칸 없는 경로라 붙여 넣기 쉽다).
/// `SKEIN_PHONE_INBOX`가 있으면 거기 (시험이 사용자 캐시 폴더에 쓰지 않게)
fn inbox() -> Option<PathBuf> {
    let dir = match std::env::var_os("SKEIN_PHONE_INBOX") {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from(std::env::var_os("HOME")?).join("Library/Caches/com.neatkyu.skein/phone"),
    };
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// 폰에서 받은 사진 파일이다 (say의 files는 이것만 붙여 넣는다)
fn received(path: &str) -> bool {
    let p = Path::new(path);
    inbox().is_some_and(|d| p.parent() == Some(d.as_path())) && p.file_name().is_some_and(|n| !n.is_empty()) && p.is_file()
}

/// 사진 이름: 영문 · 숫자 · `.-_`만 남긴다 (경로로 붙여 넣는다)
fn safe_name(name: &str) -> String {
    let base = Path::new(name).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let s: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let s = s.trim_start_matches('.');
    // 길면 끝(확장자 쪽)을 남긴다
    let s: String = s.chars().skip(s.chars().count().saturating_sub(60)).collect();
    let s = if s.is_empty() { "photo".to_string() } else { s };
    if s.contains('.') { s } else { format!("{s}.jpg") }
}

/// 사진 한 조각 (`put {seq, name, data, last}`): 0번이면 새 파일 (오래된 것은 지운다). 마지막 조각이면 다 받은 파일 경로
fn take_part(conn: &Conn, v: &Value) -> Result<Option<String>, String> {
    let seq = v["seq"].as_u64().unwrap_or(0);
    let data = unbase64(v["data"].as_str().unwrap_or_default()).ok_or("사진 조각을 읽지 못했어요")?;
    let mut put = conn.put.lock_ok();
    if seq == 0 {
        if let Some(old) = put.take() {
            let _ = std::fs::remove_file(old.path);
        }
        let dir = inbox().ok_or("사진을 둘 폴더를 만들지 못했어요")?;
        tidy(&dir);
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let path = dir.join(format!("{ms}-{}", safe_name(v["name"].as_str().unwrap_or_default())));
        let file = std::fs::File::create(&path).map_err(|e| format!("사진을 저장하지 못했어요 ({e})"))?;
        *put = Some(Put { path, file, size: 0, next: 0 });
    }
    let wrote = match put.as_mut() {
        None => return Err("사진을 처음부터 다시 보내 주세요".into()),
        Some(p) if seq != p.next => Err("사진 조각 차례가 어긋났어요. 다시 보내 주세요".to_string()),
        Some(p) if p.size + data.len() > MAX_PUT => Err(format!("사진이 너무 커요 ({}MB까지)", MAX_PUT >> 20)),
        Some(p) => match p.file.write_all(&data) {
            Ok(()) => {
                p.size += data.len();
                p.next += 1;
                Ok(())
            }
            Err(e) => Err(format!("사진을 저장하지 못했어요 ({e})")),
        },
    };
    // 실패하면 반쯤 받은 파일은 지운다 (폰은 처음부터 다시 보낸다)
    if let Err(why) = wrote {
        if let Some(p) = put.take() {
            let _ = std::fs::remove_file(p.path);
        }
        return Err(why);
    }
    if v["last"].as_bool() != Some(true) {
        return Ok(None);
    }
    let p = put.take().expect("받는 중인 사진");
    Ok(Some(p.path.to_string_lossy().into_owned()))
}

/// 받은 지 `PUT_DAYS`일 넘은 사진을 지운다
fn tidy(dir: &Path) {
    let old = SystemTime::now() - Duration::from_secs(PUT_DAYS * 24 * 3600);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < old) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// base64 (표준 글자표, 끝의 `=` 있어도 없어도)
fn unbase64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let b = s.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(b.len() * 3 / 4);
    for chunk in b.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        match chunk.len() {
            4 => out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]),
            3 => out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8]),
            2 => out.push((n >> 16) as u8),
            _ => return None,
        }
    }
    Some(out)
}

/// 받는 중인 사진 하나
struct Put {
    path: PathBuf,
    file: std::fs::File,
    size: usize,
    /// 다음에 올 조각 번호
    next: u64,
}

struct Out {
    noise: snow::TransportState,
    buf: Vec<u8>,
}

/// 폰과 이어진 줄 하나: 같은 Wi-Fi의 TCP 연결, 또는 중계 서버를 거친 세션. Noise 메시지를 하나씩 주고받는다.
trait Wire: Send + Sync {
    fn send(&self, msg: &[u8]) -> std::io::Result<()>;
    /// 메시지 하나. `wait` 안에 안 오거나 끊겼으면 오류 (그 연결은 끝낸다)
    fn recv(&self, wait: Duration) -> std::io::Result<Vec<u8>>;
    /// 끊는다 (막혀 있는 send · recv도 깨운다)
    fn close(&self);
    fn relayed(&self) -> bool;
}

/// 같은 Wi-Fi: [길이 2바이트][메시지] 틀
struct TcpWire {
    read: Mutex<TcpStream>,
    write: Mutex<TcpStream>,
    /// 끊을 때만 쓰는 같은 소켓 (보내는 쪽이 잠금을 쥐고 막혀 있어도 끊을 수 있게)
    ctl: TcpStream,
}

impl TcpWire {
    fn new(s: TcpStream) -> std::io::Result<TcpWire> {
        s.set_nodelay(true)?;
        s.set_write_timeout(Some(Duration::from_secs(20)))?;
        Ok(TcpWire { read: Mutex::new(s.try_clone()?), write: Mutex::new(s.try_clone()?), ctl: s })
    }
}

impl Wire for TcpWire {
    fn send(&self, msg: &[u8]) -> std::io::Result<()> {
        write_frame(&mut *self.write.lock_ok(), msg)
    }
    fn recv(&self, wait: Duration) -> std::io::Result<Vec<u8>> {
        let mut r = self.read.lock_ok();
        r.set_read_timeout(Some(wait))?;
        read_frame(&mut *r)
    }
    fn close(&self) {
        let _ = self.ctl.shutdown(std::net::Shutdown::Both);
    }
    fn relayed(&self) -> bool {
        false
    }
}

/// 중계 서버에 붙어 있는 동안: 지금 세션(폰은 한 번에 하나)과 그 세션에 폰이 보낸 메시지 줄
struct Relayed {
    relay: Arc<Relay>,
    url: String,
    gen: u64,
    now: Mutex<Option<(u32, mpsc::SyncSender<Vec<u8>>)>>,
}

impl Relayed {
    /// 그 세션을 끝낸다 (줄을 닫아 그 세션의 `recv`가 깨어난다)
    fn end(&self, s: u32) {
        let mut now = self.now.lock_ok();
        if now.as_ref().is_some_and(|(n, _)| *n == s) {
            now.take();
        }
    }
    fn end_all(&self) {
        self.now.lock_ok().take();
    }
}

/// 중계 서버를 거친 세션 하나
struct RelayWire {
    link: Arc<Relayed>,
    s: u32,
    rx: Mutex<mpsc::Receiver<Vec<u8>>>,
}

impl Wire for RelayWire {
    fn send(&self, msg: &[u8]) -> std::io::Result<()> {
        self.link.relay.send(self.s, msg)
    }
    fn recv(&self, wait: Duration) -> std::io::Result<Vec<u8>> {
        self.rx.lock_ok().recv_timeout(wait).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => std::io::ErrorKind::TimedOut.into(),
            mpsc::RecvTimeoutError::Disconnected => std::io::ErrorKind::ConnectionAborted.into(),
        })
    }
    fn close(&self) {
        self.link.end(self.s);
        self.link.relay.kick(self.s);
    }
    fn relayed(&self) -> bool {
        true
    }
}

struct Att {
    id: String,
    keep: keep::Attached,
}

struct Conn {
    phone: String,
    /// 중계 서버로 붙었다 (밖에서)
    relayed: bool,
    wire: Arc<dyn Wire>,
    /// 암호 상태: 잠근 채로 암호화하고 보낸다 (Noise는 보낸 차례대로 풀어야 한다)
    out: Mutex<Out>,
    attached: Mutex<Option<Att>>,
    /// 붙기 번호: 예전 붙기에서 늦게 온 출력·끝남은 버린다
    gen: AtomicU64,
    tx: mpsc::SyncSender<(u64, Vec<u8>)>,
    /// 폰이 보내는 중인 사진 (`put`)
    put: Mutex<Option<Put>>,
}

impl Conn {
    fn send(&self, plain: &[u8]) -> std::io::Result<()> {
        let mut o = self.out.lock_ok();
        let Out { noise, buf } = &mut *o;
        let n = noise.write_message(plain, buf).map_err(std::io::Error::other)?;
        self.wire.send(&buf[..n])
    }

    /// 메시지 하나에 안 들어가는 글: `PART` 조각들 + `PART_END` 조각. 다 보낼 때까지 잠가서 다른 메시지가 끼지 않는다
    fn send_parts(&self, plain: &[u8]) -> std::io::Result<()> {
        let mut o = self.out.lock_ok();
        let Out { noise, buf } = &mut *o;
        let parts = plain.len().div_ceil(OUT_CHUNK);
        let mut msg = Vec::with_capacity(OUT_CHUNK + 1);
        for (i, part) in plain.chunks(OUT_CHUNK).enumerate() {
            msg.clear();
            msg.push(if i + 1 == parts { PART_END } else { PART });
            msg.extend_from_slice(part);
            let n = noise.write_message(&msg, buf).map_err(std::io::Error::other)?;
            self.wire.send(&buf[..n])?;
        }
        Ok(())
    }

    fn json(&self, v: &Value) {
        let s = v.to_string();
        let sent = if s.len() <= MAX_PLAIN { self.send(s.as_bytes()) } else { self.send_parts(s.as_bytes()) };
        if sent.is_err() {
            self.close();
        }
    }

    fn input(&self, data: &[u8]) {
        if let Some(a) = self.attached.lock_ok().as_mut() {
            let _ = a.keep.input(data);
        }
    }

    /// 붙기를 끝낸다. 붙어 있던 자리 id
    fn detach(&self) -> Option<String> {
        self.gen.fetch_add(1, Ordering::SeqCst);
        let a = self.attached.lock_ok().take()?;
        a.keep.close();
        Some(a.id)
    }

    fn close(&self) {
        self.wire.close();
    }
}

fn read_frame(r: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut head = [0u8; 2];
    r.read_exact(&mut head)?;
    let mut b = vec![0u8; u16::from_be_bytes(head) as usize];
    r.read_exact(&mut b)?;
    Ok(b)
}

fn write_frame(w: &mut impl Write, b: &[u8]) -> std::io::Result<()> {
    w.write_all(&(b.len() as u16).to_be_bytes())?;
    w.write_all(b)?;
    w.flush()
}

/// Noise IK 응답 쪽. 첫 메시지의 내용(JSON: name, code)과 폰 공개 열쇠로 `admit`이 들일지 정한다. 거절해도 이유는 암호화해서 보낸다.
/// 답에 중계 서버 주소 · 방 · 그 폰의 중계 토큰을 넣어 폰이 다음부터 밖에서도 붙을 곳을 안다 (안 쓰면 relay null).
fn handshake(
    wire: &dyn Wire,
    private: &[u8],
    relay: Option<(&str, &str)>,
    admit: impl FnOnce(&[u8], &Value) -> Result<Phone, String>,
) -> Result<(snow::TransportState, Phone), String> {
    let e = |e: snow::Error| e.to_string();
    let mut hs = snow::Builder::new(NOISE.parse().map_err(e)?)
        .local_private_key(private)
        .map_err(e)?
        .prologue(PROLOGUE)
        .map_err(e)?
        .build_responder()
        .map_err(e)?;
    let first = wire.recv(Duration::from_secs(10)).map_err(|e| e.to_string())?;
    let mut plain = vec![0u8; MAX_MSG];
    let n = hs.read_message(&first, &mut plain).map_err(e)?;
    let hello: Value = serde_json::from_slice(&plain[..n]).unwrap_or_default();
    let key = hs.get_remote_static().ok_or("폰 열쇠가 없어요")?.to_vec();
    let verdict = admit(&key, &hello);
    let reply = match &verdict {
        Ok(p) => json!({
            "ok": true, "mac": mac_name(), "phone": p.id, "can": CAN,
            "relay": relay.map(|r| r.0), "room": relay.map(|r| r.1), "token": relay.and(p.relay_token.as_deref()),
        }),
        Err(err) => json!({ "ok": false, "error": err }),
    };
    let mut out = vec![0u8; MAX_MSG];
    let n = hs.write_message(reply.to_string().as_bytes(), &mut out).map_err(e)?;
    wire.send(&out[..n]).map_err(|e| e.to_string())?;
    let phone = verdict?;
    Ok((hs.into_transport_mode().map_err(e)?, phone))
}

/// 맥 열쇠: 처음이면 만들어 둔다 (비밀 32바이트 + 공개 32바이트, 나만 읽게)
fn load_key(dir: &Path) -> (Vec<u8>, Vec<u8>) {
    let file = dir.join("key");
    if let Ok(b) = std::fs::read(&file) {
        if b.len() == 64 {
            return (b[..32].to_vec(), b[32..].to_vec());
        }
    }
    let kp = snow::Builder::new(NOISE.parse().expect("Noise 이름")).generate_keypair().expect("열쇠를 만들어요");
    let _ = std::fs::create_dir_all(dir);
    let mut b = kp.private.clone();
    b.extend_from_slice(&kp.public);
    use std::os::unix::fs::OpenOptionsExt;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&file) {
        let _ = f.write_all(&b);
    }
    (kp.private, kp.public)
}

/// 폰에 보낼 자리 목록 (에이전트가 앞에 떠 있는 자리 = 에이전트, 나머지 = 터미널)
fn panes() -> Vec<Value> {
    let home = std::env::var("HOME").unwrap_or_default();
    keep::list()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let agent = is_agent(&p);
            let folder = if p.cwd == home {
                "홈 (~)".to_string()
            } else {
                Path::new(&p.cwd).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| p.cwd.clone())
            };
            let kind = p.name.clone().unwrap_or_else(|| kind_name(&p.kind));
            // 막 띄워서 제목이 비었거나 띄운 명령 그대로면 "폴더 · Claude". 앞의 상태 글자(✳·◐ …)는 맥 목록처럼 뗀다
            let title = crate::office::strip_title(&p.kind, &p.title);
            let title = title.as_str();
            let launched = title.is_empty() || title.starts_with(&p.kind) || !agent && title.contains('@');
            let name = if !agent {
                p.program.clone().map(|g| format!("{folder} · {g}")).unwrap_or_else(|| folder.clone())
            } else if launched {
                format!("{folder} · {kind}")
            } else {
                title.to_string()
            };
            let mut v = json!({
                "id": p.id, "kind": p.kind, "name": name, "folder": folder, "cwd": p.cwd, "status": p.status,
                "agent": agent, "program": p.program, "started": p.started,
            });
            if p.bg > 0 {
                v["bg"] = json!(p.bg);
            }
            if let Some(l) = agent.then(|| last_line(&p)).flatten() {
                v["last"] = json!(l.text);
                if l.mono {
                    v["mono"] = json!(true);
                }
            }
            v
        })
        .collect()
}

fn kind_name(kind: &str) -> String {
    match kind {
        "claude" => "Claude".into(),
        "codex" => "Codex".into(),
        "shell" => "터미널".into(),
        k => {
            let mut c = k.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

/// 맥 이름 (시스템 설정 › 일반 › 정보의 이름)
fn mac_name() -> String {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(computer_name).clone()
}

fn computer_name() -> String {
    std::process::Command::new("/usr/sbin/scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Mac".into())
}

/// 같은 네트워크의 폰이 찾아올 IPv4 주소들 (사설 주소만, Wi-Fi·유선 en*을 먼저)
pub fn lan_addrs() -> Vec<String> {
    let mut out: Vec<(bool, String)> = Vec::new();
    unsafe {
        let mut ifa: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut ifa) != 0 {
            return Vec::new();
        }
        let mut p = ifa;
        while !p.is_null() {
            let i = &*p;
            p = i.ifa_next;
            if i.ifa_addr.is_null() || (*i.ifa_addr).sa_family as i32 != libc::AF_INET {
                continue;
            }
            if i.ifa_flags & (libc::IFF_UP as u32) == 0 || i.ifa_flags & (libc::IFF_LOOPBACK as u32) != 0 {
                continue;
            }
            let sin = &*(i.ifa_addr as *const libc::sockaddr_in);
            let ip = std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
            if !ip.is_private() {
                continue;
            }
            let name = std::ffi::CStr::from_ptr(i.ifa_name).to_string_lossy();
            out.push((name.starts_with("en"), ip.to_string()));
        }
        libc::freeifaddrs(ifa);
    }
    out.sort_by_key(|(en, _)| !*en);
    let mut seen = Vec::new();
    for (_, ip) in out {
        if !seen.contains(&ip) {
            seen.push(ip);
        }
    }
    seen
}

/// 중계 서버 주소로 받을 것: wss:// 이거나, 이 맥 안의 시험 서버(ws://127.0.0.1 · localhost · [::1])
fn relay_url_ok(u: &str) -> bool {
    if u.contains(char::is_whitespace) {
        return false;
    }
    if u.starts_with("wss://") {
        return u.len() > "wss://".len();
    }
    let Some(rest) = u.strip_prefix("ws://") else { return false };
    let host = rest.split(['/', '?']).next().unwrap_or_default();
    let host = if host.starts_with('[') { host.split(']').next().map(|h| &h[1..]).unwrap_or_default() } else { host.split(':').next().unwrap_or_default() };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// QR이 살아 있으면 남은 시간 (초)
fn pairing_left(st: &State) -> Option<u64> {
    st.pairing.as_ref().and_then(|(_, until)| until.checked_duration_since(Instant::now())).map(|d| d.as_secs())
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Bonjour로 "_skein._tcp"를 알린다 (macOS에 들어 있는 dns_sd). 놓으면 알리기를 그만둔다.
/// 폰은 맥 주소가 바뀌어도 이 이름과 TXT의 k(공개 열쇠 앞 16글자)로 다시 찾는다.
struct Bonjour(*mut std::ffi::c_void);
unsafe impl Send for Bonjour {}

extern "C" {
    fn DNSServiceRegister(
        sd_ref: *mut *mut std::ffi::c_void,
        flags: u32,
        interface_index: u32,
        name: *const std::ffi::c_char,
        regtype: *const std::ffi::c_char,
        domain: *const std::ffi::c_char,
        host: *const std::ffi::c_char,
        port: u16,
        txt_len: u16,
        txt: *const std::ffi::c_void,
        callback: *const std::ffi::c_void,
        context: *mut std::ffi::c_void,
    ) -> i32;
    fn DNSServiceRefDeallocate(sd_ref: *mut std::ffi::c_void);
}

impl Bonjour {
    fn register(name: &str, port: u16, key: &str) -> Bonjour {
        let name = std::ffi::CString::new(name.replace('\0', "")).unwrap_or_default();
        let kind = std::ffi::CString::new("_skein._tcp").unwrap();
        let entry = format!("k={key}");
        let mut txt = vec![entry.len() as u8];
        txt.extend_from_slice(entry.as_bytes());
        let mut r: *mut std::ffi::c_void = std::ptr::null_mut();
        let err = unsafe {
            DNSServiceRegister(
                &mut r,
                0,
                0,
                name.as_ptr(),
                kind.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                port.to_be(),
                txt.len() as u16,
                txt.as_ptr().cast(),
                std::ptr::null(),
                std::ptr::null_mut(),
            )
        };
        if err != 0 {
            eprintln!("Bonjour로 알리지 못했어요: {err}");
            return Bonjour(std::ptr::null_mut());
        }
        Bonjour(r)
    }
}

impl Drop for Bonjour {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DNSServiceRefDeallocate(self.0) };
        }
    }
}

/// `skein bridge-test <폴더>`: 창 없이 브리지만 띄운다 (폰 앱 시험 `mobile/test/bridge_test.dart`가 쓴다).
/// 따로 둔 키퍼(GGL_KEEP_DIR)에 셸 자리 하나를 띄우고, 한 줄 JSON(port, key, code, pane)을 찍은 뒤 표준 입력이 닫히면
/// 자리와 키퍼를 끄고 끝난다.
/// 중계 시험은 `SKEIN_RELAY=<중계 서버>`를 준다 (없으면 중계를 끈다: 시험이 진짜 중계 서버에 붙지 않게).
/// 중계를 쓰면 맥이 중계에 붙은 뒤에 줄을 찍는다.
pub fn serve_test(dir: &Path) {
    let b = Bridge::new(dir.to_path_buf(), |_| {}, || {});
    if std::env::var("SKEIN_RELAY").map_or(true, |u| u.is_empty()) {
        let _ = b.set_relay(Some(String::new()));
    }
    // 시험 셸에 친 글이 사용자 셸 기록에 남지 않게
    crate::term::private_history();
    keep::ensure().expect("키퍼를 띄워요");
    let pane = keep::spawn("shell", "/tmp", &[]).expect("셸 자리");
    let qr = b.pair().expect("QR");
    let until = Instant::now() + Duration::from_secs(10);
    while b.status().relay.running && !b.status().relay.up && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    let q: HashMap<&str, &str> = qr.split_once('?').map(|(_, q)| q.split('&').filter_map(|kv| kv.split_once('=')).collect()).unwrap_or_default();
    let relay = b.status().relay;
    println!(
        "{}",
        json!({
            "port": q["p"].parse::<u16>().unwrap_or(0), "key": q["k"], "code": q["c"], "pane": pane, "qr": qr,
            "relay": relay.running.then_some(relay.url), "relay_up": relay.up,
        })
    );
    let _ = std::io::stdout().flush();
    let mut sink = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut sink);
    let _ = keep::kill(&pane);
    keep::quit();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 폰 쪽 Noise IK를 snow로 흉내 내서 등록 → 다시 붙기 → 등록 안 된 폰 거절까지
    #[test]
    fn pairs_and_refuses_unknown_phones() {
        let dir = std::env::temp_dir().join(format!("skein-mobile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let b = Bridge::new(dir.clone(), |_| {}, || {});
        // 시험은 진짜 중계 서버에 붙지 않는다
        b.set_relay(Some(String::new())).unwrap();
        let qr = b.pair().expect("QR");
        let q: HashMap<&str, &str> = qr.split_once('?').unwrap().1.split('&').filter_map(|kv| kv.split_once('=')).collect();
        let port: u16 = q["p"].parse().unwrap();
        let mac = unhex(q["k"]).unwrap();
        let phone = snow::Builder::new(NOISE.parse().unwrap()).generate_keypair().unwrap();
        let other = snow::Builder::new(NOISE.parse().unwrap()).generate_keypair().unwrap();
        let hello_as = |me: &snow::Keypair, code: Option<&str>| -> Value {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let mut hs = snow::Builder::new(NOISE.parse().unwrap())
                .local_private_key(&me.private)
                .unwrap()
                .remote_public_key(&mac)
                .unwrap()
                .prologue(PROLOGUE)
                .unwrap()
                .build_initiator()
                .unwrap();
            let mut buf = vec![0u8; MAX_MSG];
            let n = hs.write_message(json!({ "name": "시험 폰", "code": code }).to_string().as_bytes(), &mut buf).unwrap();
            write_frame(&mut s, &buf[..n]).unwrap();
            let reply = read_frame(&mut s).unwrap();
            let mut plain = vec![0u8; MAX_MSG];
            let n = hs.read_message(&reply, &mut plain).unwrap();
            serde_json::from_slice(&plain[..n]).unwrap()
        };
        let hello = |code: Option<&str>| hello_as(&phone, code);
        let r = hello(None);
        assert_eq!(r["ok"], false, "등록 전에는 거절: {r}");
        let r = hello(Some("00"));
        assert_eq!(r["ok"], false, "틀린 코드: {r}");
        let r = hello(Some(q["c"]));
        assert_eq!(r["ok"], true, "맞는 코드로 등록: {r}");
        assert_eq!(b.status().phones.len(), 1);
        let r = hello(Some(q["c"]));
        assert_eq!(r["ok"], true, "등록된 폰은 코드 없이도 (코드는 이미 썼다): {r}");
        let r = hello(None);
        assert_eq!(r["ok"], true, "다시 붙기: {r}");
        // 다시 읽어도 등록이 남아 있다
        let again: Saved = serde_json::from_slice(&std::fs::read(dir.join("phones.json")).unwrap()).unwrap();
        assert_eq!(again.phones.len(), 1);
        assert_eq!(again.phones[0].name, "시험 폰");
        // 폰은 한 대만: 다른 폰을 새로 등록하면 먼저 폰은 지워진다
        let qr2 = b.pair().expect("QR");
        let code2 = qr2.rsplit_once("c=").unwrap().1.to_string();
        let r = hello_as(&other, Some(&code2));
        assert_eq!(r["ok"], true, "두 번째 폰 등록: {r}");
        assert_eq!(b.status().phones.len(), 1);
        let r = hello(None);
        assert_eq!(r["ok"], false, "새 폰을 등록하면 먼저 폰은 거절: {r}");
        let id = b.status().phones[0].phone.id.clone();
        b.forget(&id);
        let r = hello_as(&other, None);
        assert_eq!(r["ok"], false, "지운 폰은 거절: {r}");
        b.set(false).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 예전(중계 전) phones.json도 그대로 읽고, 중계 주소는 바꾼 것만 남긴다
    #[test]
    fn keeps_old_saved_files_and_relay_choices() {
        let old: Saved = serde_json::from_str(r#"{"on":true,"port":47821,"phones":[]}"#).unwrap();
        assert!(old.on && old.relay.is_none());
        std::env::remove_var("SKEIN_RELAY");
        assert_eq!(old.relay_url().as_deref(), Some(DEFAULT_RELAY));
        let off = Saved { relay: Some(String::new()), ..Default::default() };
        assert_eq!(off.relay_url(), None);
        assert!(!serde_json::to_string(&old).unwrap().contains("relay"));
        let dir = std::env::temp_dir().join(format!("skein-mobile-relay-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let b = Bridge::new(dir.clone(), |_| {}, || {});
        assert!(b.set_relay(Some("http://x".into())).is_err());
        // 암호화 안 된 ws://는 이 맥 안의 시험 서버만 (밖이면 맥 토큰이 그대로 보인다)
        assert!(b.set_relay(Some("ws://relay.example.com".into())).is_err());
        assert!(b.set_relay(Some("ws://127.0.0.1.example.com:8787".into())).is_err());
        assert!(b.set_relay(Some("ws://127.0.0.1:8787".into())).is_ok());
        assert!(b.set_relay(Some("ws://localhost:8787/".into())).is_ok());
        assert!(b.set_relay(Some("ws://[::1]:8787".into())).is_ok());
        assert!(b.set_relay(Some("wss://".into())).is_err());
        let st = b.set_relay(Some(String::new())).unwrap();
        assert!(!st.relay.on && !st.relay.running);
        let st = b.set_relay(Some("wss://relay.example.com/".into())).unwrap();
        assert_eq!(st.relay.url, "wss://relay.example.com");
        assert!(st.relay.custom);
        // 폰 연결이 꺼져 있고 등록한 폰도 없으면 중계에 붙지 않는다
        assert!(!st.relay.running);
        let st = b.set_relay(None).unwrap();
        assert!(!st.relay.custom);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 메시지 하나에 안 들어가는 JSON은 조각으로 나뉘고 폰처럼 이어 붙이면 그대로다. 폰이 보낸 사진 조각은 한 파일로 모인다
    #[test]
    fn splits_big_messages_and_takes_photos() {
        struct Sink(Mutex<Vec<Vec<u8>>>);
        impl Wire for Sink {
            fn send(&self, msg: &[u8]) -> std::io::Result<()> {
                self.0.lock_ok().push(msg.to_vec());
                Ok(())
            }
            fn recv(&self, _: Duration) -> std::io::Result<Vec<u8>> {
                Err(std::io::ErrorKind::TimedOut.into())
            }
            fn close(&self) {}
            fn relayed(&self) -> bool {
                false
            }
        }
        let b = || snow::Builder::new(NOISE.parse().unwrap());
        let (mac, phone) = (b().generate_keypair().unwrap(), b().generate_keypair().unwrap());
        let mut i = b()
            .local_private_key(&phone.private)
            .unwrap()
            .remote_public_key(&mac.public)
            .unwrap()
            .prologue(PROLOGUE)
            .unwrap()
            .build_initiator()
            .unwrap();
        let mut r = b().local_private_key(&mac.private).unwrap().prologue(PROLOGUE).unwrap().build_responder().unwrap();
        let (mut m, mut p) = (vec![0u8; MAX_MSG], vec![0u8; MAX_MSG]);
        let n = i.write_message(b"{}", &mut m).unwrap();
        r.read_message(&m[..n], &mut p).unwrap();
        let n = r.write_message(b"{}", &mut m).unwrap();
        i.read_message(&m[..n], &mut p).unwrap();
        let mut phone_side = i.into_transport_mode().unwrap();
        let sink = Arc::new(Sink(Mutex::new(vec![])));
        let (tx, _rx) = mpsc::sync_channel(1);
        let conn = Conn {
            phone: String::new(),
            relayed: false,
            wire: sink.clone(),
            out: Mutex::new(Out { noise: r.into_transport_mode().unwrap(), buf: vec![0u8; MAX_MSG] }),
            attached: Mutex::new(None),
            gen: AtomicU64::new(0),
            tx,
            put: Mutex::new(None),
        };
        // 「가」 7만 자 = 21만 바이트 = 조각 넷
        let big = json!({ "t": "chat", "text": "가".repeat(70_000) });
        conn.json(&big);
        conn.json(&json!({ "t": "pong" }));
        let msgs = sink.0.lock_ok().clone();
        assert_eq!(msgs.len(), 5);
        let mut joined = Vec::new();
        for (k, msg) in msgs.iter().enumerate() {
            let n = phone_side.read_message(msg, &mut p).unwrap();
            match k {
                0..=2 => assert_eq!(p[0], PART),
                3 => assert_eq!(p[0], PART_END),
                _ => {
                    assert_eq!(&p[..n], br#"{"t":"pong"}"#);
                    continue;
                }
            }
            joined.extend_from_slice(&p[1..n]);
        }
        assert_eq!(serde_json::from_slice::<Value>(&joined).unwrap(), big);

        assert_eq!(unbase64("TWFu").unwrap(), b"Man");
        assert_eq!(unbase64("TWE=").unwrap(), b"Ma");
        assert_eq!(unbase64("TQ==").unwrap(), b"M");
        assert_eq!(unbase64("").unwrap(), b"");
        assert!(unbase64("TW?u").is_none());
        assert_eq!(safe_name("스크린샷 1.png"), "_____1.png");
        assert_eq!(safe_name("../../etc/passwd"), "passwd.jpg");
        assert_eq!(safe_name(""), "photo.jpg");
        assert_eq!(safe_name(".hidden"), "hidden.jpg");

        let b64 = |b: &[u8]| -> String {
            const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut s = String::new();
            for c in b.chunks(3) {
                let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
                for k in 0..4 {
                    s.push(if k <= c.len() { T[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
                }
            }
            s
        };
        // 받은 사진은 시험 폴더에 (사용자 캐시 폴더에 쓰지 않는다)
        let dir = std::env::temp_dir().join(format!("skein-inbox-{}", std::process::id()));
        std::env::set_var("SKEIN_PHONE_INBOX", &dir);
        let data: Vec<u8> = (0..100_000u32).map(|x| (x % 251) as u8).collect();
        let parts: Vec<&[u8]> = data.chunks(45_000).collect();
        let mut path = None;
        for (k, part) in parts.iter().enumerate() {
            let v = json!({ "seq": k, "name": "스크린샷 1.png", "data": b64(part), "last": k + 1 == parts.len() });
            path = take_part(&conn, &v).unwrap();
        }
        let path = path.expect("다 받은 파일");
        assert!(path.ends_with("-_____1.png"), "{path}");
        assert_eq!(std::fs::read(&path).unwrap(), data);
        assert!(received(&path));
        assert!(!received("/etc/passwd"));
        std::fs::remove_file(&path).unwrap();
        assert!(take_part(&conn, &json!({ "seq": 1, "data": "AAAA" })).is_err(), "첫 조각 없이");
        let first = take_part(&conn, &json!({ "seq": 0, "name": "a.jpg", "data": "AAAA" })).unwrap();
        assert!(first.is_none());
        let left = conn.put.lock_ok().as_ref().unwrap().path.clone();
        assert!(take_part(&conn, &json!({ "seq": 2, "data": "AAAA" })).is_err(), "차례가 어긋남");
        assert!(!left.exists(), "어긋나면 반쯤 받은 파일은 지운다");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shows_the_exact_command_to_allow() {
        use crate::chat::Tool;
        use crate::prompt::Asked;
        let bash = |cmd: &str| Tool { name: "Bash".into(), group: "shell".into(), target: "설명".into(), cmd: cmd.into(), ..Default::default() };
        let shown = |t: &str| Asked { what: String::new(), text: t.into(), mono: true };
        // 나란히 부른 명령: 창에 보인 것. 화면에서 접힌 줄은 대화 기록의 글로
        let two = vec![bash("touch a.txt &&\n  touch b.txt"), bash("rm -rf build")];
        assert_eq!(asked(&shown("touch a.txt &&\ntouch b.txt"), two.clone()).text, "touch a.txt &&\n  touch b.txt");
        // 팀원이 부른 허락은 기록에 없다: 다른 명령을 보여 주지 않고 창의 글 그대로
        assert_eq!(asked(&shown("touch from-helper.txt"), two).text, "touch from-helper.txt");
        // 창에서 못 읽었으면 (Codex) 기다리는 도구
        assert_eq!(asked(&Asked::default(), vec![bash("cargo test")]), shown("cargo test"));
        let edit = Tool { name: "Edit".into(), group: "write".into(), target: "src/a.rs".into(), ..Default::default() };
        assert_eq!(asked(&Asked::default(), vec![edit]), Asked { what: "파일 고치기".into(), text: "src/a.rs".into(), mono: true });
        // 고르는 창의 물음은 그대로
        let q = Asked { what: String::new(), text: "어디에 둘까요?".into(), mono: false };
        assert_eq!(asked(&q, vec![bash("ls")]), q);
    }

    #[test]
    fn reads_hex_and_encodes_names() {
        assert_eq!(unhex(&hex(&[0, 15, 255])), Some(vec![0, 15, 255]));
        assert_eq!(unhex("0"), None);
        assert_eq!(url_encode("sun의 Mac"), "sun%EC%9D%98%20Mac");
    }
}
