//! 중계 (2026-12-17, 「같은 Wi-Fi가 아니어도 바로 연동」): 브리지(`mobile.rs`)가 밖에 있는 폰과도 이어지게 Skein 중계 서버
//! (`office-tauri/relay`, Cloudflare Workers)에 WebSocket 하나로 붙어 있는다. 서버와 말하는 법은 `relay/src/index.js` 맨 위.
//! 내용은 브리지와 폰 사이의 Noise 암호 그대로라 서버는 못 읽는다.
//!
//! - macOS에 들어 있는 NSURLSessionWebSocketTask를 쓴다 (TLS · 프록시 · 네트워크 바뀜은 macOS가 맡고 새 의존성이 없다).
//! - 받기: 스레드 하나가 받기를 걸어 두고(완료 블록이 줄에 넣는다) 기다린다. 쉬는 동안은 깨지 않는다:
//!   30초 동안 아무것도 안 오면 "ping"을 보내고(서버가 깨지 않고 "pong"), 15초 안에 답이 없으면 끊긴 것으로 보고 다시 붙는다.
//!   맥이 잠들었다 깨거나 Wi-Fi가 바뀌어도 이렇게 돌아온다.
//! - 보내기: 맥 → 폰 메시지는 앞 4바이트에 세션 번호를 붙인다. 보내는 중인 양이 `IN_FLIGHT`를 넘으면 기다려서
//!   폰이 느리면 브리지의 출력 줄이 차고 붙기를 끊는다 (같은 Wi-Fi의 TCP와 같다).
//! - 끊기면 1 · 2 · 5 · 10 · 30 · 60초 뒤에 다시 (서버에 한 번 붙었다 끊기면 처음부터).
//! - 서버가 받아 줄 폰(등록한 폰의 토큰 해시 · 살아 있는 QR의 등록 토큰 해시)을 `allow`로 쥐고, 붙을 때마다와 바뀔 때 보낸다.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2::AnyThread;
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURLSession, NSURLSessionConfiguration,
    NSURLSessionWebSocketMessage, NSURLSessionWebSocketMessageType, NSURLSessionWebSocketTask, NSURL,
};

/// 중계 서버에서 온 것
#[derive(Debug)]
pub enum Event {
    /// 붙었다 (서버의 hello)
    Up,
    /// 끊겼다 (까닭). 잠시 뒤 저절로 다시 붙는다
    Down(String),
    /// 폰이 붙었다 · 떨어졌다 (세션 번호)
    Open(u32),
    Close(u32),
    /// 지금 세션의 폰이 보낸 메시지 (Noise 메시지 하나)
    Data(Vec<u8>),
    /// 이 방이 오늘 쓸 수 있는 양을 다 썼다
    Full,
    /// 서버가 이 맥을 받지 않는다 (403: 허락된 맥 목록에 없다). 다시 붙지 않고 끝난다 (까닭)
    Refused(String),
}

const PING_AFTER: Duration = Duration::from_secs(30);
const PONG_WAIT: Duration = Duration::from_secs(15);
/// 보내는 중인 바이트가 이만큼을 넘으면 기다린다
const IN_FLIGHT: usize = 2 << 20;
const SEND_WAIT: Duration = Duration::from_secs(20);
const BACKOFF: [u64; 6] = [1, 2, 5, 10, 30, 60];

