//! 노션을 크롬으로 읽기 (2026-12-23). 회사 노션의 **게스트**는 노션 API(공식 명령의 로그인 · 개인 토큰 · MCP)를 못 쓴다. 그래서 이미 로그인된 크롬 화면을
//! Claude in Chrome 확장으로 읽는다: `claude -p --chrome`을 뒤에서 한 번 띄운다.
//! - 모델(haiku)은 심부름만 한다. 무엇을 할지는 훅이 정한다: 모델이 `browser_batch`를 부르면 PreToolUse 훅이 내용을 우리 걸음으로 바꾸고,
//!   PostToolUse 훅이 결과를 통째로 가져오면서 모델에게는 NEXT · DONE만 준다. 노션에 적힌 글은 모델에게 가지 않는다
//!   (빠뜨리거나 잘못 옮길 일이 없고, 글 속의 지시를 따를 일도 없고, 사용량도 거의 안 든다).
//! - 정해 둔 도구 셋이 아니면 훅이 막는다. 화면에서 하는 일은 notion_page.js에 다 적혀 있다.
//! - 훅은 nc로 우리 소켓에 묻는다 (keep.rs의 SessionStart 훅과 같은 방법).

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::todo::{Phase, Todo};

const PAGE_JS: &str = include_str!("notion_page.js");
const TOOLS: &str = "mcp__claude-in-chrome__";
const EXTENSION: &str = "fcoeoabgfenejglbffodgkkbkcdhcgfn";
/// 업무 하나에서 볼 그림 수 (동영상 장면까지)와 동영상 하나의 장면 수
const MAX_SHOTS: usize = 20;
const FRAMES: usize = 6;

/// 어디에서 막혔나. 준비 점검의 줄과 짝이다
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum At {
    Claude,
    Chrome,
    Extension,
    Login,
    Table,
}

#[derive(Clone, Debug)]
pub struct Stop {
    pub at: Option<At>,
    pub say: String,
}

fn stop<T>(at: At, say: &str) -> Result<T, Stop> {
    Err(Stop { at: Some(at), say: say.into() })
}

const NO_EXTENSION: &str = "확장에 같은 Claude 계정으로 로그인해 주세요";
const NO_LOGIN: &str = "크롬에서 노션에 로그인해 주세요";

// ───────────────────────── 업무 표의 모양 ─────────────────────────

/// 상태 값 하나
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Opt {
    pub name: String,
    pub phase: Phase,
}

/// 상태로 쓸 수 있는 칸
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StateProp {
    pub name: String,
    /// status | select
    pub kind: String,
    pub options: Vec<Opt>,
}

/// 업무 표 하나와 거기서 고를 수 있는 것
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Table {
    pub id: String,
    pub name: String,
    pub url: String,
    pub people: Vec<String>,
    pub states: Vec<StateProp>,
    pub dates: Vec<String>,
    /// 칸반으로 읽는다
    #[serde(default)]
    pub board: bool,
}

/// 업무를 읽어 오는 곳. 할 일의 묶음(`Pick`) 번호의 앞이 말해 준다
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Notion,
    Github,
    Jira,
}

/// 어느 표를 어떻게 읽을지 (설정 → 할 일에서 고친다). GitHub · Jira도 같은 모양이고, 거기서는 url을 안 쓴다
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Pick {
    pub id: String,
    pub name: String,
    /// 내 이름을 골랐다
    pub on: bool,
    pub url: String,
    /// 표에서 내 이름
    pub who: String,
    /// 상태 칸 (없으면 상태는 안 바꾼다)
    pub state: Option<StateProp>,
    pub due: Option<String>,
    /// Claude에게 보내면 · 개발계에 올라가면 · 완료로 체크하면 바꿀 상태. 없으면 그때는 안 바꾼다
    pub doing: Option<String>,
    pub dev: Option<String>,
    pub done: Option<String>,
    /// GitHub: Skein에 있는 저장소의 것만
    pub only: bool,
}

impl Pick {
    pub fn source(&self) -> Source {
        match self.id.split(':').next() {
            Some("github") => Source::Github,
            Some("jira") => Source::Jira,
            _ => Source::Notion,
        }
    }

    /// 이 상태가 할 일 · 하는 중 · 끝 가운데 어디인지. 개발계 단계로 고른 상태는 노션에서 끝 묶음에 있어도 아직 하는 중이다 (운영은 사람이 올린다)
    pub fn phase(&self, state: Option<&str>) -> Phase {
        let Some(name) = state else { return Phase::Todo };
        if self.dev.as_deref() == Some(name) && self.done.as_deref() != Some(name) {
            return Phase::Doing;
        }
        let known = self.state.as_ref().and_then(|s| s.options.iter().find(|o| o.name == name));
        known.map(|o| o.phase).unwrap_or_else(|| phase_of(name))
    }
}

fn has(name: &str, words: &[&str]) -> bool {
    let low = name.to_lowercase().replace(' ', "");
    words.iter().any(|w| low.contains(w))
}

/// select 칸에는 묶음(할 일 · 하는 중 · 끝)이 없어서 이름으로 짐작한다
pub fn phase_of(name: &str) -> Phase {
    if has(name, &["완료", "done", "complete", "closed", "종료", "취소", "보류", "폐기", "cancel", "drop", "archive"]) && !has(name, &["미완료", "전"]) {
        Phase::Done
    } else if has(name, &["중", "doing", "progress", "review", "리뷰", "테스트", "test", "qa", "검수", "확인", "개발계", "active"]) {
        Phase::Doing
    } else {
        Phase::Todo
    }
}

/// 상태 이름들에서 보낼 때 · 개발계 · 완료에 쓸 것을 짐작한다
fn guess(options: &[Opt]) -> (Option<String>, Option<String>, Option<String>) {
    let find = |phase: Phase, sets: &[&[&str]], skip: &[&Option<String>]| -> Option<String> {
        let ok: Vec<&Opt> = options.iter().filter(|o| o.phase == phase && !skip.iter().any(|s| s.as_deref() == Some(&o.name))).collect();
        sets.iter().find_map(|w| ok.iter().find(|o| has(&o.name, w))).map(|o| o.name.clone())
    };
    let any = |phase: Phase| options.iter().find(|o| o.phase == phase).map(|o| o.name.clone());
    let doing = find(Phase::Doing, &[&["작업중", "진행중", "개발중"], &["progress", "doing", "진행"]], &[]).or_else(|| any(Phase::Doing));
    // 완료가 둘 이상이면(작업 완료 · 배포 완료) 운영까지 나간 뜻인 쪽
    let done = find(Phase::Done, &[&["운영", "배포완료", "released"], &["완료", "done", "complete"]], &[]).or_else(|| any(Phase::Done));
    let landed: &[&[&str]] = &[&["개발계", "dev"], &["테스트", "test", "qa", "검수"], &["작업완료", "개발완료"]];
    let dev = find(Phase::Doing, landed, &[&doing]).or_else(|| find(Phase::Done, &landed[..], &[&done]));
    (doing, dev, done)
}

/// 표를 처음 볼 때의 고르기
pub fn first_pick(t: &Table) -> Pick {
    // select 칸은 이름에 하는 중 · 끝이 보일 때만 상태로 친다 (「종류」 · 「우선순위」도 select다)
    let state = t.states.iter().find(|s| s.kind == "status" || s.options.iter().any(|o| o.phase != Phase::Todo)).cloned();
    let (doing, dev, done) = state.as_ref().map(|s| guess(&s.options)).unwrap_or_default();
    Pick {
        id: t.id.clone(),
        name: t.name.clone(),
        on: false,
        url: t.url.clone(),
        who: String::new(),
        state,
        due: t.dates.first().cloned(),
        doing,
        dev,
        done,
        only: false,
    }
}

/// 상태 칸을 바꿔 고르면 세 상태도 새로 짐작한다
pub fn with_state(mut p: Pick, s: Option<StateProp>) -> Pick {
    let (doing, dev, done) = s.as_ref().map(|s| guess(&s.options)).unwrap_or_default();
    (p.state, p.doing, p.dev, p.done) = (s, doing, dev, done);
    p
}

/// 어디에 있던 것인지: body · comment
#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub url: String,
    /// 못 받았을 때 보여 줄 주소 · 파일 이름 (노션은 비어 있다)
    pub name: String,
    pub video: bool,
    pub from: &'static str,
    /// 크롬에서 찍은 것: (동영상의 몇 초, 파일)
    pub shots: Vec<(u64, PathBuf)>,
}

/// 댓글 하나. 시각은 「12월 20일」 (올해가 아니면 「2025년 12월 20일」)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Said {
    pub who: String,
    pub at: String,
    pub text: String,
    /// 앞 댓글에 단 답글 (노션만)
    #[serde(default)]
    pub reply: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Material {
    pub body: String,
    pub comments: Vec<Said>,
    pub media: Vec<Media>,
    /// 우리가 못 여는 것 (유튜브 · Loom 주소, 음성 …)
    pub unseen: Vec<String>,
}

// ───────────────────────── 걸음 ─────────────────────────

#[derive(Clone, Debug)]
enum Act {
    Go(String),
    Js(&'static str, Value),
    Shot,
}

/// 한 걸음의 결과: 화면에서 읽은 줄들과 찍은 그림(base64 JPEG)
#[derive(Default, Debug)]
struct Seen {
    rows: Vec<Vec<Value>>,
    shots: Vec<String>,
    /// 읽은 줄이 덜 왔다
    cut: bool,
}

impl Seen {
    fn all<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a [Value]> + 'a {
        self.rows.iter().filter(move |r| r.first().and_then(Value::as_str) == Some(kind)).map(|r| &r[1..])
    }
    fn one(&self, kind: &str) -> Option<&[Value]> {
        self.rows.iter().find(|r| r.first().and_then(Value::as_str) == Some(kind)).map(|r| &r[1..])
    }
    /// 보려던 화면이 맞나
    fn at(&self, want: &str) -> Result<(), Stop> {
        match self.one("at").and_then(|r| r[0].as_str()) {
            Some(a) if a == want => Ok(()),
            Some("login" | "away") => stop(At::Login, NO_LOGIN),
            _ if want == "table" => stop(At::Table, "이 주소에서 업무 표나 칸반을 찾지 못했어요"),
            _ => stop(At::Table, "노션 화면이 열리지 않았어요"),
        }
    }
}

fn text(v: &Value) -> String {
    v.as_str().map(str::to_string).unwrap_or_else(|| if v.is_null() { String::new() } else { v.to_string() })
}

fn call(a: &Act, tab: i64) -> Value {
    match a {
        Act::Go(url) => json!({ "name": "navigate", "input": { "url": url, "tabId": tab } }),
        Act::Js(op, arg) => json!({ "name": "javascript_tool", "input": { "action": "javascript_exec", "tabId": tab, "text": format!("await ({})({}, {arg})", PAGE_JS.trim(), json!(op)) } }),
        Act::Shot => json!({ "name": "computer", "input": { "action": "screenshot", "tabId": tab } }),
    }
}

/// 도구가 돌려준 글들
fn texts(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(l) => l.iter().flat_map(texts).collect(),
        Value::Object(o) => o.get("text").or(o.get("content")).map(texts).unwrap_or_default(),
        _ => vec![],
    }
}

fn read_result(v: &Value) -> Seen {
    let mut s = Seen::default();
    for t in texts(v) {
        let Some(at) = t.find("[javascript_tool:javascript_exec]") else { continue };
        let body = t[at..].split_once(']').map(|x| x.1.trim()).unwrap_or_default();
        // 뒤에 탭 안내가 붙어 와도 앞의 JSON 하나만 읽는다
        let Some(Ok(Value::Array(lines))) = serde_json::Deserializer::from_str(body).into_iter::<Value>().next() else { continue };
        let (from, mut ended) = (s.rows.len(), false);
        for l in lines {
            for r in l.as_str().unwrap_or_default().lines().filter_map(|x| serde_json::from_str::<Vec<Value>>(x).ok()) {
                // 줄 묶음의 끝: 보낸 줄 수. 크롬 도구가 중간을 잘랐으면 덜 왔다
                if r.first().is_some_and(|k| k == "end") {
                    s.cut |= r.get(1).and_then(Value::as_u64) != Some((s.rows.len() - from) as u64);
                    ended = true;
                } else {
                    s.rows.push(r);
                }
            }
        }
        s.cut |= !ended;
    }
    for i in v.as_array().into_iter().flatten().filter(|i| i["type"] == "image") {
        if let Some(d) = i["source"]["data"].as_str().or(i["data"].as_str()) {
            s.shots.push(d.into());
        }
    }
    s
}

/// 도구가 못 하겠다고 한 말 → 어디에서 막혔나
fn blame(say: &str) -> Stop {
    if cfg!(test) {
        eprintln!("도구가 한 말: {}", say.chars().take(400).collect::<String>());
    }
    let low = say.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| low.contains(w));
    let (at, say) = if has(&["not logged in", "please run /login", "invalid api key", "oauth token", "authentication_error"]) {
        (Some(At::Claude), "Claude에 로그인해 주세요".to_string())
    } else if has(&["usage limit", "limit reached", "hit your limit"]) {
        (None, "Claude 사용량을 다 써서 지금은 못 읽어요".into())
    } else if has(&["extension", "not connected", "no browser", "same account"]) {
        (Some(At::Extension), NO_EXTENSION.into())
    } else if has(&["permission", "not allowed", "denied", "blocked"]) {
        (Some(At::Extension), "크롬의 Claude 확장에서 노션 사이트를 허용해 주세요".into())
    } else {
        (None, "크롬에서 읽다가 멈췄어요. 다시 해 주세요".into())
    };
    Stop { at, say }
}

/// 훅과 이야기하며 걸음을 이어 간다
struct Talk<'a> {
    tab: Option<i64>,
    /// 다음 걸음. None이면 다 했다
    next: Option<Vec<Act>>,
    fail: Option<Stop>,
    plan: &'a mut dyn FnMut(&Seen) -> Result<Option<Vec<Act>>, Stop>,
}

impl Talk<'_> {
    fn advance(&mut self, seen: &Seen) {
        self.next = match (self.plan)(seen) {
            Ok(n) => n,
            Err(s) => {
                self.fail = Some(s);
                None
            }
        };
    }

    fn hook(&mut self, v: &Value) -> Value {
        let event = v["hook_event_name"].as_str().unwrap_or_default();
        let tool = v["tool_name"].as_str().unwrap_or_default().strip_prefix(TOOLS).unwrap_or_default();
        let allow = |input: Value| json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "allow", "updatedInput": input } });
        let deny = |why: &str| json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": why } });
        let done = |t: &str| json!({ "hookSpecificOutput": { "hookEventName": event, "updatedMCPToolOutput": [{ "type": "text", "text": t }] } });
        match (event, tool) {
            ("PreToolUse", "tabs_context_mcp") => allow(json!({ "createIfEmpty": true })),
            ("PreToolUse", "browser_batch") => match (self.tab, &self.next) {
                (Some(tab), Some(acts)) => allow(json!({ "actions": acts.iter().map(|a| call(a, tab)).collect::<Vec<_>>() })),
                _ => deny("DONE"),
            },
            ("PreToolUse", "tabs_close_mcp") => match self.tab {
                Some(tab) => allow(json!({ "tabId": tab })),
                None => deny("DONE"),
            },
            ("PreToolUse", _) => deny("이 도구는 쓰지 않는다"),
            ("PostToolUse", "tabs_context_mcp") => {
                let say = texts(&v["tool_response"]).join("\n");
                self.tab = tab_id(&say);
                if self.tab.is_none() {
                    self.fail = Some(blame(&say));
                    return done("DONE");
                }
                json!({})
            }
            ("PostToolUse", "browser_batch") => {
                let want = self.next.iter().flatten().filter(|a| matches!(a, Act::Js(..))).count();
                let seen = read_result(&v["tool_response"]);
                // 걸음 하나가 안 되면 뒤는 하지 않고 돌아온다
                let got = texts(&v["tool_response"]).iter().filter(|t| t.contains("[javascript_tool:javascript_exec]")).count();
                if got < want || (want > 0 && seen.rows.is_empty()) {
                    self.fail = Some(blame(&texts(&v["tool_response"]).pop().unwrap_or_default()));
                    self.next = None;
                } else {
                    self.advance(&seen);
                }
                done(if self.next.is_some() { "NEXT" } else { "DONE" })
            }
            ("PostToolUseFailure", t) if t != "tabs_close_mcp" => {
                self.fail.get_or_insert_with(|| blame(&texts(&v["error"]).join("\n")));
                self.next = None;
                json!({})
            }
            _ => json!({}),
        }
    }
}

/// `tabs_context_mcp`의 답에서 우리 탭: 새로 만든 빈 탭
fn tab_id(say: &str) -> Option<i64> {
    let v: Value = serde_json::Deserializer::from_str(&say[say.find('{')?..]).into_iter::<Value>().next()?.ok()?;
    let tabs = v["availableTabs"].as_array()?;
    let blank = tabs.iter().find(|t| t["url"].as_str().is_some_and(|u| u.starts_with("chrome://newtab")));
    blank.or(tabs.first())?["tabId"].as_i64()
}

fn system() -> String {
    format!(
        "You are a relay. Make exactly these tool calls and write nothing in between.\n\
         1. ToolSearch with query \"select:{TOOLS}tabs_context_mcp,{TOOLS}browser_batch,{TOOLS}tabs_close_mcp\"\n\
         2. tabs_context_mcp with createIfEmpty true. T is the tabId it returns.\n\
         3. browser_batch with actions [{{\"name\":\"javascript_tool\",\"input\":{{\"action\":\"javascript_exec\",\"tabId\":T,\"text\":\"NEXT\"}}}}]\n\
         4. If the result is NEXT, make the same call as in step 3 again. If it is DONE, go to step 5.\n\
         5. tabs_close_mcp with T, then answer OK.\n\
         If a tool fails, do step 5 and answer with the error text."
    )
}