trait LockOk<T> {
    fn lock_ok(&self) -> MutexGuard<'_, T>;
}
impl<T> LockOk<T> for Mutex<T> {
    fn lock_ok(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// NSURLSession · 작업은 아무 스레드에서 불러도 된다 (Apple 문서: thread-safe)
struct Task(Retained<NSURLSessionWebSocketTask>);
unsafe impl Send for Task {}
unsafe impl Sync for Task {}
struct Session(Retained<NSURLSession>);
unsafe impl Send for Session {}

enum Msg {
    Text(String),
    Bin(Vec<u8>),
}

pub struct Relay {
    stop: AtomicBool,
    /// 그만두기를 기다리는 동안 깨운다
    nap: (Mutex<()>, Condvar),
    task: Mutex<Option<Arc<Task>>>,
    /// 보내는 중인 바이트 (완료 블록이 뺀다)
    flight: Arc<(Mutex<usize>, Condvar)>,
    /// 서버에 알릴 받아 줄 폰 (allow 메시지 글). 붙을 때마다 다시 보낸다
    allow: Mutex<Option<String>>,
    /// 서버의 hello를 받았다 (지금 보내면 서버가 받는다)
    up: AtomicBool,
    /// 서버가 403으로 거절했다: 다시 붙지 않는다 (다른 사람의 서버에 1분마다 붙어 그 무료 한도를 쓰지 않게)
    denied: AtomicBool,
}

impl Relay {
    /// `url`(wss://…) 서버의 `room` 방에 맥으로 붙는다. 끊기면 저절로 다시 붙고, `stop`까지 계속한다.
    pub fn start(url: &str, room: &str, token: &str, on: impl Fn(Event) + Send + 'static) -> Arc<Relay> {
        let r = Arc::new(Relay {
            stop: AtomicBool::new(false),
            nap: (Mutex::new(()), Condvar::new()),
            task: Mutex::new(None),
            flight: Arc::new((Mutex::new(0), Condvar::new())),
            allow: Mutex::new(None),
            up: AtomicBool::new(false),
            denied: AtomicBool::new(false),
        });
        let me = r.clone();
        let full = format!("{}/v2/{room}?side=mac", url.trim_end_matches('/'));
        let token = token.to_string();
        let _ = std::thread::Builder::new().name("skein-relay".into()).spawn(move || me.run(&full, &token, &on));
        r
    }

    /// 그만둔다 (붙어 있던 폰들도 끊긴다)
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.nap.1.notify_all();
        if let Some(t) = self.task.lock_ok().as_ref() {
            t.0.cancel();
        }
    }

    /// 그 세션의 폰에 메시지 하나를 보낸다. 보내는 중인 양이 많으면 20초까지 기다린다.
    pub fn send(&self, s: u32, msg: &[u8]) -> std::io::Result<()> {
        let mut data = Vec::with_capacity(4 + msg.len());
        data.extend_from_slice(&s.to_be_bytes());
        data.extend_from_slice(msg);
        let n = data.len();
        {
            let (lock, cv) = &*self.flight;
            let mut f = lock.lock_ok();
            let until = Instant::now() + SEND_WAIT;
            while *f > IN_FLIGHT {
                let Some(left) = until.checked_duration_since(Instant::now()) else {
                    return Err(std::io::ErrorKind::TimedOut.into());
                };
                f = cv.wait_timeout(f, left).unwrap_or_else(|e| e.into_inner()).0;
            }
            *f += n;
        }
        let Some(task) = self.task.lock_ok().clone() else {
            self.landed(n);
            return Err(std::io::ErrorKind::NotConnected.into());
        };
        let flight = self.flight.clone();
        let t = task.clone();
        autoreleasepool(|_| {
            let m = NSURLSessionWebSocketMessage::initWithData(NSURLSessionWebSocketMessage::alloc(), &NSData::with_bytes(&data));
            let done = RcBlock::new(move |err: *mut NSError| {
                let (lock, cv) = &*flight;
                *lock.lock_ok() -= n;
                cv.notify_all();
                if !err.is_null() {
                    // 못 보냈으면 이 연결은 버린다 (받기가 오류로 끝나 다시 붙는다)
                    t.0.cancel();
                }
            });
            unsafe { task.0.sendMessage_completionHandler(&m, &done) };
        });
        Ok(())
    }

    /// 서버가 받아 줄 폰: 등록한 폰들의 토큰 해시와 (QR이 살아 있으면) 등록 토큰 해시 · 남은 초.
    /// 그 밖의 폰은 서버가 방에 들이지 않는다 (방 이름은 QR에 있어서 남도 알 수 있다)
    pub fn allow(&self, phones: &[String], pair: Option<(String, u64)>) {
        let msg = serde_json::json!({
            "t": "allow", "phones": phones, "pair": pair.map(|(h, left)| serde_json::json!({ "h": h, "left": left })),
        })
        .to_string();
        *self.allow.lock_ok() = Some(msg.clone());
        if self.up.load(Ordering::SeqCst) {
            if let Some(t) = self.task.lock_ok().clone() {
                text(&t, &msg);
            }
        }
    }

    /// 그 세션의 폰을 끊어 달라고 한다
    pub fn kick(&self, s: u32) {
        if let Some(t) = self.task.lock_ok().clone() {
            text(&t, &serde_json::json!({ "t": "kick", "s": s }).to_string());
        }
    }

    fn landed(&self, n: usize) {
        let (lock, cv) = &*self.flight;
        *lock.lock_ok() -= n;
        cv.notify_all();
    }

    fn run(&self, url: &str, token: &str, on: &dyn Fn(Event)) {
        let session = Session(autoreleasepool(|_| {
            let conf = NSURLSessionConfiguration::ephemeralSessionConfiguration();
            NSURLSession::sessionWithConfiguration(&conf)
        }));
        let mut fails = 0usize;
        while !self.stop.load(Ordering::SeqCst) {
            let why = self.once(&session, url, token, on, &mut fails);
            self.up.store(false, Ordering::SeqCst);
            *self.task.lock_ok() = None;
            if self.stop.load(Ordering::SeqCst) {
                break;
            }
            if self.denied.load(Ordering::SeqCst) {
                on(Event::Refused(why));
                break;
            }
            on(Event::Down(why));
            let wait = Duration::from_secs(BACKOFF[fails.min(BACKOFF.len() - 1)]);
            fails += 1;
            let g = self.nap.0.lock_ok();
            let _ = self.nap.1.wait_timeout_while(g, wait, |_| !self.stop.load(Ordering::SeqCst));
        }
        session.0.invalidateAndCancel();
    }

    /// 한 번 붙어서 끊길 때까지. 끊긴 까닭을 돌려준다.
    fn once(&self, session: &Session, url: &str, token: &str, on: &dyn Fn(Event), fails: &mut usize) -> String {
        let task = autoreleasepool(|_| {
            let u = NSURL::URLWithString(&NSString::from_str(url))?;
            let req = NSMutableURLRequest::requestWithURL(&u);
            req.setValue_forHTTPHeaderField(Some(&NSString::from_str(token)), &NSString::from_str("x-skein-token"));
            req.setTimeoutInterval(15.0);
            let t = session.0.webSocketTaskWithRequest(&req);
            t.setMaximumMessageSize(1 << 20);
            t.resume();
            Some(Arc::new(Task(t)))
        });
        let Some(task) = task else { return "중계 서버 주소가 맞지 않아요".into() };
        *self.task.lock_ok() = Some(task.clone());
        if self.stop.load(Ordering::SeqCst) {
            task.0.cancel();
            return String::new();
        }
        let (tx, rx) = mpsc::channel::<Result<Msg, String>>();
        let mut up = false;
        loop {
            arm(&task, tx.clone());
            let mut pinged: Option<Instant> = None;
            let got = loop {
                let wait = match pinged {
                    Some(at) => PONG_WAIT.saturating_sub(at.elapsed()),
                    None => PING_AFTER,
                };
                match rx.recv_timeout(wait) {
                    Ok(v) => break v,
                    Err(mpsc::RecvTimeoutError::Timeout) if pinged.is_none() => {
                        text(&task, "ping");
                        pinged = Some(Instant::now());
                    }
                    Err(_) => {
                        task.0.cancel();
                        return "중계 서버가 답하지 않아요".into();
                    }
                }
            };
            match got {
                Err(e) => {
                    if up {
                        return format!("중계 서버와 끊겼어요 ({e})");
                    }
                    return match refused(&task) {
                        Some((403, why)) => {
                            self.denied.store(true, Ordering::SeqCst);
                            why
                        }
                        Some((_, why)) => why,
                        None => format!("중계 서버에 붙지 못했어요 ({e})"),
                    };
                }
                Ok(Msg::Bin(b)) => on(Event::Data(b)),
                Ok(Msg::Text(t)) if t == "pong" => {}
                Ok(Msg::Text(t)) => {
                    let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
                    let s = v["s"].as_u64().unwrap_or(0) as u32;
                    match v["t"].as_str().unwrap_or_default() {
                        "hello" => {
                            up = true;
                            *fails = 0;
                            // 폰이 들어오기 전에 받아 줄 폰부터 알린다
                            if let Some(a) = self.allow.lock_ok().clone() {
                                text(&task, &a);
                            }
                            self.up.store(true, Ordering::SeqCst);
                            on(Event::Up);
                        }
                        "open" => on(Event::Open(s)),
                        "close" => on(Event::Close(s)),
                        "full" => on(Event::Full),
                        "bye" => {
                            task.0.cancel();
                            let why = v["why"].as_str().unwrap_or_default();
                            return if v["code"] == 4000 {
                                "다른 곳에서 같은 맥 열쇠로 중계에 붙었어요".into()
                            } else {
                                format!("중계 서버가 연결을 닫았어요 ({why})")
                            };
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// 다음 메시지 하나를 받으면 `tx`로 (오류도)
fn arm(task: &Task, tx: mpsc::Sender<Result<Msg, String>>) {
    let block = RcBlock::new(move |m: *mut NSURLSessionWebSocketMessage, err: *mut NSError| {
        let v = match unsafe { m.as_ref() } {
            Some(m) if m.r#type() == NSURLSessionWebSocketMessageType::Data => {
                Ok(Msg::Bin(m.data().map(|d| d.to_vec()).unwrap_or_default()))
            }
            Some(m) => Ok(Msg::Text(m.string().map(|s| s.to_string()).unwrap_or_default())),
            None => Err(unsafe { err.as_ref() }.map(|e| e.localizedDescription().to_string()).unwrap_or_else(|| "끊겼어요".into())),
        };
        let _ = tx.send(v);
    });
    autoreleasepool(|_| unsafe { task.0.receiveMessageWithCompletionHandler(&block) });
}

fn text(task: &Task, s: &str) {
    autoreleasepool(|_| {
        let m = NSURLSessionWebSocketMessage::initWithString(NSURLSessionWebSocketMessage::alloc(), &NSString::from_str(s));
        let done = RcBlock::new(|_err: *mut NSError| {});
        unsafe { task.0.sendMessage_completionHandler(&m, &done) };
    });
}

/// 서버가 WebSocket으로 바꿔 주지 않았으면 (HTTP 답 번호, 까닭)
fn refused(task: &Task) -> Option<(isize, String)> {
    let res = task.0.response()?;
    let code = res.downcast::<NSHTTPURLResponse>().ok()?.statusCode();
    Some((
        code,
        match code {
            101 => return None,
            403 => "이 중계 서버는 이 맥을 받지 않아요 (허락된 맥 목록에 없어요)".into(),
            404 => "중계 서버 주소가 맞지 않아요 (Skein 중계 서버가 아니거나 예전 판이에요)".into(),
            c => format!("중계 서버가 받지 않았어요 (HTTP {c})"),
        },
    ))
}

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

/// 방 이름: 맥 토큰에서 (서버도 같은 것을 만들어 맞춰 본다. 폰은 QR · 악수 답으로 받는다)
pub fn room(token: &str) -> String {
    crate::mobile::hex(&sha256(&[b"skein-room/2", token.as_bytes()])[..16])
}

/// 서버에 알리는 토큰 해시 (서버는 토큰 글의 SHA-256만 쥔다)
pub fn hash(token: &str) -> String {
    crate::mobile::hex(&sha256(&[token.as_bytes()]))
}

/// QR이 살아 있는 동안 폰이 내는 등록 토큰: QR의 한 번 쓰는 코드에서 (폰 `link.dart`의 pairToken과 같다)
pub fn pair_token(code: &str) -> String {
    crate::mobile::hex(&sha256(&[b"skein-relay-pair/1", code.as_bytes()]))
}

/// 맥 토큰: 맥 비밀 열쇠에서 (서버는 이 토큰의 해시가 허락된 맥 목록(ALLOWED_MACS)에 있어야 받는다)
pub fn token(private: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"skein-relay-token/1");
    h.update(private);
    crate::mobile::hex(&h.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_room_names_and_tokens() {
        let t = token(&[0u8; 32]);
        assert_eq!(t.len(), 64);
        assert_eq!(room(&t).len(), 32);
        assert_ne!(room(&token(&[1u8; 32])), room(&t));
        // 폰(link.dart의 pairToken)도 같은 값을 만든다: 시험 값은 mobile/test/bridge_test.dart에도
        assert_eq!(pair_token("00ff"), "bf076e694197f5cb8aeb5cd80992b0a34fcb17d7e15ca97fb0efe76b585df83c");
        assert_eq!(hash("ab").len(), 64);
    }

    /// 진짜 중계 서버로 (relay 폴더에서 `npm run dev`): 붙기 · 폰 흉내는 Node 시험이 맡고 여기는 맥 쪽 붙기 · 끊기만.
    /// `SKEIN_RELAY=ws://127.0.0.1:8787 cargo test relay::tests::connects -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn connects_to_a_real_relay() {
        let url = std::env::var("SKEIN_RELAY").expect("SKEIN_RELAY");
        let (tx, rx) = mpsc::channel();
        let r = Relay::start(&url, &room(&token(&[7u8; 32])), &token(&[7u8; 32]), move |e| {
            let _ = tx.send(format!("{e:?}"));
        });
        let t = Instant::now();
        let first = rx.recv_timeout(Duration::from_secs(10)).expect("붙었다는 알림");
        assert_eq!(first, "Up");
        eprintln!("붙기까지 {:?}", t.elapsed());
        r.stop();
        // 그만두면 더 붙지 않는다
        std::thread::sleep(Duration::from_millis(500));
        assert!(rx.try_iter().all(|e| !e.starts_with("Up")));
    }
}