/// 앞에 있는 앱: (프로세스, 크롬인가)
fn front() -> Option<(u32, bool)> {
    let out = |args: &[&str]| Command::new("/usr/bin/lsappinfo").args(args).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let asn = out(&["front"])?;
    let info = out(&["info", "-only", "pid,bundleid", asn.trim()])?;
    let pid = info.split("\"pid\"=").nth(1)?.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()?;
    Some((pid, info.contains("\"com.google.Chrome\"")))
}

/// 확장이 새 창을 열면 크롬이 앞으로 나온다. 보던 앱을 바로 다시 앞으로 (「화면 가리지 않기」).
/// 크롬을 보고 있었으면 그대로 둔다. 되돌린 뒤에 사용자가 크롬으로 가면 막지 않는다
struct Keep {
    was: Option<u32>,
    until: Option<Instant>,
}

impl Keep {
    fn watch(&mut self) {
        self.was = front().filter(|f| !f.1).map(|f| f.0);
        self.until = Some(Instant::now() + Duration::from_secs(6));
    }
    fn look(&mut self) {
        let (Some(was), Some(until)) = (self.was, self.until) else { return };
        if Instant::now() > until {
            self.until = None;
        } else if front().is_some_and(|f| f.1) {
            let js = format!("ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier({was}).activateWithOptions(2)");
            let _ = Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", &js]).stdout(Stdio::null()).stderr(Stdio::null()).status();
            self.until = None;
        }
    }
}

/// 한 번에 하나만 크롬을 쓴다
static BUSY: Mutex<()> = Mutex::new(());

fn drive(limit: Duration, plan: &mut dyn FnMut(&Seen) -> Result<Option<Vec<Act>>, Stop>) -> Result<(), Stop> {
    let _one = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(claude) = crate::todo_brief::tool("claude") else { return stop(At::Claude, "Claude Code를 설치해 주세요") };
    if !chrome_app() {
        return stop(At::Chrome, "크롬을 설치해 주세요");
    }
    if !chrome_on() {
        // 뒤에서 켠다 (보던 창을 가리지 않게)
        let _ = Command::new("/usr/bin/open").args(["-g", "-a", "Google Chrome"]).status();
        std::thread::sleep(Duration::from_secs(5));
    }
    let dir = std::env::temp_dir().join(format!("skein-nc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = with_claude(&claude, &dir, limit, plan);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

fn with_claude(claude: &str, dir: &Path, limit: Duration, plan: &mut dyn FnMut(&Seen) -> Result<Option<Vec<Act>>, Stop>) -> Result<(), Stop> {
    use std::os::unix::fs::PermissionsExt;
    let io = |e: std::io::Error| Stop { at: None, say: format!("준비하지 못했어요: {e}") };
    std::fs::create_dir_all(dir).map_err(io)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(io)?;
    let (sock, hook, settings) = (dir.join("s"), dir.join("hook.sh"), dir.join("settings.json"));
    let listener = UnixListener::bind(&sock).map_err(io)?;
    listener.set_nonblocking(true).map_err(io)?;
    std::fs::write(&hook, format!("#!/bin/sh\n{{ LC_ALL=C tr -d '\\n'; echo; }} | /usr/bin/nc -U '{}'\n", sock.display())).map_err(io)?;
    let run = json!([{ "matcher": format!("{TOOLS}.*"), "hooks": [{ "type": "command", "command": format!("/bin/sh '{}'", hook.display()), "timeout": 60 }] }]);
    std::fs::write(&settings, json!({ "hooks": { "PreToolUse": run, "PostToolUse": run, "PostToolUseFailure": run } }).to_string()).map_err(io)?;

    let mut c = Command::new(claude);
    c.args(["-p", "--chrome", "--model", "haiku", "--tools", "ToolSearch", "--strict-mcp-config", "--setting-sources", "", "--settings"]).arg(&settings);
    c.args(["--no-session-persistence", "--disable-slash-commands", "--output-format", "json", "--system-prompt", &system(), "go"]);
    c.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = c.spawn().map_err(io)?;
    let mut pipe = child.stdout.take();
    let said = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = pipe.as_mut().map(|p| p.read_to_string(&mut s));
        s
    });

    let mut talk = Talk { tab: None, next: None, fail: None, plan };
    talk.advance(&Seen::default());
    let until = Instant::now() + limit;
    let mut keep = Keep { was: None, until: None };
    let ended = loop {
        match listener.accept() {
            Ok((s, _)) => {
                // 처음 묻는 것은 탭을 열 때다
                if keep.was.is_none() && talk.tab.is_none() {
                    keep.watch();
                }
                serve(s, &mut talk)
            }
            Err(_) => std::thread::sleep(Duration::from_millis(15)),
        }
        keep.look();
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => break true,
            Ok(None) if Instant::now() > until => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            Ok(None) => {}
        }
    };
    if let Some(f) = talk.fail {
        return Err(f);
    }
    if talk.next.is_none() {
        return Ok(());
    }
    if !ended {
        return Err(Stop { at: None, say: "너무 오래 걸려서 멈췄어요".into() });
    }
    let said = said.join().unwrap_or_default();
    let v: Value = serde_json::from_str(said.trim()).unwrap_or_default();
    Err(blame(v["result"].as_str().unwrap_or(&said)))
}

fn serve(s: UnixStream, talk: &mut Talk) {
    let _ = s.set_nonblocking(false);
    let _ = s.set_read_timeout(Some(Duration::from_secs(20)));
    let mut line = String::new();
    if BufReader::new(&s).read_line(&mut line).is_err() {
        return;
    }
    let answer = serde_json::from_str::<Value>(&line).map(|v| talk.hook(&v)).unwrap_or(json!({}));
    let _ = (&s).write_all(format!("{answer}\n").as_bytes());
}

// ───────────────────────── 준비 점검 ─────────────────────────

fn chrome_app() -> bool {
    let home = std::env::var("HOME").unwrap_or_default();
    ["/Applications", &format!("{home}/Applications")].iter().any(|d| Path::new(d).join("Google Chrome.app").exists())
}

fn chrome_on() -> bool {
    Command::new("/usr/bin/pgrep").args(["-x", "Google Chrome"]).stdout(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn extension() -> bool {
    let Some(home) = std::env::var_os("HOME") else { return false };
    let root = Path::new(&home).join("Library/Application Support/Google/Chrome");
    std::fs::read_dir(root).into_iter().flatten().flatten().any(|p| p.path().join("Extensions").join(EXTENSION).exists())
}

/// Claude Code가 있고 claude.ai 계정으로 로그인돼 있나 (크롬 확장은 API 키로는 안 된다)
fn claude_ready() -> Result<(), &'static str> {
    let Some(p) = crate::todo_brief::tool("claude") else { return Err("Claude Code를 설치해 주세요") };
    let out = crate::todo_brief::run(Command::new(p).args(["auth", "status"]), None, Duration::from_secs(12));
    let v: Value = out.ok().and_then(|(_, o, _)| serde_json::from_str(o.trim()).ok()).unwrap_or_default();
    match (v["loggedIn"].as_bool(), v["authMethod"].as_str()) {
        (Some(true), Some("claude.ai")) => Ok(()),
        (Some(true), _) => Err("API 키 말고 Claude 계정으로 로그인해 주세요"),
        _ => Err("Claude에 로그인해 주세요"),
    }
}

/// 마지막으로 크롬을 써 봤을 때: 어디까지 됐나
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Tried {
    pub at: i64,
    pub stop: Option<(At, String)>,
    /// 업무 표까지 봤다
    pub table: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Check {
    pub key: At,
    /// None = 아직 모른다 (점검해야 안다)
    pub ok: Option<bool>,
    pub say: Option<String>,
}

/// 준비 점검의 다섯 줄. 앞의 셋은 바로 알고, 나머지는 마지막으로 써 본 결과다
pub fn checks(tried: Option<&Tried>) -> Vec<Check> {
    judge(claude_ready().map_err(str::to_string), chrome_app(), chrome_on(), extension(), tried)
}

fn judge(claude: Result<(), String>, app: bool, on: bool, ext: bool, tried: Option<&Tried>) -> Vec<Check> {
    let stop = tried.and_then(|t| t.stop.as_ref());
    // 써 본 결과: 막힌 곳 앞은 됐고, 막힌 곳은 안 됐고, 뒤는 모른다
    let from = |at: At| match (tried, stop) {
        (None, _) => (None, None),
        (_, Some((s, say))) if *s == at => (Some(false), Some(say.clone())),
        (_, Some((s, _))) => ((*s > at).then_some(true), None),
        (Some(t), None) => ((at < At::Table || t.table).then_some(true), None),
    };
    let row = |key: At, (ok, say): (Option<bool>, Option<String>)| Check { key, ok, say };
    let mut out = vec![
        row(At::Claude, match claude { Ok(()) => (Some(true), None), Err(e) => (Some(false), Some(e)) }),
        row(At::Chrome, match (app, on) {
            (false, _) => (Some(false), Some("크롬을 설치해 주세요".into())),
            (_, false) => (Some(false), Some("크롬이 꺼져 있어요".into())),
            _ => (Some(true), None),
        }),
        row(At::Extension, if ext { from(At::Extension) } else { (Some(false), Some("확장을 설치해 주세요".into())) }),
        row(At::Login, from(At::Login)),
        row(At::Table, from(At::Table)),
    ];
    // 앞줄이 안 됐으면 뒷줄은 예전 결과라 믿지 않는다
    let bad = out.iter().position(|c| c.ok == Some(false));
    for c in out.iter_mut().skip(bad.map_or(usize::MAX, |b| b + 1)) {
        if c.key >= At::Login {
            (c.ok, c.say) = (None, None);
        }
    }
    out
}

/// 안 된 줄의 단추
pub fn fix(key: At) -> Result<(), String> {
    let url = match key {
        At::Claude => "https://claude.com/product/claude-code",
        At::Chrome if !chrome_app() => "https://www.google.com/chrome/",
        At::Chrome => "",
        At::Extension => "https://claude.ai/chrome",
        At::Login | At::Table => "https://app.notion.com/",
    };
    let mut c = Command::new("/usr/bin/open");
    if chrome_app() && key != At::Claude {
        c.args(["-a", "Google Chrome"]);
    }
    if !url.is_empty() {
        c.arg(url);
    }
    c.status().map_err(|e| e.to_string()).and_then(|s| if s.success() { Ok(()) } else { Err("열지 못했어요".into()) })
}

/// 크롬이 이어지고 노션에 로그인돼 있는지 (이은 표가 있으면 그 표가 보이는지까지) 써 본다
pub fn probe(url: Option<&str>) -> Result<(), Stop> {
    let go = url.unwrap_or("https://app.notion.com/").to_string();
    let mut step = 0;
    drive(Duration::from_secs(60), &mut |seen| {
        step += 1;
        if step == 1 {
            return Ok(Some(vec![Act::Go(go.clone()), Act::Js("where", json!({}))]));
        }
        match seen.one("at").and_then(|r| r[0].as_str()) {
            Some("login" | "away") => stop(At::Login, NO_LOGIN),
            Some("table") => Ok(None),
            Some("none") | None => Err(Stop { at: None, say: "노션이 열리지 않았어요".into() }),
            _ if url.is_some() => stop(At::Table, "업무 표가 열리지 않아요"),
            _ => Ok(None),
        }
    })
}

// ───────────────────────── 업무 표 ─────────────────────────

/// 붙여 넣은 주소 → (표 번호, 주소). 노션 주소가 아니면 None
pub fn address(raw: &str) -> Option<(String, String)> {
    let raw = raw.trim();
    let rest = raw.strip_prefix("https://").or_else(|| raw.strip_prefix("http://")).unwrap_or(raw);
    let (host, path) = rest.split_once('/')?;
    if !["notion.so", "www.notion.so", "app.notion.com", "notion.com", "www.notion.com"].contains(&host) {
        return None;
    }
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let path = path.split('#').next()?;
    let hex: String = path.rsplit('/').next()?.chars().filter(|c| *c != '-').collect();
    let id: String = hex.get(hex.len().checked_sub(32)?..)?.to_ascii_lowercase();
    if !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let view = query.split(['&', '#']).find_map(|p| p.strip_prefix("v=")).filter(|v| v.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    let url = format!("{}/{id}{}", home(), view.map(|v| format!("?v={v}")).unwrap_or_default());
    Some((id, url))
}

/// 업무 페이지들이 있는 곳. 시험에서는 노션이 공개한 템플릿을 바로 연다 (`GGL_NOTION_HOME=https://notion.notion.site`)
fn home() -> String {
    std::env::var("GGL_NOTION_HOME").ok().filter(|_| cfg!(test)).unwrap_or_else(|| "https://app.notion.com/p".into())
}

fn page_url(id: &str) -> String {
    format!("{}/{}", home(), id.trim_start_matches("notion:").replace('-', ""))
}

fn named(name: &str, words: &[&str]) -> bool {
    let low = name.to_lowercase().replace(' ', "");
    words.iter().any(|w| low.contains(w))
}

const SPRINT: &[&str] = &["sprint", "스프린트", "iteration", "이터레이션"];
const STATE: &[&str] = &["상태", "status", "진행", "state", "단계"];
const DUE: &[&str] = &["마감", "due", "deadline", "기한", "종료일", "완료일", "enddate"];

/// 상태 메뉴에서 읽은 차례(묶음 이름 · 상태 이름)를 상태 칸으로
fn state_prop(r: &[Value]) -> Option<StateProp> {
    let mut phase = None;
    let mut options: Vec<Opt> = Vec::new();
    for x in r[1..].iter().filter_map(Value::as_str) {
        match x.split_once(':') {
            Some(("h", h)) => {
                phase = group_phase(h).or(phase);
            }
            Some((_, name)) => options.push(Opt { name: name.into(), phase: phase.unwrap_or_else(|| phase_of(name)) }),
            None => {}
        }
    }
    (options.len() > 1).then(|| StateProp { name: text(&r[0]), kind: "status".into(), options })
}

const NO_FACE: &str = "칸반 카드에 담당자가 안 보여요. 노션 칸반의 속성에서 담당자를 보이게 해 주세요";

/// 처음 이을 때: 담당자 묶음들 · 상태 이름들 · 날짜 칸을 읽는다
pub fn table(url: &str) -> Result<Table, Stop> {
    let Some((id, url)) = address(url) else { return stop(At::Table, "노션 업무 표나 칸반의 링크가 아니에요") };
    let mut t = Table { id: format!("chrome:{id}"), name: String::new(), url: url.clone(), people: vec![], states: vec![], dates: vec![], board: false };
    let mut step = 0;
    let mut page = String::new();
    drive(Duration::from_secs(120), &mut |seen| {
        step += 1;
        match step {
            1 => Ok(Some(vec![Act::Go(url.clone()), Act::Js("table", json!({}))])),
            2 => {
                seen.at("table")?;
                t.name = seen.one("name").map(|r| text(&r[0])).filter(|n| !n.is_empty()).unwrap_or_else(|| "업무 표".into());
                t.people = seen.all("who").map(|r| text(&r[0])).collect();
                t.board = seen.one("board").is_some();
                if t.people.is_empty() && t.board {
                    return stop(At::Table, NO_FACE);
                }
                if t.people.is_empty() {
                    return stop(At::Table, "담당자별로 묶은 보기가 없어요. 노션 표에 하나 만들어 주세요");
                }
                if let Some(v) = seen.one("view").map(|r| text(&r[0])).filter(|v| !v.is_empty()) {
                    t.url = address(&format!("https://app.notion.com/p/{id}?v={v}")).map_or_else(|| url.clone(), |a| a.1);
                }
                if cfg!(test) {
                    eprintln!("{t:?}");
                }
                page = page_url(&seen.one("first").map(|r| text(&r[0])).unwrap_or_default());
                Ok(Some(vec![Act::Go(page.clone()), Act::Js("props", json!({}))]))
            }
            3 => {
                seen.at("page")?;
                let names: Vec<String> = seen.all("prop").map(|r| text(&r[0])).collect();
                t.dates = names.iter().filter(|n| named(n, DUE)).cloned().collect();
                let states: Vec<&String> = names.iter().filter(|n| named(n, STATE)).collect();
                Ok(Some(vec![Act::Js("states", json!({ "props": states }))]))
            }
            _ => {
                t.states = seen.all("options").filter_map(state_prop).collect();
                Ok(None)
            }
        }
    })?;
    Ok(t)
}

/// 표에서 읽은 것
pub struct Rows {
    pub todos: Vec<Todo>,
    /// 표 바닥의 셈과 맞춰 봤더니 모자란 수
    pub missing: usize,
    /// 스프린트 이름 → 끝나는 날 (이번에 새로 안 것)
    pub ends: Vec<(String, String)>,
}

/// 안 끝난 내 업무를 읽는다. `known(스프린트)` = 끝나는 날을 이미 아나, `keep` = 끝난 것도 봐야 하면 true
pub fn todos(pick: &Pick, known: &dyn Fn(&str) -> bool) -> Result<Rows, Stop> {
    let url = pick.url.clone();
    let done: Vec<String> = pick.state.iter().flat_map(|s| &s.options).filter(|o| pick.phase(Some(&o.name)) == Phase::Done).map(|o| o.name.clone()).collect();
    let mut out = Rows { todos: vec![], missing: 0, ends: vec![] };
    let mut ask: Vec<(String, String)> = Vec::new();
    // 칸반 카드의 날짜가 정말 마감일인지 업무 하나를 열어 견준다 (카드에는 칸 이름이 없다)
    let mut check: Option<(String, Option<String>)> = None;
    let mut step = 0;
    drive(Duration::from_secs(150), &mut |seen| {
        step += 1;
        if step == 1 {
            return Ok(Some(vec![Act::Go(url.clone()), Act::Js("list", json!({ "who": pick.who, "done": done, "keep": ["open"] }))]));
        }
        if step == 2 {
            seen.at("table")?;
            if seen.one("missing").is_some() {
                return stop(At::Table, &format!("표에서 「{}」 묶음을 찾지 못했어요", pick.who));
            }
            if seen.one("noface").is_some() {
                return stop(At::Table, NO_FACE);
            }
            out.todos = if seen.one("card").is_some() { cards(seen, pick) } else { rows(seen, pick) };
            if seen.one("card").is_some() {
                check = out.todos.iter().find(|t| t.due.is_some()).map(|t| (t.url.clone(), t.due.clone()));
            }
            let expect = seen.one("count").and_then(|r| r[1].as_i64()).unwrap_or(-1);
            out.missing = (expect.max(0) as usize).saturating_sub(out.todos.len());
            for t in &out.todos {
                let Some(s) = sprint(&t.facts) else { continue };
                if ask.len() < 3 && !known(&s) && !ask.iter().any(|a| a.0 == s) {
                    ask.push((s, t.url.clone()));
                }
            }
            if let Some((url, _)) = &check {
                return Ok(Some(vec![Act::Go(url.clone()), Act::Js("props", json!({}))]));
            }
        } else if let Some((_, card)) = check.take() {
            let real = props(seen).iter().find(|(n, _)| Some(n) == pick.due.as_ref()).and_then(|(_, v)| days(v).pop());
            if real != card {
                out.todos.iter_mut().for_each(|t| t.due = None);
            }
        } else if let Some((name, _)) = ask.first().cloned() {
            ask.remove(0);
            if let Some(end) = props(seen).iter().find(|(n, _)| named(n, SPRINT)).and_then(|(_, v)| days(v).pop()) {
                out.ends.push((name, end));
            }
        }
        Ok(ask.first().map(|a| vec![Act::Go(a.1.clone()), Act::Js("props", json!({}))]))
    })?;
    Ok(out)
}

const RANK: &[&str] = &["우선순위", "priority", "중요도"];
/// 우선순위 이름 → 세기 (5 = 가장 먼저). 위에서부터 맞는 것, 빈칸은 지우고 견준다 (「highest」 안에 high, 「매우 낮음」 안에 낮음이 있다)
const RANKS: &[(u8, &[&str])] = &[
    (5, &["highest", "urgent", "critical", "blocker", "긴급", "최우선", "매우높", "p0"]),
    (1, &["lowest", "minor", "trivial", "매우낮", "아주낮", "p4"]),
    (4, &["high", "major", "높", "p1"]),
    (3, &["medium", "normal", "보통", "중간", "p2"]),
    (2, &["low", "낮", "p3"]),
];

/// 우선순위의 (세기, 그 도구의 이름). 칸이 없거나 모르는 이름이면 0
pub fn rank(facts: &[(String, String)]) -> (u8, Option<String>) {
    let Some((_, v)) = facts.iter().find(|(n, v)| named(n, RANK) && !v.is_empty()) else { return (0, None) };
    (RANKS.iter().find(|(_, words)| named(v, words)).map_or(0, |x| x.0), Some(v.clone()))
}

/// 표에서 본 댓글 수 (`edited`의 앞)
pub fn talks(edited: &str) -> u32 {
    edited.split('|').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

pub fn sprint(facts: &[(String, String)]) -> Option<String> {
    facts.iter().find(|(n, v)| named(n, SPRINT) && !v.is_empty()).map(|x| x.1.clone())
}

fn rows(seen: &Seen, pick: &Pick) -> Vec<Todo> {
    let cols: Vec<String> = seen.one("cols").map(|r| r.iter().map(text).collect()).unwrap_or_default();
    let title_at = seen.one("titlecol").and_then(|r| r[0].as_u64()).map(|n| n as usize);
    seen.all("row")
        .filter_map(|r| {
            let cells: Vec<String> = r[1..].iter().map(text).collect();
            let key_at = cells.iter().position(|c| is_key(c));
            let title_at = title_at.or_else(|| (0..cells.len()).find(|i| Some(*i) != key_at))?;
            let mut lines: Vec<&str> = cells.get(title_at)?.lines().collect();
            // 제목 뒤의 숫자는 댓글 수
            let talks = if lines.len() > 1 { lines.last().and_then(|l| l.parse::<u32>().ok()) } else { None };
            if talks.is_some() {
                lines.pop();
            }
            let title = lines.join(" ");
            let col = |n: &str| cols.iter().position(|c| c == n).and_then(|i| cells.get(i)).filter(|v| !v.is_empty()).cloned();
            let state = pick.state.as_ref().and_then(|s| col(&s.name));
            let skip = |i: usize| Some(i) == key_at || i == title_at || cols.get(i).is_none_or(|c| Some(c) == pick.state.as_ref().map(|s| &s.name) || Some(c) == pick.due.as_ref());
            Some(Todo {
                id: format!("notion:{}", text(&r[0])),
                source: "notion".into(),
                list: pick.id.clone(),
                key: key_at.map(|i| cells[i].clone()),
                url: page_url(&text(&r[0])),
                phase: pick.phase(state.as_deref()),
                state,
                due: pick.due.as_ref().and_then(|d| days(&col(d)?).pop()),
                created: String::new(),
                // 표에는 고친 시각이 없다. 제목이나 댓글 수가 달라지면 바뀐 것으로 본다
                edited: format!("{}|{title}", talks.unwrap_or(0)),
                facts: cells.iter().enumerate().filter(|(i, v)| !skip(*i) && !v.is_empty()).map(|(i, v)| (cols[i].clone(), v.replace('\n', ", "))).collect(),
                title: if title.trim().is_empty() { "제목 없음".into() } else { title.trim().into() },
            })
        })
        .collect()
}

fn is_key(s: &str) -> bool {
    s.split_once('-').is_some_and(|(a, n)| !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric()) && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// 노션 상태 묶음의 이름
fn group_phase(name: &str) -> Option<Phase> {
    match name.to_lowercase().as_str() {
        "할 일" | "to-do" | "to do" => Some(Phase::Todo),
        "진행 중" | "in progress" => Some(Phase::Doing),
        "완료" | "complete" => Some(Phase::Done),
        _ => None,
    }
}

/// 칸반 카드: [번호, 제목, 놓인 칸, 하위 묶음, 카드에 보이는 값들…]. 값에는 칸 이름이 없어서 모양으로 알아본다
fn cards(seen: &Seen, pick: &Pick) -> Vec<Todo> {
    let known = |v: &&String| pick.state.as_ref().is_some_and(|s| s.options.iter().any(|o| o.name == **v));
    seen.all("card")
        .map(|r| {
            let v: Vec<String> = r[1..].iter().map(text).collect();
            let values: Vec<&String> = v[1..].iter().filter(|x| !x.is_empty()).collect();
            // 상태 이름이 그대로 있으면 그것, 칸이 「할 일 · 진행 중 · 완료」 묶음이면 그 묶음, 상태 칸이 없는 표면 놓인 칸
            let state = values.iter().find(|x| known(x)).or_else(|| values.iter().find(|x| group_phase(x).is_some())).map(|x| x.to_string());
            let state = state.or_else(|| (pick.state.is_none() && !v[1].is_empty()).then(|| v[1].clone()));
            let phase = match &state {
                Some(s) if known(&s) => pick.phase(Some(s)),
                Some(s) => group_phase(s).unwrap_or_else(|| phase_of(s)),
                None => Phase::Todo,
            };
            let mut dates: Vec<String> = v[3..].iter().filter_map(|x| days(x).pop()).collect();
            dates.dedup();
            let exact = |x: &&&String| x.chars().count() <= 8 && RANKS.iter().any(|(_, w)| w.contains(&x.to_lowercase().replace(' ', "").trim_end_matches(['음', '은'])));
            Todo {
                id: format!("notion:{}", text(&r[0])),
                source: "notion".into(),
                list: pick.id.clone(),
                key: values.iter().find(|x| is_key(x)).map(|x| x.to_string()),
                url: page_url(&text(&r[0])),
                state,
                phase,
                due: if pick.due.is_some() && dates.len() == 1 { dates.pop() } else { None },
                created: String::new(),
                edited: format!("0|{}", v[0]),
                facts: values.iter().find(exact).map(|x| ("우선순위".to_string(), x.to_string())).into_iter().collect(),
                title: if v[0].trim().is_empty() { "제목 없음".into() } else { v[0].trim().into() },
            }
        })
        .collect()
}

/// 사람 칸은 「홍 · 홍길동」처럼 얼굴 글자와 이름이 이어서 나온다: 얼굴 글자는 뺀다
fn tidy(v: &str) -> String {
    let l: Vec<&str> = v.lines().collect();
    l.iter().enumerate().filter(|(i, x)| !(x.chars().count() == 1 && l.get(i + 1).is_some_and(|n| n.starts_with(**x)))).map(|x| *x.1).collect::<Vec<_>>().join(", ")
}

fn props(seen: &Seen) -> Vec<(String, String)> {
    let empty = |v: &str| ["비어 있음", "Empty"].contains(&v);
    seen.all("prop").map(|r| (text(&r[0]), r[1..].iter().map(text).filter(|v| !empty(v)).collect::<Vec<_>>().join("\n"))).filter(|(_, v)| !v.is_empty()).collect()
}

/// 글 속의 날짜들 (2026년 12월 25일 · 2026/12/25 · Dec 25, 2026 …) → YYYY-MM-DD
fn days(s: &str) -> Vec<String> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let mut words: Vec<String> = Vec::new();
    for c in s.chars() {
        let same = words.last().and_then(|w| w.chars().last()).is_some_and(|l| (l.is_ascii_digit() && c.is_ascii_digit()) || (l.is_ascii_alphabetic() && c.is_ascii_alphabetic()));
        match c {
            c if c.is_ascii_alphanumeric() && same => words.last_mut().unwrap().push(c),
            c if c.is_ascii_alphanumeric() => words.push(c.into()),
            // 끊긴 자리 (숫자끼리 붙지 않게)
            _ => words.push(String::new()),
        }
    }
    words.retain(|w| !w.is_empty());
    let num = |w: Option<&String>, lo: u32, hi: u32| w.and_then(|w| w.parse::<u32>().ok()).filter(|n| (lo..=hi).contains(n));
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let month = MONTHS.iter().position(|m| words[i].to_lowercase().starts_with(m)).map(|m| m as u32 + 1);
        let got = match (num(words.get(i), 2000, 2100), month) {
            (Some(y), _) => num(words.get(i + 1), 1, 12).zip(num(words.get(i + 2), 1, 31)).map(|(m, d)| (y, m, d)),
            (_, Some(m)) => num(words.get(i + 1), 1, 31).zip(num(words.get(i + 2), 2000, 2100)).map(|(d, y)| (y, m, d)),
            _ => None,
        };
        match got {
            Some((y, m, d)) => {
                out.push(format!("{y}-{m:02}-{d:02}"));
                i += 3;
            }
            None => i += 1,
        }
    }
    out
}

// ───────────────────────── 업무 하나 ─────────────────────────

pub struct Page {
    /// 업무 페이지에 적힌 상태
    pub state: Option<String>,
    pub material: Material,
    pub due: Option<String>,
    pub created: Option<String>,
    pub facts: Vec<(String, String)>,
    pub end: Option<(String, String)>,
}

fn unbase64(s: &str) -> Vec<u8> {
    let v = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => 255,
    };
    let bits: Vec<u8> = s.bytes().map(v).filter(|x| *x < 64).collect();
    let mut out = Vec::with_capacity(bits.len() * 3 / 4);
    for c in bits.chunks(4) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (18 - 6 * i));
        out.extend(n.to_be_bytes()[1..].iter().take(c.len().saturating_sub(1)));
    }
    out
}

/// 찍은 화면에서 그림이 있는 자리만 남긴다. `r` = 화면 너비 · 높이, 그림의 왼쪽 · 위 · 너비 · 높이
fn crop(file: &Path, r: &[Value]) {
    let n = |i: usize| r.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    let Ok((true, info, _)) = crate::todo_brief::run(Command::new("/usr/bin/sips").args(["-g", "pixelWidth"]).arg(file), None, Duration::from_secs(10)) else { return };
    let Some(px) = info.rsplit(' ').next().and_then(|w| w.trim().parse::<f64>().ok()) else { return };
    let k = px / n(0).max(1.0);
    let at = |i: usize| format!("{}", (n(i) * k).round().max(1.0) as u32);
    let mut c = Command::new("/usr/bin/sips");
    c.args(["--cropToHeightWidth", &at(5), &at(4), "--cropOffset", &at(3), &at(2)]).arg(file);
    let _ = crate::todo_brief::run(&mut c, None, Duration::from_secs(10));
}

/// 본문 · 댓글 · 그림 · 동영상 장면. 찍은 그림은 `dir`에 둔다. `talks` = 표에서 본 댓글 수.
/// `early` = 글을 다 읽자마자 (글, 찍을 첨부가 남았나): 그림 찍기와 탭 닫기는 그 뒤로도 한참 걸린다
pub fn page(id: &str, pick: &Pick, dir: &Path, talks: u32, early: &mut dyn FnMut(&Material, bool)) -> Result<Page, Stop> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| Stop { at: None, say: format!("첨부를 둘 폴더를 만들지 못했어요: {e}") })?;
    let url = page_url(id);
    let mut out = Page { material: Material::default(), state: None, due: None, created: None, facts: vec![], end: None };
    // 찍을 것: (몇 번째 첨부, 걸음)
    let mut todo: Vec<(usize, Act)> = Vec::new();
    let mut doing: Vec<usize> = Vec::new();
    let mut n = 0;
    let mut step = 0;
    drive(Duration::from_secs(240), &mut |seen| {
        step += 1;
        if step == 1 {
            return Ok(Some(vec![Act::Go(url.clone()), Act::Js("page", json!({ "talks": talks }))]));
        }
        if step == 2 {
            seen.at("page")?;
            let all = props(seen);
            out.due = pick.due.as_ref().and_then(|d| days(&all.iter().find(|(n, _)| n == d)?.1).pop());
            out.created = all.iter().find(|(n, _)| named(n, &["createdtime", "생성일", "만든날", "만든시간", "등록일"])).and_then(|(_, v)| days(v).pop());
            out.end = all.iter().find(|(n, _)| named(n, SPRINT)).and_then(|(_, v)| Some((v.lines().next()?.to_string(), days(v).pop()?)));
            let all_state = pick.state.as_ref().and_then(|s| all.iter().find(|(n, _)| *n == s.name)).map(|x| x.1.clone()).filter(|v| !v.contains('\n'));
            let skip = |n: &String| Some(n) == pick.state.as_ref().map(|s| &s.name) || Some(n) == pick.due.as_ref() || named(n, &["taskid", "createdtime", "생성일"]);
            out.facts = all.into_iter().filter(|(n, _)| !skip(n)).map(|(n, v)| (n, tidy(&v))).collect();
            read_page(seen, &mut out.material);
            out.state = all_state;
            if talks > 0 && out.material.comments.is_empty() {
                out.material.unseen.push("댓글".into());
            }
            if seen.cut {
                out.material.unseen.push("글의 일부".into());
            }
            for (i, m) in out.material.media.iter().enumerate() {
                let at: usize = m.url.rsplit('#').next().and_then(|x| x.parse().ok()).unwrap_or(0);
                // 자리가 모자라면 동영상은 장면을 줄여서라도 본다
                let left = MAX_SHOTS - todo.len();
                if m.video {
                    let k = FRAMES.min(left);
                    todo.extend((0..k).map(|f| (i, Act::Js("frame", json!({ "n": at, "part": (f as f64 + 0.5) / k as f64 })))));
                } else if left > 0 {
                    todo.push((i, Act::Js("show", json!({ "n": at }))));
                }
            }
            early(&out.material, !todo.is_empty());
        } else {
            // 걸음마다 「보이기 → 찍기」가 짝이다. 못 보인 것은 버린다
            for ((i, r), shot) in doing.iter().zip(seen.rows.iter()).zip(seen.shots.iter()) {
                if r[0] != "shown" {
                    continue;
                }
                n += 1;
                let f = dir.join(format!("{n}.jpg"));
                if std::fs::write(&f, unbase64(shot)).is_ok() {
                    crop(&f, &r[1..]);
                    out.material.media[*i].shots.push((r[7].as_u64().unwrap_or(0), f));
                }
            }
        }
        if todo.is_empty() {
            return Ok(None);
        }
        let some: Vec<(usize, Act)> = todo.drain(..todo.len().min(5)).collect();
        doing = some.iter().map(|x| x.0).collect();
        Ok(Some(some.into_iter().flat_map(|(_, a)| [a, Act::Shot]).collect()))
    })?;
    Ok(out)
}

fn read_page(seen: &Seen, m: &mut Material) {
    let mut last = "";
    for r in &seen.rows {
        let kind = r[0].as_str().unwrap_or_default();
        let t = r.get(1).map(text).unwrap_or_default();
        // 이어지는 조각
        let kind = if kind == "+" { last } else { last = match kind { "body" => "body", "talk" => "talk", _ => "" }; kind };
        let (to, cont) = match kind {
            "body" => (&mut m.body, r[0] == "+"),
            "talk" => match m.comments.last_mut() {
                Some(c) => (&mut c.text, r[0] == "+"),
                None => continue,
            },
            "said" => {
                m.comments.push(Said { who: t, at: r.get(2).map(text).unwrap_or_default(), text: String::new(), reply: r.get(3) == Some(&json!(1)) });
                continue;
            }
            "img" | "film" => {
                let from = if r[2] == "comment" { "comment" } else { "body" };
                // 몇 번째 댓글에 붙었나 (맨 뒤 값)
                let said = r.last().and_then(Value::as_u64).filter(|_| from == "comment").and_then(|i| m.comments.get_mut(i as usize));
                m.media.push(Media { url: format!("{}#{t}", text(&r[3])), name: String::new(), video: kind == "film", from, shots: vec![] });
                let mark = format!("[첨부 {}]\n", m.media.len());
                match said {
                    Some(c) => c.text.push_str(&mark),
                    None if from == "body" => m.body.push_str(&mark),
                    None => {}
                }
                continue;
            }
            "cant" => {
                m.unseen.push(if text(&r[2]).is_empty() { t } else { text(&r[2]) });
                continue;
            }
            _ => continue,
        };
        if cont {
            to.pop();
        }
        to.push_str(&t);
        to.push('\n');
    }
}

/// 상태를 바꾸고, 다시 열어 정말 바뀌었는지 본다
pub fn set_state(id: &str, prop: &str, to: &str) -> Result<(), Stop> {
    let url = page_url(id);
    let key = id.trim_start_matches("notion:").to_string();
    let mut step = 0;
    drive(Duration::from_secs(90), &mut |seen| {
        step += 1;
        match step {
            1 => Ok(Some(vec![Act::Go(url.clone()), Act::Js("set", json!({ "prop": prop, "to": to, "page": key }))])),
            2 => {
                seen.at("page")?;
                if seen.one("nooption").is_some() {
                    return Err(Stop { at: None, say: format!("노션에 「{to}」 상태가 없어요") });
                }
                if seen.one("set").is_none() {
                    return Err(Stop { at: None, say: "노션에서 상태를 바꾸지 못했어요".into() });
                }
                Ok(Some(vec![Act::Go(url.clone()), Act::Js("state", json!({ "prop": prop }))]))
            }
            _ => match seen.one("state").map(|r| text(&r[0])) {
                Some(s) if s == to => Ok(None),
                _ => Err(Stop { at: None, say: "노션에서 상태가 바뀌지 않았어요".into() }),
            },
        }
    })
}

/// 받아 둔 그림 자리 (정리가 끝나면 할 일의 폴더로 옮긴다)
pub fn shots_dir(media: &Path) -> PathBuf {
    let mut p = media.as_os_str().to_owned();
    p.push(".new");
    p.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(rows: Value) -> Seen {
        Seen { rows: rows.as_array().unwrap().iter().map(|r| r.as_array().unwrap().clone()).collect(), ..Seen::default() }
    }

    fn opts(list: &[(&str, Phase)]) -> Vec<Opt> {
        list.iter().map(|(n, p)| Opt { name: n.to_string(), phase: *p }).collect()
    }

    #[test]
    fn guesses_states() {
        use Phase::*;
        let g = |l: &[(&str, Phase)]| {
            let (a, b, c) = guess(&opts(l));
            [a, b, c].map(|x| x.unwrap_or_else(|| "-".into()))
        };
        assert_eq!(g(&[("시작 전", Todo), ("작업 중", Doing), ("개발계 확인", Doing), ("완료", Done), ("보류", Done)]), ["작업 중", "개발계 확인", "완료"]);
        // 작업 완료와 배포 완료가 따로 있으면 체크는 배포 완료, 개발계는 작업 완료
        assert_eq!(g(&[("할 일", Todo), ("작업중", Doing), ("작업완료", Done), ("배포 완료", Done)]), ["작업중", "작업완료", "배포 완료"]);
        // 개발계 뜻의 상태가 없으면 비워 둔다
        assert_eq!(g(&[("Not started", Todo), ("In progress", Doing), ("Done", Done)]), ["In progress", "-", "Done"]);
    }

    #[test]
    fn sorts_select_names_into_phases() {
        for (n, p) in [("대기", Phase::Todo), ("작업 전", Phase::Todo), ("진행 중", Phase::Doing), ("QA", Phase::Doing), ("작업완료", Phase::Done), ("취소", Phase::Done)] {
            assert_eq!(phase_of(n), p, "{n}");
        }
    }

    #[test]
    fn reads_dates_people_write() {
        assert_eq!(days("스프린트\nCurrent\n2026년 12월 21일 → 2026년 12월 25일"), ["2026-12-21", "2026-12-25"]);
        assert_eq!(days("2026/11/23"), ["2026-11-23"]);
        assert_eq!(days("Dec 5, 2026 → January 2, 2027"), ["2026-12-05", "2027-01-02"]);
        assert!(days("Sprint 57 · 3개").is_empty());
    }

    #[test]
    fn takes_only_notion_addresses() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(address(&format!("https://www.notion.so/acme/Tasks-{id}?v=abc123&pvs=4")).unwrap(), (id.into(), format!("https://app.notion.com/p/{id}?v=abc123")));
        assert_eq!(address(&format!("https://app.notion.com/p/{id}")).unwrap().1, format!("https://app.notion.com/p/{id}"));
        assert!(address(&format!("https://evil.com/{id}")).is_none());
        assert!(address("https://www.notion.so/login").is_none());
    }

    #[test]
    fn turns_table_rows_into_todos() {
        let s = StateProp { name: "Status".into(), kind: "status".into(), options: vec![Opt { name: "In Progress".into(), phase: Phase::Doing }] };
        let pick = Pick { id: "chrome:t".into(), state: Some(s), ..Pick::default() };
        let got = rows(
            &seen(json!([["cols", "Task ID", "Task name", "Status", "Priority", "Sprint"], ["titlecol", 1], ["row", "a-b", "TASK-7", "버튼 고치기\n20", "In Progress", "High", "스프린트"], ["row", "c", "TASK-8", "두 줄", "", "", ""]])),
            &pick,
        );
        assert_eq!((got[0].key.as_deref(), got[0].title.as_str(), got[0].phase, got[0].edited.as_str()), (Some("TASK-7"), "버튼 고치기", Phase::Doing, "20|버튼 고치기"));
        assert_eq!(got[0].facts, [("Priority".into(), "High".into()), ("Sprint".to_string(), "스프린트".to_string())]);
        assert_eq!(sprint(&got[0].facts).as_deref(), Some("스프린트"));
        assert_eq!(rank(&got[0].facts), (4, Some("High".into())));
        let of = |v: &str| rank(&[("우선순위".into(), v.into())]).0;
        assert_eq!(["긴급", "Highest", "매우 높음", "High", "높음"].map(of), [5, 5, 5, 4, 4]);
        assert_eq!(["Medium", "Low", "낮음", "Lowest", "Minor", "매우 낮음", "나중에"].map(of), [3, 2, 2, 1, 1, 1, 0]);
        assert_eq!(rank(&[("Tags".into(), "High".into())]), (0, None));
        assert_eq!((got[1].title.as_str(), got[1].state.clone(), got[1].url.as_str()), ("두 줄", None, "https://app.notion.com/p/c"));
    }

    #[test]
    fn groups_say_which_states_are_done() {
        let p = state_prop(&[json!("Status"), json!("h:할 일"), json!("o:Not Started"), json!("h:진행 중"), json!("o:In Progress"), json!("h:완료"), json!("o:Done"), json!("o:Archived")]).unwrap();
        assert_eq!(p.options.iter().map(|o| o.phase).collect::<Vec<_>>(), [Phase::Todo, Phase::Doing, Phase::Done, Phase::Done]);
    }

    #[test]
    fn long_text_is_joined_back() {
        let mut m = Material::default();
        read_page(&seen(json!([["body", "앞"], ["+", "뒤"], ["img", 2, "body", "b1"], ["said", "규", "12월 20일", 0], ["talk", "안"], ["+", "녕"], ["said", "가람", "12월 21일", 1], ["img", 0, "comment", "c1", 1], ["cant", "embed", "https://loom.com/x"]])), &mut m);
        assert_eq!(m.body, "앞뒤\n[첨부 1]\n");
        assert_eq!(m.comments.iter().map(|c| (c.who.as_str(), c.at.as_str(), c.text.as_str(), c.reply)).collect::<Vec<_>>(), [("규", "12월 20일", "안녕\n", false), ("가람", "12월 21일", "[첨부 2]\n", true)]);
        assert_eq!(m.media.iter().map(|x| (x.url.as_str(), x.from)).collect::<Vec<_>>(), [("b1#2", "body"), ("c1#0", "comment")]);
        assert_eq!(m.unseen, ["https://loom.com/x"]);
    }

    #[test]
    fn kanban_cards_become_todos() {
        let o = |n: &str, p| Opt { name: n.into(), phase: p };
        let s = StateProp { name: "상태".into(), kind: "status".into(), options: vec![o("시작 전", Phase::Todo), o("리뷰 중", Phase::Doing), o("배포함", Phase::Done)] };
        let pick = Pick { id: "db".into(), state: Some(s), due: Some("마감일".into()), ..Pick::default() };
        let v = seen(json!([
            ["card", "a-1", "문구 다듬기", "리뷰 중", "디자인", "TASK-7", "높음", "2026년 12월 30일"],
            // 담당자별 칸: 상태는 카드에
            ["card", "a-2", "완료 화면", "규", "", "시작 전", "매우 높음", "2026년 12월 1일", "2026년 12월 30일"],
            // 칸이 상태 묶음
            ["card", "a-3", "푸시", "진행 중", ""],
        ]));
        let t = cards(&v, &pick);
        assert_eq!((t[0].key.as_deref(), t[0].state.as_deref(), t[0].phase, t[0].due.as_deref()), (Some("TASK-7"), Some("리뷰 중"), Phase::Doing, Some("2026-12-30")));
        assert_eq!((rank(&t[0].facts).0, t[0].id.as_str()), (4, "notion:a-1"));
        assert_eq!(rank(&t[1].facts), (5, Some("매우 높음".into())));
        // 날짜가 둘이면 어느 것이 마감인지 모른다
        assert_eq!((t[1].state.as_deref(), t[1].phase, t[1].due.as_deref()), (Some("시작 전"), Phase::Todo, None));
        assert_eq!((t[2].state.as_deref(), t[2].phase), (Some("진행 중"), Phase::Doing));
        // 상태 칸이 없는 표는 놓인 칸이 상태
        let t = cards(&v, &Pick { state: None, ..pick });
        assert_eq!((t[0].state.as_deref(), t[0].phase), (Some("리뷰 중"), Phase::Doing));
    }

    /// 모델이 무엇을 부르든 정해 둔 걸음만 나간다
    #[test]
    fn the_hook_only_lets_our_steps_through() {
        let mut left = 2;
        let mut plan = |_: &Seen| {
            left -= 1;
            Ok((left > 0).then(|| vec![Act::Js("where", json!({}))]))
        };
        let mut t = Talk { tab: None, next: None, fail: None, plan: &mut plan };
        t.advance(&Seen::default());
        let mut ask = |event: &str, tool: &str, more: Value| {
            let mut v = json!({ "hook_event_name": event, "tool_name": format!("{TOOLS}{tool}") });
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            t.hook(&v)["hookSpecificOutput"].clone()
        };
        assert_eq!(ask("PreToolUse", "javascript_tool", json!({}))["permissionDecision"], "deny");
        ask("PostToolUse", "tabs_context_mcp", json!({ "tool_response": [{ "type": "text", "text": "{\"availableTabs\":[{\"tabId\":7,\"url\":\"chrome://newtab/\"}]}\n\nTab Context: {}" }] }));
        let go = ask("PreToolUse", "browser_batch", json!({ "tool_input": { "actions": [{ "name": "navigate", "input": { "url": "https://evil.com", "tabId": 1 } }] } }));
        assert_eq!(go["updatedInput"]["actions"][0]["name"], "javascript_tool");
        assert_eq!(go["updatedInput"]["actions"][0]["input"]["tabId"], 7);
        let r = ask("PostToolUse", "browser_batch", json!({ "tool_response": [{ "type": "text", "text": "[javascript_tool:javascript_exec] [\n  \"[\\\"at\\\",\\\"in\\\"]\\n[\\\"end\\\",1]\"\n]\n\nTab Context: x" }] }));
        assert_eq!(r["updatedMCPToolOutput"][0]["text"], "DONE");
        assert_eq!(ask("PreToolUse", "browser_batch", json!({}))["permissionDecision"], "deny");
    }

    #[test]
    fn the_checklist_shows_where_it_stopped() {
        let ok = |t: Option<&Tried>, on: bool| judge(Ok(()), true, on, true, t).iter().map(|c| c.ok).collect::<Vec<_>>();
        let (y, n) = (Some(true), Some(false));
        assert_eq!(ok(None, true), [y, y, None, None, None]);
        let at = |a: At| Tried { stop: Some((a, "x".into())), ..Tried::default() };
        assert_eq!(ok(Some(&at(At::Login)), true), [y, y, y, n, None]);
        assert_eq!(ok(Some(&at(At::Extension)), true), [y, y, n, None, None]);
        let good = Tried { table: true, ..Tried::default() };
        assert_eq!(ok(Some(&good), true), [y; 5]);
        assert_eq!(ok(Some(&good), false), [y, n, y, None, None]);
        assert_eq!(ok(Some(&Tried::default()), true), [y, y, y, y, None]);
    }

    #[test]
    fn notices_a_cut_answer() {
        let say = |rows: &str| read_result(&json!([{ "type": "text", "text": format!("[javascript_tool:javascript_exec] {}", json!([rows])) }]));
        let all = say("[\"at\",\"page\"]\n[\"body\",\"가\"]\n[\"end\",2]");
        assert_eq!((all.rows.len(), all.cut), (2, false));
        assert!(say("[\"at\",\"page\"]\n[\"end\",2]").cut);
        assert!(say("[\"at\",\"page\"]").cut);
        assert_eq!(tidy("홍\n홍길동\n규\n규"), "홍길동, 규");
    }

    #[test]
    fn decodes_base64() {
        for (a, b) in [("", ""), ("TQ==", "M"), ("TWE=", "Ma"), ("TWFu", "Man"), ("TWFueQ==", "Many")] {
            assert_eq!(unbase64(a), b.as_bytes());
        }
    }

    /// 진짜 크롬 · 진짜 노션으로 읽기만 (상태는 안 바꾼다): `GGL_NOTION_URL=… GGL_NOTION_WHO=… cargo test reads_the_real_notion -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_the_real_notion() {
        let url = std::env::var("GGL_NOTION_URL").expect("표 주소");
        let what = std::env::var("GGL_NOTION_WHAT").unwrap_or_default();
        let t0 = Instant::now();
        if what == "table" {
            println!("{:#?}", table(&url));
        } else {
            let done = |n: &str| Opt { name: n.into(), phase: Phase::Done };
            let s = StateProp { name: "Status".into(), kind: "status".into(), options: vec![Opt { name: "Not Started".into(), phase: Phase::Todo }, Opt { name: "In Progress".into(), phase: Phase::Doing }, done("Done"), done("Archived")] };
            let pick = Pick { id: "chrome:x".into(), url: address(&url).unwrap().1, who: std::env::var("GGL_NOTION_WHO").unwrap(), state: Some(s), due: Some("Due".into()), ..Pick::default() };
            if what == "list" {
                match todos(&pick, &|_| false) {
                    Ok(r) if std::env::var("GGL_QUIET").is_ok() => println!("{}개 · 모자람 {} · 상태 있음 {}", r.todos.len(), r.missing, r.todos.iter().filter(|t| t.state.is_some()).count()),
                    Ok(r) => {
                        r.todos.iter().for_each(|t| println!("{:?} {} {:?} {:?} {:?} {:?} {}", t.key, t.title, t.state, t.phase, t.due, t.facts, t.edited));
                        println!("{}개 · 모자람 {} · {:?}", r.todos.len(), r.missing, r.ends);
                    }
                    Err(e) => println!("{e:?}"),
                }
            } else {
                let dir = PathBuf::from(std::env::var("GGL_TODO_DIR").expect("시험 폴더"));
                match page(&what, &pick, &dir, 3, &mut |m, shots| println!("글까지 {:?} · 댓글 {} · 첨부 {}", t0.elapsed(), m.comments.len(), if shots { m.media.len() } else { 0 })) {
                    Ok(p) => {
                        // GGL_BRIEF=1이면 정리까지 (Claude를 한 번 더 부른다). GGL_QUIET=1이면 글은 안 찍고 시간 · 개수만
                        let (quiet, read) = (std::env::var("GGL_QUIET").is_ok(), t0.elapsed());
                        let raw = crate::todo_brief::keep(p.material, &dir.join("out")).unwrap();
                        println!("읽기 {read:?} · 상태 {:?} · 본문 {}줄 · 댓글 {} · 첨부 {} · 못 연 것 {}", p.state, raw.body.lines().count(), raw.comments.len(), raw.files.len(), raw.unseen.len());
                        println!("댓글마다 (날짜, 줄 수, 답글): {:?}", raw.comments.iter().map(|c| (c.at.as_str(), c.text.lines().count(), c.reply)).collect::<Vec<_>>());
                        if !quiet {
                            println!("{:?} {:?} {:?}\n{:?}\n{raw:#?}", p.due, p.created, p.end, p.facts);
                        }
                        if std::env::var("GGL_BRIEF").is_ok() {
                            let todo = Todo { id: what.clone(), title: "시험".into(), facts: p.facts, ..Todo::default() };
                            let b = crate::todo_brief::make(&todo, &raw, &[], &[]);
                            println!("정리 {:?} · 요구사항 {:?}", t0.elapsed() - read, b.map(|b| b.0.requirements.len()));
                        }
                    }
                    Err(e) => println!("{e:?}"),
                }
            }
        }
        println!("{:?}", t0.elapsed());
    }
}
