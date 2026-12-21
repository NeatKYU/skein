//! 빈 화면(고른 탭이 없을 때 가운데)의 시작 화면: 최근 폴더와 쓴 토큰 통계.
//! 캔버스 「Skein 시안 모음」 › 빈 화면 통계의 A-3 (2026-12-17 「a-2로 하는데 c처럼 토큰 얼마나 썼는지 크게」 →
//! 「8.8억 오른쪽에 잔디도 작게」 → 「적용해줘」). 화면은 `Start.tsx`.
//!
//! 읽는 곳: Claude 대화 기록 `~/.claude/projects/<프로젝트>/<세션>.jsonl`(도우미는 `<세션>/subagents/`)과 예전 계정 폴더
//! `~/.claude-*/projects`, Codex 기록 `~/.codex/sessions/<년>/<월>/<일>/rollout-*.jsonl`. 기록이 몇 GB라(2026-12-17 이 맥 6.1GB)
//! 기록마다 읽은 곳과 요약을 `usage.json`에 남겨 새로 붙은 줄만 읽는다. 처음 한 번(또는 64MB 넘게 밀렸을 때)만 전부 읽는데,
//! 그건 따로 띄운 `skein usage-scan`이 낮은 우선순위로 한다 (`scan_apart`: 앱 메모리가 늘어난 채 남지 않게).
//!
//! 지워진 기록 (2026-12-21 「토큰 사용량이 중간에 비는데」): Claude Code는 30일 동안 안 쓴 대화 기록을 지운다 (`cleanupPeriodDays`,
//! 처음 값 30). 지워진 기록의 요약은 `usage-kept.json`으로 옮겨 계속 센다 (`put_away`). 다시 만들 수 없는 것이라 `usage.json`과
//! 따로 두고 세는 법이 바뀌어도 버리지 않는다. 지우기 전에 요약이 남게 하루에 한 번은 읽어 둔다 (`keep_up`). 요약을 남기기 전에
//! 지워진 대화는 친 말을 적는 `~/.claude/history.jsonl`(대화 기록을 지워도 남는다)에서 찾는다 (`said`): 토큰은 몰라도 에이전트와
//! 일한 날로는 세고, 화면은 「기록 없음」으로 보인다.
//!
//! 이 맥에서 쓴 것만 센다 (2026-12-21): 이 맥의 파일만 읽으니 같은 아이디로 다른 컴퓨터에서 쓴 것은 처음부터 없다. 다른 컴퓨터의
//! 대화 기록이 옮겨 와 있어도 작업 폴더를 보고 뺀다 (`elsewhere`). 이 맥에서 쓴 것은 아이디가 여럿이어도 모두 더한다.
//!
//! 세는 법:
//! - 토큰 = Claude 답 하나(`message.id`)의 입력 + 출력 + 캐시 쓰기 + 캐시 읽기. 같은 답이 블록마다 한 줄씩 적혀서 id마다 한 번만
//!   (기록 파일 안에서만 견준다: 여러 파일에 겹치는 답은 2026-12-17 이 맥의 최근 30일에 0.07%). 팀원(도우미) 것도 센다.
//!   갈라 낸(fork) 대화에 복사된 줄(`forkedFrom`)은 원래 기록에서 세니 뺀다 (2026-12-21 이 맥 12월에 2.8억이 두 번 세졌다).
//!   `claude -p`(sdk-cli) 대화는 통째로 뺀다. Codex 토큰은 세지 않는다 (값을 Claude 요금표로 매겨서).
//! - API로 샀다면 = 답마다 그 모델의 공식 요금표 값 (`RATES`). 그 전에는 캐시 읽기를 모델과 상관없이 입력의 0.1배로 어림했다.
//! - 에이전트 = 그 기간에 사람이 말을 건 Claude 대화 + 사람이 연 Codex 대화(일을 시작한 것).
//!   `codex exec` · Codex 하위 스레드 · 벤치마크 폴더는 뺀다. 대화 번호가 같은 기록 파일은 하나로 (2026-12-10 저장소 폴더 이름을
//!   바꾼 뒤 이어 한 대화는 Claude Code가 새 프로젝트 폴더에 통째로 복사해 두 곳에 있다).
//! - 일한 시간 = Claude Code가 턴마다 적는 걸린 시간(`"subtype":"turn_duration"`의 `durationMs`, 끝난 때가 그 기간인 것)의 합,
//!   Codex는 일 시작 → 끝 (시작이 그 기간인 것). 에이전트 여럿이 같이 일하면 그만큼 더한다.
//! - 동시에 최고 = 대화마다 사람이 말한 때부터 다음 말 전 마지막 답까지의 구간이 가장 많이 겹친 수 (그 사이가 6시간을 넘으면
//!   그 말은 뺀다: 열어 둔 채 뒤에서 도는 일의 알림에 가끔 답한 대화). 오늘 것이 어제까지의 최고보다 크면 새 기록.
//! - 최근 폴더 = 30일 안에 바뀐 Claude 대화의 폴더를 저장소 맨 위로 올려(브랜치 작업 폴더는 원래 저장소) 최근 순.
//!   홈 · 임시 폴더 · 없어진 폴더 · `claude -p` 대화는 뺀다.

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::activity::{is_prompt, iso_ms};

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
/// 말 하나에 마지막 답까지 이보다 오래 걸렸으면 일한 시간으로 치지 않는다 (열어 둔 채 밤을 넘긴 대화)
const SPAN_MAX: i64 = 6 * HOUR;
/// 요약 칸이나 세는 법을 바꾸면 올린다 (남아 있는 기록은 처음부터 다시 읽고, 지워진 기록의 요약은 그대로 둔다).
/// 예전 판의 요약도 읽혀야 하니 `Sum`의 칸을 더하거나 바꿀 때는 새 이름 + `serde(default)`로
const CACHE_V: u32 = 5;
/// 잔디는 늘 이만큼 주 (이번 주가 맨 오른쪽, 첫 기록 앞 날은 빈칸)
const GRASS_WEEKS: i64 = 21;

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

fn data_dir() -> PathBuf {
    // 시험: `GGL_USAGE_DIR`에 따로 둔다
    if let Some(d) = std::env::var_os("GGL_USAGE_DIR") {
        return PathBuf::from(d);
    }
    DIR.get().cloned().unwrap_or_else(|| std::env::temp_dir().join("skein"))
}

/// 남아 있는 기록의 요약 (지워도 다시 만든다)
fn cache_path() -> PathBuf {
    data_dir().join("usage.json")
}

/// 지워진 기록의 요약 (지우면 다시 만들 수 없다)
fn gone_path() -> PathBuf {
    data_dir().join("usage-kept.json")
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

// ───────────────────────── 기록 하나의 요약 ─────────────────────────

/// 기록 종류
const CLAUDE: u8 = 0;
const HELPER: u8 = 1;
const CODEX: u8 = 2;

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
struct Sum {
    kind: u8,
    /// 대화 번호 (기록 파일 이름). 같은 번호의 기록 파일은 한 에이전트로 친다
    #[serde(default)]
    sid: String,
    /// 통계에서 통째로 뺀다: `claude -p`, `codex exec` · 하위 스레드 · 벤치마크 · 다른 컴퓨터의 Codex 대화
    skip: bool,
    cwd: String,
    /// 유닉스 시(밀리초 / 1시간) → [토큰, 값(백만분의 1달러)]
    hours: BTreeMap<i64, [u64; 2]>,
    /// 사람이 말한 때 (Codex는 일을 시작한 때), 밀리초
    prompts: Vec<i64>,
    /// 끝난 일한 구간
    spans: Vec<(i64, i64)>,
    /// 아직 열린 구간: 마지막 말 · 그 뒤 마지막 답
    open: Option<(i64, i64)>,
    /// Claude Code가 적은 턴: 끝난 때 · 걸린 시간 (밀리초)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    turns: Vec<(i64, i64)>,
    /// 최근 답 id → 이미 센 토큰 · 시 · 값 (같은 답이 여러 줄이라). 판 4까지는 `recent`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seen: Vec<(String, Used, i64, u64)>,
}

/// 답 하나의 토큰: [입력, 출력, 5분 캐시 쓰기, 1시간 캐시 쓰기, 캐시 읽기]
type Used = [u64; 5];

#[derive(Deserialize)]
struct AnswerLine {
    #[serde(rename = "type")]
    kind: String,
    timestamp: Option<String>,
    /// 예전 기록은 팀원 답도 본 대화 파일에 이 표시로 적혀 있다 (일한 구간에 넣지 않는다)
    #[serde(default, rename = "isSidechain")]
    sidechain: bool,
    message: Option<AnswerMsg>,
    cwd: Option<String>,
    /// 갈라 낸 대화에 복사된 원래 대화의 줄 (원래 기록에서 센다)
    #[serde(rename = "forkedFrom")]
    forked: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct AnswerMsg {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Tokens>,
}

#[derive(Deserialize, Default)]
struct Tokens {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    /// 캐시 쓰기를 두는 시간으로 나눈 것 (값이 다르다)
    cache_creation: Option<Writes>,
    /// 빠른 모드(`/fast`)면 "fast"
    speed: Option<String>,
}

#[derive(Deserialize)]
struct Writes {
    ephemeral_1h_input_tokens: Option<u64>,
}

impl Tokens {
    fn split(&self) -> Used {
        let write = self.cache_creation_input_tokens.unwrap_or(0);
        // 나눈 것이 없으면 API의 처음 값인 5분
        let hour = self.cache_creation.as_ref().and_then(|c| c.ephemeral_1h_input_tokens).unwrap_or(0).min(write);
        let read = self.cache_read_input_tokens.unwrap_or(0);
        [self.input_tokens.unwrap_or(0), self.output_tokens.unwrap_or(0), write - hour, hour, read]
    }
}

#[derive(Deserialize)]
struct PromptLine {
    #[serde(rename = "type")]
    kind: String,
    timestamp: Option<String>,
    #[serde(default, rename = "isSidechain")]
    sidechain: bool,
    #[serde(default, rename = "isMeta")]
    meta: bool,
    #[serde(default, rename = "isCompactSummary")]
    compact: bool,
    message: Option<PromptMsg>,
    cwd: Option<String>,
    #[serde(rename = "forkedFrom")]
    forked: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct PromptMsg {
    content: Option<Said>,
}

/// 사람이 친 글: 글이면 그대로, 블록 목록이면 첫 글 블록. 그림 블록의 base64(몇 MB)는 만들지 않고 건너뛴다
#[derive(Default)]
struct Said(String);

#[derive(Deserialize)]
struct Block {
    #[serde(default, rename = "type")]
    kind: String,
    text: Option<String>,
}

impl<'de> Deserialize<'de> for Said {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Said;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("글이나 블록 목록")
            }
            fn visit_str<E: serde::de::Error>(self, s: &str) -> Result<Said, E> {
                Ok(Said(s.to_string()))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Said, A::Error> {
                let mut first = None;
                while let Some(b) = seq.next_element::<Block>()? {
                    if first.is_none() && b.kind == "text" {
                        first = b.text;
                    }
                }
                Ok(Said(first.unwrap_or_default()))
            }
        }
        d.deserialize_any(V)
    }
}

#[derive(Deserialize)]
struct CwdLine {
    cwd: Option<String>,
}

#[derive(Deserialize)]
struct TurnLine {
    timestamp: Option<String>,
    #[serde(default, rename = "durationMs")]
    duration: i64,
    #[serde(default, rename = "isSidechain")]
    sidechain: bool,
    cwd: Option<String>,
    #[serde(rename = "forkedFrom")]
    forked: Option<IgnoredAny>,
}

/// 줄 앞 `n`바이트 (글자 중간에서 자르지 않게)
fn head(line: &str, n: usize) -> &str {
    let mut n = n.min(line.len());
    while !line.is_char_boundary(n) {
        n -= 1;
    }
    &line[..n]
}

#[derive(Deserialize)]
struct CodexMeta {
    payload: CodexMetaPayload,
}

#[derive(Deserialize)]
struct CodexMetaPayload {
    cwd: Option<String>,
    originator: Option<String>,
    parent_thread_id: Option<String>,
    thread_source: Option<String>,
}

/// Anthropic 공식 요금표 (platform.claude.com/docs/en/about-claude/pricing, 2026-12-21에 옮겨 적음).
/// 100만 토큰당 달러로 (모델, 입력, 출력, 캐시 읽기). 캐시 쓰기는 모두 입력의 1.25배(5분 두기) · 2배(1시간 두기)다.
/// 계열마다 새 모델을 맨 위에 둔다 (표에 없는 모델은 그 줄로 매긴다)
const RATES: &[(&str, f64, f64, f64)] = &[
    ("fable-5-2", 8.0, 40.0, 0.2),
    ("fable-5-1", 10.0, 50.0, 0.25),
    ("fable-5", 10.0, 50.0, 1.0),
    ("mythos-5-2", 8.0, 40.0, 0.2),
    ("mythos-5-1", 10.0, 50.0, 0.25),
    ("mythos-5", 10.0, 50.0, 1.0),
    ("opus-5-5", 4.0, 20.0, 0.2),
    ("opus-5", 5.0, 25.0, 0.5),
    ("opus-4-8", 5.0, 25.0, 0.5),
    ("opus-4-7", 5.0, 25.0, 0.5),
    ("opus-4-6", 5.0, 25.0, 0.5),
    ("opus-4-5", 5.0, 25.0, 0.5),
    ("opus-4-1", 15.0, 75.0, 1.5),
    ("opus-4", 15.0, 75.0, 1.5),
    ("sonnet-5-5", 2.0, 10.0, 0.1),
    ("sonnet-5", 2.0, 10.0, 0.2),
    ("sonnet-4-6", 3.0, 15.0, 0.3),
    ("sonnet-4-5", 3.0, 15.0, 0.3),
    ("sonnet-4", 3.0, 15.0, 0.3),
    ("haiku-5-5", 0.1, 0.5, 0.01),
    ("haiku-4-5", 1.0, 5.0, 0.1),
];

/// 모델의 요금 줄. 뒤에 날짜 같은 꼬리가 붙은 이름(`claude-haiku-4-5-20251001`)도 알아보고, 모르는 계열이면 없음
fn rate(model: &str) -> Option<&'static (&'static str, f64, f64, f64)> {
    let name = model.rsplit("claude-").next().unwrap_or(model);
    let is = |r: &str| name.strip_prefix(r).is_some_and(|tail| !tail.starts_with('-') || tail.starts_with("-20"));
    let family = |r: &str| name.contains(r.split('-').next().unwrap_or(r));
    RATES.iter().find(|r| is(r.0)).or_else(|| RATES.iter().find(|r| family(r.0)))
}

/// 답 하나의 값 (백만분의 1달러). Haiku 5.5는 프롬프트(캐시까지)가 10만 토큰을 넘은 요청이 5배, 빠른 모드는 모두 2배다
fn price(model: &str, fast: bool, used: &Used) -> f64 {
    let Some(&(name, input, output, read)) = rate(model) else { return 0.0 };
    let prompt = used.iter().sum::<u64>() - used[1];
    let [i, o, w5, w1h, r] = used.map(|n| n as f64);
    let long = if name == "haiku-5-5" && prompt > 100_000 { 5.0 } else { 1.0 };
    let fast = if fast { 2.0 } else { 1.0 };
    (input * (i + 1.25 * w5 + 2.0 * w1h) + output * o + read * r) * long * fast
}

/// 다른 컴퓨터에서 한 일인지: 작업 폴더가 이 맥의 내 홈이 아닌 홈 폴더 안이다 (다른 맥 `/Users/<남>`, 클라우드 · 리눅스 `/home/…`,
/// 윈도우 `C:\…`)
fn elsewhere(cwd: &str, home: &str) -> bool {
    let inside = |dir: &str| cwd.strip_prefix(dir).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let other_mac = inside("/Users") && !inside(home) && !inside("/Users/Shared");
    other_mac || inside("/home") || inside("/root") || cwd.as_bytes().get(1) == Some(&b':')
}

/// 이 맥에서 이 대화로 한 일인지 (갈라 낼 때 복사된 줄 · 다른 컴퓨터에서 온 줄이 아닌지)
fn ours(forked: &Option<IgnoredAny>, cwd: &Option<String>) -> bool {
    static HOME: OnceLock<String> = OnceLock::new();
    let home = HOME.get_or_init(|| home().to_string_lossy().to_string());
    forked.is_none() && !cwd.as_deref().is_some_and(|c| elsewhere(c, home))
}

/// 줄 맨 앞 쪽의 `"timestamp":"…"` (Codex 줄은 이것이 첫 칸이다)
fn first_time(line: &str) -> Option<i64> {
    let at = line.find("\"timestamp\":\"")? + 13;
    iso_ms(line.get(at..)?)
}

impl Sum {
    fn said(&mut self, t: i64) {
        if let Some(span) = self.open.take().filter(counts) {
            self.spans.push(span);
        }
        self.open = Some((t, t));
        self.prompts.push(t);
    }

    /// 열린 구간의 끝을 `t`로
    fn worked(&mut self, t: i64) {
        if let Some((p, e)) = &mut self.open {
            if t >= *p {
                *e = (*e).max(t);
            }
        }
    }

    fn answered(&mut self, a: AnswerLine) {
        let Some(t) = a.timestamp.as_deref().and_then(iso_ms) else { return };
        let Some(m) = a.message else { return };
        // Claude Code가 지어 넣은 답 (멈춤 · 오류 알림): 답도 토큰도 아니다
        if m.model.as_deref() == Some("<synthetic>") {
            return;
        }
        let id = m.id.unwrap_or_default();
        let found = if id.is_empty() { None } else { self.seen.iter().position(|r| r.0 == id) };
        // 일한 구간은 답이 처음 적힌 때로 (같은 답의 다음 블록 줄은 넘긴다: 시안의 셈과 같다)
        if !a.sidechain && found.is_none() {
            self.worked(t);
        }
        let Some(u) = m.usage else { return };
        let (before, hour, paid) = match found {
            Some(i) => {
                let r = self.seen.remove(i);
                (r.1, r.2, r.3)
            }
            None => ([0; 5], t.div_euclid(HOUR), 0),
        };
        let cur = u.split();
        let used: Used = std::array::from_fn(|i| before[i].max(cur[i]));
        let cost = price(m.model.as_deref().unwrap_or(""), u.speed.as_deref() == Some("fast"), &used).round() as u64;
        let tokens = used.iter().sum::<u64>() - before.iter().sum::<u64>();
        if tokens > 0 {
            let h = self.hours.entry(hour).or_default();
            h[0] += tokens;
            h[1] += cost.saturating_sub(paid);
        }
        if !id.is_empty() {
            self.seen.push((id, used, hour, cost.max(paid)));
            if self.seen.len() > 4 {
                self.seen.remove(0);
            }
        }
    }

    fn claude_line(&mut self, line: &str) {
        if line.contains("\"entrypoint\":\"sdk-cli\"") {
            self.skip = true;
        }
        // 턴이 끝날 때 Claude Code가 적는 줄: {"parentUuid":…,"isSidechain":false,"type":"system","subtype":"turn_duration",…}
        if head(line, 300).contains("\"subtype\":\"turn_duration\"") {
            if let Ok(t) = serde_json::from_str::<TurnLine>(line) {
                if let (false, Some(end)) = (t.sidechain, t.timestamp.as_deref().and_then(iso_ms)) {
                    if self.kind == CLAUDE && t.duration > 0 && ours(&t.forked, &t.cwd) {
                        self.turns.push((end, t.duration));
                    }
                }
            }
            return;
        }
        if line.contains("\"type\":\"assistant\"") {
            // 사람이 붙인 글 · 도구 결과에 그 글이 들어 있을 수도 있어서 읽어 본 뒤 종류를 다시 본다
            if let Ok(a) = serde_json::from_str::<AnswerLine>(line) {
                if a.kind == "assistant" {
                    if self.cwd.is_empty() {
                        self.cwd = a.cwd.clone().unwrap_or_default();
                    }
                    if ours(&a.forked, &a.cwd) {
                        self.answered(a);
                    }
                    return;
                }
            }
        }
        if line.contains("\"type\":\"user\"") && !line.contains("\"tool_result\"") {
            if let Ok(p) = serde_json::from_str::<PromptLine>(line) {
                if self.cwd.is_empty() {
                    self.cwd = p.cwd.clone().unwrap_or_default();
                }
                let human = p.kind == "user"
                    && self.kind == CLAUDE
                    && ours(&p.forked, &p.cwd)
                    && !p.sidechain
                    && !p.meta
                    && !p.compact
                    && p.message.as_ref().and_then(|m| m.content.as_ref()).is_some_and(|c| is_prompt(&c.0));
                if let (true, Some(t)) = (human, p.timestamp.as_deref().and_then(iso_ms)) {
                    self.said(t);
                }
            }
            return;
        }
        if self.cwd.is_empty() && line.contains("\"cwd\":\"") {
            if let Ok(c) = serde_json::from_str::<CwdLine>(line) {
                self.cwd = c.cwd.unwrap_or_default();
            }
        }
    }

    fn codex_line(&mut self, line: &str) {
        if self.cwd.is_empty() && line.contains("\"type\":\"session_meta\"") {
            if let Ok(m) = serde_json::from_str::<CodexMeta>(line) {
                let p = m.payload;
                self.cwd = p.cwd.unwrap_or_default();
                let by_hand = matches!(p.originator.as_deref(), Some("codex-tui" | "Codex Desktop" | "codex_vscode"));
                self.skip = !by_hand
                    || p.parent_thread_id.is_some()
                    || p.thread_source.as_deref() == Some("subagent")
                    || self.cwd.contains("/benchmarks/")
                    || !ours(&None, &Some(self.cwd.clone()));
            }
            return;
        }
        if !line.contains("\"type\":\"event_msg\"") {
            return;
        }
        if line.contains("\"type\":\"task_started\"") {
            if let Some(t) = first_time(line) {
                self.said(t);
            }
        } else if line.contains("\"type\":\"task_complete\"") {
            if let Some(t) = first_time(line) {
                self.worked(t);
            }
        }
    }

    fn line(&mut self, line: &str) {
        if self.kind == CODEX { self.codex_line(line) } else { self.claude_line(line) }
    }

    /// 끝난 구간 + 열린 구간
    fn all_spans(&self) -> impl Iterator<Item = (i64, i64)> + '_ {
        self.spans.iter().copied().chain(self.open.filter(counts))
    }
}

/// 일한 구간으로 칠지: 답이 있었고 마지막 답까지 6시간 안
fn counts(&(p, e): &(i64, i64)) -> bool {
    e > p && e - p < SPAN_MAX
}

// ───────────────────────── 기록 찾기 · 이어 읽기 ─────────────────────────

#[derive(Serialize, Deserialize, Clone, Default)]
struct Cached {
    offset: u64,
    /// 마지막으로 본 파일 크기 · 바뀐 때 (같으면 열지 않는다)
    len: u64,
    s: Sum,
}

#[derive(Serialize, Deserialize, Default)]
struct CacheFile {
    v: u32,
    files: HashMap<String, Cached>,
}

/// Claude 폴더들(`~/.claude`와 예전 계정 `~/.claude-*`)에 있는 `name`. 링크는 따라간 실제 자리로 한 번만 (2026-12-17 이 맥의
/// `~/.claude-artifacts/projects`는 `~/.claude/projects`를 가리키는 링크라서 같은 기록을 두 번 읽어 토큰이 두 배로 나왔다)
fn in_claude(name: &str) -> Vec<PathBuf> {
    let home = home();
    let mut out = vec![home.join(".claude").join(name)];
    for e in std::fs::read_dir(&home).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(".claude-") {
            out.push(e.path().join(name));
        }
    }
    let mut seen = HashSet::new();
    out.retain(|p| std::fs::canonicalize(p).is_ok_and(|c| seen.insert(c)));
    out
}

/// 모든 기록 (경로, 종류)
fn transcripts() -> Vec<(PathBuf, u8)> {
    let mut out = Vec::new();
    for root in in_claude("projects") {
        for proj in std::fs::read_dir(root).into_iter().flatten().flatten() {
            for f in std::fs::read_dir(proj.path()).into_iter().flatten().flatten() {
                let p = f.path();
                if p.extension().is_some_and(|x| x == "jsonl") {
                    out.push((p, CLAUDE));
                } else if p.is_dir() {
                    for h in std::fs::read_dir(p.join("subagents")).into_iter().flatten().flatten() {
                        if h.path().extension().is_some_and(|x| x == "jsonl") {
                            out.push((h.path(), HELPER));
                        }
                    }
                }
            }
        }
    }
    // Codex: <년>/<월>/<일>/rollout-*.jsonl
    let codex = home().join(".codex/sessions");
    for y in std::fs::read_dir(codex).into_iter().flatten().flatten() {
        for m in std::fs::read_dir(y.path()).into_iter().flatten().flatten() {
            for d in std::fs::read_dir(m.path()).into_iter().flatten().flatten() {
                for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
                    if f.path().extension().is_some_and(|x| x == "jsonl") {
                        out.push((f.path(), CODEX));
                    }
                }
            }
        }
    }
    out
}

/// 새로 붙은 줄만 읽는다. 바뀌었으면 참
fn follow(path: &Path, kind: u8, c: &mut Cached) -> bool {
    let len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if len == c.len && c.offset > 0 {
        return false;
    }
    if len < c.offset {
        *c = Cached::default();
    }
    c.s.kind = kind;
    if c.s.sid.is_empty() {
        c.s.sid = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    }
    c.len = len;
    // 사람이 쓰지 않은 Codex 기록은 첫 줄만 보고 넘긴다
    if kind == CODEX && c.s.skip {
        c.offset = len;
        return true;
    }
    let Ok(mut f) = File::open(path) else { return false };
    if f.seek(SeekFrom::Start(c.offset)).is_err() {
        return false;
    }
    // 128KB가 넘는 칸은 놓아도 macOS malloc이 다시 쓰려고 쥐고 있어서 그보다 작게
    let mut r = BufReader::with_capacity(64 << 10, f);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let Ok(n) = r.read_until(b'\n', &mut buf) else { break };
        // 아직 쓰는 중인 마지막 줄은 다음에
        if n == 0 || buf.last() != Some(&b'\n') {
            break;
        }
        c.offset += n as u64;
        if let Ok(line) = std::str::from_utf8(&buf) {
            c.s.line(line.trim_end());
        }
        if buf.capacity() > 4 << 20 {
            buf = Vec::new();
        }
        if kind == CODEX && c.s.skip {
            c.offset = len;
            break;
        }
    }
    true
}

/// 요약 파일. 없으면 빈 것, 있는데 읽지 못했으면 (디스크 오류) 없음
fn load(path: &Path) -> Option<CacheFile> {
    let text = match std::fs::read(path) {
        Ok(t) => t,
        Err(e) => return (e.kind() == std::io::ErrorKind::NotFound).then(CacheFile::default),
    };
    Some(serde_json::from_slice(&text).unwrap_or_else(|_| {
        // 망가진 파일은 새로 쓰기 전에 옆에 남긴다
        let _ = std::fs::rename(path, path.with_extension("json.bad"));
        CacheFile::default()
    }))
}

/// 옆에 다 쓴 뒤 바꿔 끼운다. 썼으면 참
fn store(path: &Path, file: &CacheFile) -> bool {
    let Ok(text) = serde_json::to_vec(file) else { return false };
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, path).is_ok()
}

/// 쥐고 있는 요약: 남아 있는 기록(`usage.json`) · 지워진 기록(`usage-kept.json`)
#[derive(Default)]
struct Held {
    files: HashMap<String, Cached>,
    gone: HashMap<String, Cached>,
    /// `gone`에 아직 파일에 못 쓴 것이 있다
    unsaved: bool,
}

impl Held {
    fn open(mut now: CacheFile, gone: CacheFile) -> Held {
        if now.v != CACHE_V {
            // 세는 법이 바뀌었으니 다시 읽는다. 그사이 지워져 다시 못 읽는 것만 남긴다 (`put_away`가 옮긴다)
            now.files.retain(|k, _| !Path::new(k).exists());
        }
        Held { files: now.files, gone: gone.files, unsaved: false }
    }

    /// 파일이 없어진 기록의 요약을 `gone`으로 옮긴다 (통계에 안 들어가는 `claude -p` · 빈 기록은 버린다). 없어진 것이 있으면 참.
    /// 같은 대화가 다른 폴더에 남아 있거나 파일이 돌아와도 대화 번호로 합쳐서 두 번 세지 않는다 (`build` · `people`)
    fn put_away(&mut self, alive: &HashSet<String>) -> bool {
        let dead: Vec<String> = self.files.keys().filter(|k| !alive.contains(*k)).cloned().collect();
        for k in &dead {
            let Some(mut c) = self.files.remove(k) else { continue };
            if c.s.skip || (c.s.hours.is_empty() && c.s.prompts.is_empty()) {
                continue;
            }
            c.s.seen = Vec::new();
            self.gone.insert(k.clone(), c);
            self.unsaved = true;
        }
        !dead.is_empty()
    }

    /// 지워진 기록의 요약을 쓴다. 다시 만들 수 없는 것이라 파일에 있던 것도 버리지 않고 합친다
    fn save_gone(&mut self, path: &Path) {
        if self.unsaved {
            let Some(mut file) = load(path) else { return };
            file.v = CACHE_V;
            file.files.extend(self.gone.iter().map(|(k, c)| (k.clone(), c.clone())));
            self.unsaved = !store(path, &file);
        }
    }
}

/// 요약 파일 다음으로 읽을 양 (바이트)
fn pending(files: &HashMap<String, Cached>) -> u64 {
    let done = |p: &Path| files.get(&*p.to_string_lossy()).map_or(0, |c| c.offset);
    transcripts().iter().map(|(p, _)| std::fs::metadata(p).map_or(0, |m| m.len()).saturating_sub(done(p))).sum()
}

/// 이만큼 넘게 읽어야 하면 따로 띄운 프로세스가 읽는다
const APART_OVER: u64 = 64 << 20;
/// 따로 띄운 프로세스를 이만큼 기다린다 (2026-12-17 이 맥 6~10초)
const APART_WAIT: Duration = Duration::from_secs(600);
/// 이 프로세스가 `skein usage-scan`이면 참 (거기서 또 띄우지 않고, 다 읽으면 바로 쓴다)
static APART: AtomicBool = AtomicBool::new(false);

/// 몇 GB를 읽는 일은 따로 띄운 `skein usage-scan`이 하고 앱은 다 읽은 요약 파일만 불러온다: 앱 안에서 읽으면 줄을 담느라 잡았다 놓은
/// 큰 칸을 macOS malloc이 다시 쓰려고 쥐고 있어서 (`malloc_zone_pressure_relief`도 0바이트) 다 읽은 뒤에도 앱 메모리가 40~60MB 그대로
/// 남았다 (2026-12-17 이 맥, 요약만 불러오면 +8MB). 따로 띄운 프로세스는 끝나면 다 돌려준다. 다 읽고 요약 파일을 썼으면 참
fn scan_apart() -> bool {
    if cfg!(test) {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("usage-scan").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else { return false };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(done)) => return done.success(),
            Ok(None) if start.elapsed() < APART_WAIT => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// `skein usage-scan`: 창 없이 모든 기록을 읽어 요약 파일을 쓰고 끝난다 (`scan_apart`가 띄운다)
pub fn scan_here() {
    APART.store(true, Ordering::Relaxed);
    let _ = low(sums);
}

/// `skein usage-dump`: 앱처럼 세어 JSON으로 찍는다
pub fn dump() {
    match get(Duration::ZERO) {
        Ok(u) => println!("{}", serde_json::to_string_pretty(&u).unwrap_or_default()),
        Err(e) => eprintln!("{e}"),
    }
}

/// 요약 파일을 다시 쓰는 간격. 앱을 다시 켜면 그 뒤로 붙은 줄만 더 읽으면 되니 자주 쓸 까닭이 없다
/// (일하는 에이전트가 있으면 읽을 때마다 바뀌어서, 1분마다 몇 MB를 쓰게 된다)
const SAVE_EVERY: Duration = Duration::from_secs(600);

/// 모든 기록의 요약 (새로 붙은 줄만 읽어 맞춘 것 + 지워진 기록)
fn sums() -> Vec<Sum> {
    static HELD: Mutex<Option<Held>> = Mutex::new(None);
    static SAVED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut guard = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let held = guard.get_or_insert_with(|| {
        let mut f = load(&cache_path()).unwrap_or_default();
        // 처음이거나 오래 꺼져 있었으면 (읽을 것이 많으면) 따로 띄운 프로세스가 읽는다
        if !APART.load(Ordering::Relaxed) && (f.v != CACHE_V || pending(&f.files) > APART_OVER) && scan_apart() {
            f = load(&cache_path()).unwrap_or_default();
        }
        Held::open(f, load(&gone_path()).unwrap_or_default())
    });
    let mut changed = false;
    let mut alive: HashSet<String> = HashSet::new();
    for (path, kind) in transcripts() {
        let key = path.to_string_lossy().to_string();
        let c = held.files.entry(key.clone()).or_default();
        changed |= follow(&path, kind, c);
        alive.insert(key);
    }
    changed |= held.put_away(&alive);
    held.save_gone(&gone_path());
    let mut saved = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    let apart = APART.load(Ordering::Relaxed);
    // 지워진 기록의 요약을 못 썼으면 `usage.json`에 남은 것이라도 지키게 두고 다음에 다시
    if (changed || apart) && !held.unsaved && saved.is_none_or(|t| t.elapsed() >= SAVE_EVERY) {
        *saved = Some(Instant::now());
        // 끝난 기록은 같은 답이 이어 적힐 일이 없다
        let old = now_ms() - DAY;
        for c in held.files.values_mut() {
            if c.s.prompts.last().copied().unwrap_or(0) < old && c.s.hours.keys().next_back().copied().unwrap_or(0) * HOUR < old {
                c.s.seen.clear();
            }
        }
        let file = CacheFile { v: CACHE_V, files: std::mem::take(&mut held.files) };
        store(&cache_path(), &file);
        held.files = file.files;
    }
    held.files.values().chain(held.gone.values()).map(|c| c.s.clone()).collect()
}

// ───────────────────────── 말한 기록 ─────────────────────────

/// `history.jsonl` 한 줄: 입력칸에 친 말
#[derive(Deserialize)]
struct SaidLine {
    #[serde(default)]
    display: String,
    timestamp: i64,
    #[serde(rename = "sessionId")]
    session: String,
    /// 말한 폴더
    project: Option<String>,
}

/// 에이전트에게 한 말인지: 명령(`/clear`)과 셸 줄(`!ls`)은 아니다 (대화 기록에서 세는 것과 같게). `/`로 시작하는 경로는 말이다
fn is_said(text: &str) -> bool {
    let t = text.trim_start();
    let command = t.strip_prefix('/').is_some_and(|r| !r.split_whitespace().next().unwrap_or("").contains('/'));
    is_prompt(t) && !command && !t.starts_with('!')
}

fn read_said(path: &Path, out: &mut HashMap<String, Vec<i64>>) {
    let Ok(f) = File::open(path) else { return };
    for line in BufReader::new(f).split(b'\n').map_while(Result::ok) {
        if let Ok(l) = serde_json::from_slice::<SaidLine>(&line) {
            if is_said(&l.display) && ours(&None, &l.project) {
                out.entry(l.session).or_default().push(l.timestamp);
            }
        }
    }
}

/// 대화 번호 → 사람이 말한 때. 대화 기록이 지워진 대화를 찾는 데 쓴다 (2026-12-21 이 맥: 대화 기록이 다 남은 4주를 두 가지로 세면
/// 에이전트 177 · 176명으로 같았다)
fn said() -> HashMap<String, Vec<i64>> {
    let mut out = HashMap::new();
    for p in in_claude("history.jsonl") {
        read_said(&p, &mut out);
    }
    out
}

// ───────────────────────── 로컬 시각 ─────────────────────────

/// 그 때의 UTC와 로컬 시각 차이 (밀리초, 서울 = +9시간)
fn offset(ms: i64) -> i64 {
    let t = ms.div_euclid(1000) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return 0;
    }
    tm.tm_gmtoff * 1000
}

/// 로컬 날 번호 (1970-01-01 = 0)
fn day_of(ms: i64) -> i64 {
    (ms + offset(ms)).div_euclid(DAY)
}

/// 로컬 날 번호의 0시 (밀리초)
fn day_start(day: i64) -> i64 {
    let guess = day * DAY - offset(day * DAY);
    day * DAY - offset(guess)
}

/// 월요일 = 0
fn weekday(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}

// ───────────────────────── 화면에 줄 것 ─────────────────────────

#[derive(Serialize, Clone, Default, Debug)]
pub struct Usage {
    /// 오늘 (로컬 날 번호: 1970-01-01 = 0)
    pub today: i64,
    /// 지금 시 (0–23)
    pub hour: i64,
    /// 첫 기록이 있는 날 (없으면 오늘)
    pub first: i64,
    /// 오늘 · 이번 주 · 30일 · 전체
    pub periods: Vec<Period>,
    /// 잔디 첫 칸의 날 (21주 전 월요일)
    pub grass_from: i64,
    /// grass_from부터 오늘까지 날마다 [토큰, 사람이 말을 건 에이전트, 그 가운데 대화 기록이 지워져 토큰을 모르는 에이전트]
    pub days: Vec<(u64, u32, u32)>,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Period {
    pub key: &'static str,
    pub tokens: u64,
    /// API로 샀다면 (달러, 공식 요금표)
    pub cost: f64,
    pub agents: u32,
    /// 그 가운데 Codex
    pub codex: u32,
    /// 그 가운데 대화 기록이 지워져 토큰 · 일한 시간을 모르는 것
    pub lost: u32,
    pub peak: u32,
    /// 동시에 최고가 오늘 세운 새 기록이다
    pub record: bool,
    pub work_ms: i64,
    /// 첫 막대의 날 (오늘 = 오늘, 이번 주 = 월요일, 전체 = 첫 주 월요일)
    pub start: i64,
    /// 오늘 = 시간마다 24, 이번 주 = 날마다 7(월–일), 30일 = 날마다 30, 전체 = 주마다
    pub bars: Vec<u64>,
    /// 막대마다 토큰을 모르는 에이전트 수
    pub lost_bars: Vec<u32>,
}

/// 구간들이 가장 많이 겹친 수 (`lo..hi` 안만)
fn peak(spans: &[(i64, i64)], lo: i64, hi: i64) -> u32 {
    let mut ev: Vec<(i64, i32)> = Vec::new();
    for &(s, e) in spans {
        let (s, e) = (s.max(lo), e.min(hi));
        if e > s {
            ev.push((s, 1));
            ev.push((e, -1));
        }
    }
    // 같은 때면 끝을 먼저 (이어 붙은 두 구간은 겹친 것이 아니다)
    ev.sort();
    let (mut n, mut best) = (0i32, 0i32);
    for (_, d) in ev {
        n += d;
        best = best.max(n);
    }
    best as u32
}

/// 일한 시간: Claude는 Claude Code가 적은 턴 시간(끝난 때가 `lo..=hi`인 것), Codex는 일 시작 → 끝(시작이 `lo..=hi`인 것)
fn work(people: &[Person], lo: i64, hi: i64) -> i64 {
    let mut ms = 0;
    for p in people {
        if p.codex {
            ms += p.spans.iter().filter(|s| (lo..=hi).contains(&s.0)).map(|s| s.1 - s.0).sum::<i64>();
        } else {
            ms += p.turns.iter().filter(|t| (lo..=hi).contains(&t.0)).map(|t| t.1).sum::<i64>();
        }
    }
    ms
}

/// 에이전트 하나 (대화 번호가 같은 기록 파일을 합친 것)
#[derive(Default)]
struct Person {
    codex: bool,
    /// 대화 기록이 지워져 말한 때만 안다
    lost: bool,
    prompts: Vec<i64>,
    spans: Vec<(i64, i64)>,
    turns: Vec<(i64, i64)>,
}

fn people(all: &[Sum]) -> Vec<Person> {
    let mut by: HashMap<(u8, &str), Person> = HashMap::new();
    for s in all.iter().filter(|s| s.kind != HELPER && !s.skip) {
        let p = by
            .entry((s.kind, s.sid.as_str()))
            .or_insert_with(|| Person { codex: s.kind == CODEX, ..Default::default() });
        p.prompts.extend(&s.prompts);
        p.spans.extend(s.all_spans());
        p.turns.extend(&s.turns);
    }
    let mut out: Vec<Person> = by.into_values().collect();
    for p in &mut out {
        p.prompts.sort_unstable();
        p.prompts.dedup();
        // 복사된 기록의 같은 말: 같은 때 시작한 구간은 긴 것 하나만
        p.spans.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        p.spans.dedup_by_key(|s| s.0);
        p.turns.sort_unstable();
        p.turns.dedup_by_key(|t| t.0);
    }
    out
}

/// `said`는 말한 기록: 대화 기록이 없는 대화도 에이전트로 센다
fn build(all: &[Sum], said: &HashMap<String, Vec<i64>>, now: i64) -> Usage {
    let today = day_of(now);
    let hour = (now - day_start(today)).div_euclid(HOUR).clamp(0, 23);
    // 시간마다 토큰 · 값 (`claude -p` 대화는 빼고). 대화 번호가 같은 기록 파일은 같은 대화를 복사한 것이라 (저장소 폴더 이름을
    // 바꾼 뒤 이어 한 대화: 앞부분이 그대로 두 곳에 있다) 시간마다 큰 쪽만 센다
    let mut by: HashMap<(u8, &str), BTreeMap<i64, [u64; 2]>> = HashMap::new();
    for s in all.iter().filter(|s| !s.skip) {
        let m = by.entry((s.kind, s.sid.as_str())).or_default();
        for (h, v) in &s.hours {
            let x = m.entry(*h).or_default();
            x[0] = x[0].max(v[0]);
            x[1] = x[1].max(v[1]);
        }
    }
    let mut hours: BTreeMap<i64, [u64; 2]> = BTreeMap::new();
    for m in by.values() {
        for (h, v) in m {
            let x = hours.entry(*h).or_default();
            x[0] += v[0];
            x[1] += v[1];
        }
    }
    let first = hours
        .iter()
        .find(|(_, v)| v[0] > 0)
        .map(|(h, _)| day_of(h * HOUR))
        .unwrap_or(today)
        .min(today);
    let mut people = people(all);
    let known: HashSet<&str> = all.iter().filter(|s| s.kind == CLAUDE).map(|s| s.sid.as_str()).collect();
    for (id, at) in said {
        // 하루가 안 된 것은 막 시작해서 아직 대화 기록이 없는 것일 수 있다
        if !known.contains(id.as_str()) && at.iter().all(|&t| t < now - DAY) {
            people.push(Person { lost: true, prompts: at.clone(), ..Default::default() });
        }
    }
    let spans: Vec<(i64, i64)> = people.iter().flat_map(|p| p.spans.iter().copied()).collect();
    let today0 = day_start(today);
    let before = peak(&spans, day_start(first), today0);
    let today_peak = peak(&spans, today0, now);
    let record = today_peak > before && before > 0;

    let first_monday = first - weekday(first);
    let ranges: [(&'static str, i64, usize, i64); 4] = [
        // (이름, 첫 막대의 날, 막대 수, 막대 하나의 날 수 — 0이면 시간)
        ("today", today, 24, 0),
        ("week", today - weekday(today), 7, 1),
        ("d30", today - 29, 30, 1),
        ("all", first_monday, ((today - first_monday) / 7 + 1) as usize, 7),
    ];
    let mut periods = Vec::new();
    for (key, start, n, step) in ranges {
        let lo = day_start(if key == "all" { first } else { start });
        let mut p = Period { key, start, bars: vec![0; n], lost_bars: vec![0; n], ..Default::default() };
        // 그 때의 막대
        let bar = |t: i64| {
            let i = if step == 0 { (t - lo).div_euclid(HOUR) } else { (day_of(t) - start).div_euclid(step) };
            usize::try_from(i).ok().filter(|&i| i < n)
        };
        for (h, v) in hours.range(lo.div_euclid(HOUR)..) {
            let t = h * HOUR;
            if t > now {
                break;
            }
            p.tokens += v[0];
            p.cost += v[1] as f64 / 1e6;
            if let Some(i) = bar(t) {
                p.bars[i] += v[0];
            }
        }
        for s in &people {
            let mut at = s.prompts.iter().filter(|&&t| t >= lo && t <= now).peekable();
            if at.peek().is_none() {
                continue;
            }
            p.agents += 1;
            p.codex += s.codex as u32;
            if s.lost {
                p.lost += 1;
                for i in at.filter_map(|&t| bar(t)).collect::<HashSet<_>>() {
                    p.lost_bars[i] += 1;
                }
            }
        }
        p.peak = peak(&spans, lo, now);
        p.record = record && p.peak == today_peak;
        p.work_ms = work(&people, lo, now);
        periods.push(p);
    }

    // 잔디: 이번 주까지 21주, 날마다 토큰 · 에이전트
    let grass_from = today - weekday(today) - (GRASS_WEEKS - 1) * 7;
    let mut days = vec![(0u64, 0u32, 0u32); (today - grass_from + 1) as usize];
    for (h, v) in hours.range(day_start(grass_from).div_euclid(HOUR)..) {
        if let Some(d) = usize::try_from(day_of(h * HOUR) - grass_from).ok().and_then(|i| days.get_mut(i)) {
            d.0 += v[0];
        }
    }
    for s in &people {
        let mut seen = HashSet::new();
        for &t in &s.prompts {
            let i = day_of(t) - grass_from;
            if i >= 0 && seen.insert(i) {
                if let Some(d) = days.get_mut(i as usize) {
                    d.1 += 1;
                    d.2 += s.lost as u32;
                }
            }
        }
    }
    Usage { today, hour, first, periods, grass_from, days }
}

/// `f`를 낮은 우선순위로 따로 띄운 스레드에서 (QoS utility: 사람이 결과를 기다리는 긴 일. 처음엔 background
/// (`PRIO_DARWIN_BG`)였는데 디스크를 너무 늦춰서 다른 빌드가 도는 동안 처음 읽기가 몇 분 걸렸다). 재기: `GGL_USAGE_FG`면 그대로
fn low<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let job = std::thread::Builder::new().name("usage".into()).spawn(move || {
        if std::env::var_os("GGL_USAGE_FG").is_none() {
            unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
        }
        f()
    });
    job.map_err(|e| e.to_string())?.join().map_err(|_| "대화 기록을 세다 멈췄어요".to_string())
}

fn last() -> &'static Mutex<Option<(Instant, Usage)>> {
    static L: OnceLock<Mutex<Option<(Instant, Usage)>>> = OnceLock::new();
    L.get_or_init(Default::default)
}

/// 통계. `max_age`보다 오래됐으면 새로 붙은 기록을 읽어 다시 센다 (처음 한 번은 전부 읽어서 몇 초 걸린다)
pub fn get(max_age: Duration) -> Result<Usage, String> {
    static SCAN: Mutex<()> = Mutex::new(());
    let fresh = || {
        let l = last().lock().unwrap_or_else(|e| e.into_inner());
        l.as_ref().filter(|(at, _)| at.elapsed() < max_age).map(|(_, u)| u.clone())
    };
    if let Some(u) = fresh() {
        return Ok(u);
    }
    let _one = SCAN.lock().unwrap_or_else(|e| e.into_inner());
    // 기다리는 동안 다른 쪽이 셌으면 그것을
    if let Some(u) = fresh() {
        return Ok(u);
    }
    let u = low(|| {
        let said = said();
        build(&sums(), &said, now_ms())
    })?;
    *last().lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), u.clone()));
    Ok(u)
}

/// 시작 화면을 오래 안 열어도 하루에 한 번은 읽어 둔다: Claude Code가 30일 안 쓴 대화 기록을 지우기 전에 요약이 남아야 한다.
/// 앱을 켜고 10분 뒤가 처음 (그때까지 시작 화면이 읽었으면 그것으로)
pub fn keep_up() {
    let day = Duration::from_secs(86_400);
    std::thread::sleep(Duration::from_secs(600));
    loop {
        let _ = get(day);
        std::thread::sleep(day);
    }
}

// ───────────────────────── 최근 폴더 ─────────────────────────

#[derive(Serialize, Clone, Debug)]
pub struct Folder {
    pub name: String,
    pub path: String,
    /// 화면에 보일 경로 (홈은 `~`)
    pub short: String,
}

/// 기록 앞부분의 작업 폴더. `claude -p` 대화면 없음
fn head_cwd(path: &Path) -> Option<String> {
    let mut r = BufReader::new(File::open(path).ok()?);
    let mut buf = Vec::new();
    let mut cwd = None;
    for _ in 0..40 {
        buf.clear();
        if r.read_until(b'\n', &mut buf).ok()? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        if line.contains("\"entrypoint\":\"sdk-cli\"") {
            return None;
        }
        if cwd.is_none() && line.contains("\"cwd\":\"") {
            cwd = serde_json::from_str::<CwdLine>(line.trim_end()).ok().and_then(|c| c.cwd);
        }
        if cwd.is_some() && line.contains("\"entrypoint\":") {
            break;
        }
    }
    cwd
}

/// 저장소 맨 위 (브랜치 작업 폴더 `.claude/worktrees/<이름>`은 원래 저장소, 링크는 따라간 실제 폴더). 저장소가 아니면 그 폴더.
/// 없어진 폴더면 없음
fn repo_root(cwd: &str) -> Option<PathBuf> {
    let cwd = cwd.split("/.claude/worktrees/").next().unwrap_or(cwd);
    let p = std::fs::canonicalize(cwd).ok()?;
    Some(p.ancestors().find(|a| a.join(".git").exists()).unwrap_or(&p).to_path_buf())
}

/// 최근 30일 동안 Claude가 일한 폴더 (최근 순, `max`개). 기록 앞부분만 읽어서 빠르다.
/// 홈 · 임시 폴더 · 없어진 폴더 · `claude -p` 대화는 뺀다
pub fn folders(max: usize) -> Vec<Folder> {
    let home = home();
    let real_home = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let since = SystemTime::now() - Duration::from_secs(30 * 86_400);
    let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
    for proj in std::fs::read_dir(home.join(".claude/projects")).into_iter().flatten().flatten() {
        for f in std::fs::read_dir(proj.path()).into_iter().flatten().flatten() {
            let p = f.path();
            if p.extension().is_none_or(|x| x != "jsonl") {
                continue;
            }
            if let Some(t) = f.metadata().ok().and_then(|m| m.modified().ok()).filter(|t| *t >= since) {
                files.push((t, p));
            }
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<Folder> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for (_, p) in files {
        if out.len() >= max {
            break;
        }
        let Some(root) = head_cwd(&p).and_then(|c| repo_root(&c)) else { continue };
        let s = root.to_string_lossy().to_string();
        let temp = ["/private/", "/tmp/", "/var/folders/"].iter().any(|t| s.starts_with(t));
        if root == real_home || temp || !root.is_dir() || !seen.insert(root.clone()) {
            continue;
        }
        let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| s.clone());
        let short = match root.strip_prefix(&real_home) {
            Ok(rest) => format!("~/{}", rest.to_string_lossy()),
            Err(_) => s.clone(),
        };
        out.push(Folder { name, path: s, short });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude(lines: &[&str]) -> Sum {
        let mut s = Sum { kind: CLAUDE, ..Default::default() };
        for l in lines {
            s.line(l);
        }
        s
    }

    const PROMPT: &str = r#"{"parentUuid":null,"isSidechain":false,"type":"user","message":{"role":"user","content":"이거 고쳐줘"},"uuid":"u1","timestamp":"2026-12-17T01:00:00.000Z","entrypoint":"cli","cwd":"/Volumes/dev/app","sessionId":"s1"}"#;

    fn answer(id: &str, at: &str, out: u64) -> String {
        format!(
            r#"{{"parentUuid":"u1","isSidechain":false,"message":{{"model":"claude-opus-4-5","id":"{id}","type":"message","role":"assistant","content":[{{"type":"text","text":"네"}}],"usage":{{"input_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000,"output_tokens":{out},"iterations":[{{"input_tokens":3}}]}}}},"type":"assistant","uuid":"a1","timestamp":"{at}","cwd":"/Volumes/dev/app"}}"#
        )
    }

    #[test]
    fn counts_each_answer_once_and_its_work() {
        let a1 = answer("msg_1", "2026-12-17T01:00:05.000Z", 20);
        // 같은 답의 다음 블록 (출력이 늘었다) · 다른 답
        let a2 = answer("msg_1", "2026-12-17T01:00:09.000Z", 50);
        let a3 = answer("msg_2", "2026-12-17T01:10:00.000Z", 5);
        // 도구 결과 안의 글은 답이 아니다
        let tool = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"\"type\":\"assistant\""}]},"timestamp":"2026-12-17T01:05:00.000Z"}"#;
        let synthetic = answer("msg_x", "2026-12-17T03:00:00.000Z", 0).replace("claude-opus-4-5", "<synthetic>");
        // Claude Code가 적은 턴 시간 (팀원 것은 빼고)
        let turn = r#"{"parentUuid":"a1","isSidechain":false,"type":"system","subtype":"turn_duration","durationMs":601000,"messageCount":4,"timestamp":"2026-12-17T01:10:01.000Z","cwd":"/Volumes/dev/app"}"#;
        let side_turn = turn.replace("\"isSidechain\":false", "\"isSidechain\":true");
        let s = claude(&[PROMPT, &a1, tool, &a2, &a3, &synthetic, turn, &side_turn]);
        assert_eq!(s.turns, vec![(iso_ms("2026-12-17T01:10:01.000Z").unwrap(), 601_000)]);
        let tokens: u64 = s.hours.values().map(|v| v[0]).sum();
        assert_eq!(tokens, (10 + 100 + 1000 + 50) + (10 + 100 + 1000 + 5));
        assert_eq!(s.cwd, "/Volumes/dev/app");
        assert_eq!(s.prompts.len(), 1);
        // 말한 때부터 마지막 답까지 10분
        let spans: Vec<_> = s.all_spans().collect();
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].1 - spans[0].0, 10 * 60_000);
        // 값: 답마다 한 번, 나눈 것이 없는 캐시 쓰기는 5분 값 (Opus 4.5: 입력 5 · 쓰기 6.25 · 읽기 0.5 · 출력 25달러)
        let cost: u64 = s.hours.values().map(|v| v[1]).sum();
        let answer = |out: u64| 10 * 5 + 625 + 1000 / 2 + out * 25;
        assert_eq!(cost, answer(50) + answer(5));
    }

    #[test]
    fn prices_like_the_official_list() {
        // 입력 · 출력 · 5분 쓰기 · 1시간 쓰기 · 읽기 100만 토큰씩의 값을 더한 것
        for (model, want) in [
            ("claude-fable-5-2", 8.0 + 40.0 + 10.0 + 16.0 + 0.2),
            ("claude-fable-5-1", 10.0 + 50.0 + 12.5 + 20.0 + 0.25),
            ("claude-fable-5", 10.0 + 50.0 + 12.5 + 20.0 + 1.0),
            ("claude-opus-5-5", 4.0 + 20.0 + 5.0 + 8.0 + 0.2),
            ("claude-opus-5", 5.0 + 25.0 + 6.25 + 10.0 + 0.5),
            ("claude-opus-4-8", 5.0 + 25.0 + 6.25 + 10.0 + 0.5),
            ("claude-opus-4-20250514", 15.0 + 75.0 + 18.75 + 30.0 + 1.5),
            ("claude-sonnet-5-5", 2.0 + 10.0 + 2.5 + 4.0 + 0.1),
            ("claude-sonnet-5", 2.0 + 10.0 + 2.5 + 4.0 + 0.2),
            ("us.anthropic.claude-sonnet-4-5-20250929-v1:0", 3.0 + 15.0 + 3.75 + 6.0 + 0.3),
            ("claude-haiku-5-5", 0.5 + 2.5 + 0.625 + 1.0 + 0.05),
            ("claude-haiku-4-5-20251001", 1.0 + 5.0 + 1.25 + 2.0 + 0.1),
            // 표에 없는 새 모델은 같은 계열의 가장 새것으로, 모르는 계열은 값을 매기지 않는다
            ("claude-opus-6", 37.2),
            ("claude-opus-5-9", 37.2),
            ("gpt-6-astra", 0.0),
        ] {
            let got = price(model, false, &[1_000_000; 5]) / 1e6;
            assert!((got - want).abs() < 1e-9, "{model}: {got} {want}");
            assert!((price(model, true, &[1_000_000; 5]) / 1e6 - 2.0 * want).abs() < 1e-9);
        }
        // Haiku 5.5는 프롬프트(캐시까지)가 10만 토큰을 넘을 때만 비싸다. 출력은 넣지 않는다
        let haiku = |read: u64| price("claude-haiku-5-5", false, &[10_000, 1_000_000, 0, 0, read]);
        assert!((haiku(90_000) - (1_000.0 + 500_000.0 + 900.0)).abs() < 1e-6);
        assert!((haiku(90_001) - 5.0 * (1_000.0 + 500_000.0 + 900.01)).abs() < 1e-6);
        // 캐시 쓰기는 두는 시간으로 나눈다
        let u: Tokens = serde_json::from_str(
            r#"{"input_tokens":1,"output_tokens":2,"cache_creation_input_tokens":30,"cache_read_input_tokens":4,"cache_creation":{"ephemeral_5m_input_tokens":10,"ephemeral_1h_input_tokens":20},"speed":"standard"}"#,
        )
        .unwrap();
        assert_eq!(u.split(), [1, 2, 10, 20, 4]);
    }

    #[test]
    fn leaves_out_other_computers_and_copied_lines() {
        for here in ["/Users/me", "/Users/me/dev", "/Users/Shared/dev", "/Volumes/dev", "/private/tmp/x", "/workspace", ""] {
            assert!(!elsewhere(here, "/Users/me"), "{here}");
        }
        for there in ["/Users/you/dev", "/Users/meme", "/home/user/app", "/root", "C:\\Users\\me\\app"] {
            assert!(elsewhere(there, "/Users/me"), "{there}");
        }
        let turn = r#"{"type":"system","subtype":"turn_duration","durationMs":1000,"timestamp":"2026-12-17T01:10:01.000Z","cwd":"/Volumes/dev/app"}"#;
        let lines = [PROMPT.to_string(), answer("msg_1", "2026-12-17T01:00:05.000Z", 20), turn.to_string()];
        let read = |change: &dyn Fn(&String) -> String| {
            let lines: Vec<String> = lines.iter().map(change).collect();
            let s = claude(&lines.iter().map(String::as_str).collect::<Vec<_>>());
            (s.prompts.len(), s.hours.len(), s.turns.len())
        };
        assert_eq!(read(&|l| l.clone()), (1, 1, 1));
        // 다른 사람 맥에서 옮겨 온 기록
        assert_eq!(read(&|l| l.replace("/Volumes/dev/app", "/Users/someone-else/app")), (0, 0, 0));
        // 갈라 낸 대화에 복사된 원래 대화의 줄
        let copy = r#""forkedFrom":{"sessionId":"s0","messageUuid":"u0"},"cwd":"#;
        assert_eq!(read(&|l| l.replace("\"cwd\":", copy)), (0, 0, 0));
    }

    #[test]
    fn keeps_numbers_of_deleted_transcripts() {
        let dir = std::env::temp_dir().join(format!("skein-usage-kept-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = |n: &str| dir.join(n).to_string_lossy().to_string();
        std::fs::write(path("live.jsonl"), "").unwrap();
        let today = day_of(iso_ms("2026-12-17T03:00:00.000Z").unwrap());
        let one = |sid: &str| Cached { s: worked_at(sid, today, 10), ..Default::default() };
        // 판 4의 요약 파일: 남아 있는 기록은 다시 읽게 버리고, 지워진 기록은 남긴다
        let hour = (day_start(today) + 10 * HOUR) / HOUR;
        let v4 = format!(
            r#"{{"v":4,"files":{{
                "{}":{{"offset":9,"len":9,"s":{{"kind":0,"sid":"live","skip":false,"cwd":"/a","hours":{{"{hour}":[7000,1]}},"prompts":[1],"spans":[],"open":null}}}},
                "{}":{{"offset":9,"len":9,"s":{{"kind":0,"sid":"old","skip":false,"cwd":"/a","hours":{{"{hour}":[2000,5]}},"prompts":[{}],"spans":[],"open":null,"recent":[["msg_1",[1,2,3,4],{hour},2.93]]}}}},
                "{}":{{"offset":9,"len":9,"s":{{"kind":0,"sid":"p","skip":true,"cwd":"/a","hours":{{"{hour}":[9000,9]}},"prompts":[],"spans":[],"open":null}}}}
            }}}}"#,
            path("live.jsonl"),
            path("gone.jsonl"),
            hour * HOUR,
            path("headless.jsonl"),
        );
        std::fs::write(path("usage.json"), v4).unwrap();
        let mut held = Held::open(load(Path::new(&path("usage.json"))).unwrap(), CacheFile::default());
        assert!(!held.files.contains_key(&path("live.jsonl")));
        held.files.insert(path("live.jsonl"), one("live"));
        assert!(held.put_away(&HashSet::from([path("live.jsonl")])));
        assert_eq!(held.gone.keys().collect::<Vec<_>>(), [&path("gone.jsonl")]);
        // 쓸 때 파일에 이미 있던 것과 합친다
        let kept = dir.join("usage-kept.json");
        assert!(store(&kept, &CacheFile { v: 4, files: HashMap::from([("before".to_string(), one("before"))]) }));
        held.save_gone(&kept);
        assert!(!held.unsaved);
        // 다시 켜면 셋 다 센다 (지워진 대화의 파일이 돌아와도 두 번 세지 않는다)
        let files = HashMap::from([(path("live.jsonl"), one("live")), (path("gone.jsonl"), one("old"))]);
        let held = Held::open(CacheFile { v: CACHE_V, files }, load(&kept).unwrap());
        let all: Vec<Sum> = held.files.values().chain(held.gone.values()).map(|c| c.s.clone()).collect();
        let u = build(&all, &HashMap::new(), day_start(today) + 15 * HOUR);
        assert_eq!((u.periods[0].tokens, u.periods[0].agents), (1000 + 2000 + 1000, 3));
        // 망가진 파일은 옆에 남긴다
        std::fs::write(&kept, "{").unwrap();
        assert!(load(&kept).unwrap().files.is_empty());
        assert!(dir.join("usage-kept.json.bad").exists());
        // 있는데 못 읽으면 (여기서는 폴더라서) 덮어쓰지 않고 다음에 다시
        std::fs::create_dir(&kept).unwrap();
        let mut held = Held { gone: HashMap::from([("a".to_string(), one("a"))]), unsaved: true, ..Default::default() };
        held.save_gone(&kept);
        assert!(held.unsaved && kept.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn counts_conversations_whose_transcripts_are_gone() {
        let file = std::env::temp_dir().join(format!("skein-usage-said-{}.jsonl", std::process::id()));
        let line = |text: &str, id: &str| format!(r#"{{"display":"{text}","pastedContents":{{}},"timestamp":5,"project":"/a","sessionId":"{id}"}}"#) + "\n";
        let far = line("다른 맥에서", "f").replace("\"/a\"", "\"/Users/someone-else/app\"");
        let mut text = [line("고쳐줘", "a"), line("/clear", "b"), line("!ls", "c"), line("/Users/me/a.txt 봐줘", "d"), line(" ", "e"), far]
            .concat()
            .into_bytes();
        text.extend(b"{\"display\":\"\xff\"}\n");
        text.extend(line("또", "a").into_bytes());
        std::fs::write(&file, text).unwrap();
        let mut got = HashMap::new();
        read_said(&file, &mut got);
        let _ = std::fs::remove_file(&file);
        assert_eq!(got, HashMap::from([("a".to_string(), vec![5, 5]), ("d".to_string(), vec![5])]));

        // 목요일. 지워진 대화는 월 · 화에 말했다
        let today = day_of(iso_ms("2026-12-17T03:00:00.000Z").unwrap());
        let now = day_start(today) + 15 * HOUR;
        let said = HashMap::from([
            ("gone".to_string(), vec![day_start(today - 3) + HOUR, day_start(today - 2) + HOUR]),
            ("c".to_string(), vec![day_start(today - 1) + 10 * HOUR]),
            // 막 시작해서 대화 기록이 아직 없는 대화는 지워진 것이 아니다
            ("new".to_string(), vec![now - HOUR]),
        ]);
        let u = build(&[worked_at("f", today - 5, 10), worked_at("c", today - 1, 10)], &said, now);
        let of = |key: &str| u.periods.iter().find(|p| p.key == key).unwrap();
        assert_eq!((of("today").agents, of("today").lost), (0, 0));
        assert_eq!((of("week").agents, of("week").lost), (2, 1));
        assert_eq!(of("week").lost_bars, [1, 1, 0, 0, 0, 0, 0]);
        assert_eq!((of("d30").lost_bars[26], of("d30").lost_bars[27], of("d30").lost_bars[28]), (1, 1, 0));
        // 한 주에 두 번 말해도 한 명
        assert_eq!((of("all").agents, of("all").lost, of("all").lost_bars.last()), (3, 1, Some(&1)));
        assert_eq!(u.days[u.days.len() - 4..], [(0, 1, 1), (0, 1, 1), (1000, 1, 0), (0, 0, 0)]);
        // 첫 토큰 앞의 말은 세지 않는다
        let u = build(&[worked_at("c", today - 1, 10)], &said, now);
        assert_eq!((u.first, u.periods[3].agents), (today - 1, 1));
    }

    #[test]
    fn leaves_out_commands_notes_and_helpers_work() {
        let note = r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"<command-name>/clear</command-name>"},"timestamp":"2026-12-17T02:00:00.000Z"}"#;
        let resumed = r#"{"type":"user","message":{"role":"user","content":"This session is being continued from a previous conversation"},"timestamp":"2026-12-17T02:00:00.000Z"}"#;
        let stop = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user]"}]},"timestamp":"2026-12-17T02:00:00.000Z"}"#;
        let s = claude(&[note, resumed, stop]);
        assert!(s.prompts.is_empty());
        // 그림을 붙인 말은 첫 글 블록으로 본다
        let pic = r#"{"type":"user","message":{"role":"user","content":[{"type":"image","source":{"type":"base64","data":"iVBORw0KGgo="}},{"type":"text","text":"이 화면 봐줘"}]},"timestamp":"2026-12-17T02:00:00.000Z"}"#;
        assert_eq!(claude(&[pic]).prompts.len(), 1);
        let headless = PROMPT.replace("\"entrypoint\":\"cli\"", "\"entrypoint\":\"sdk-cli\"");
        assert!(claude(&[&headless]).skip);
        // 예전 기록의 팀원 답은 토큰만 세고 일한 구간은 늘리지 않는다
        let side = answer("msg_7", "2026-12-17T01:30:00.000Z", 1).replace("\"isSidechain\":false", "\"isSidechain\":true");
        let s = claude(&[PROMPT, &answer("msg_6", "2026-12-17T01:05:00.000Z", 1), &side]);
        assert_eq!(s.all_spans().map(|(a, b)| b - a).sum::<i64>(), 5 * 60_000);
        assert_eq!(s.hours.values().map(|v| v[0]).sum::<u64>(), 2 * 1111);
    }

    #[test]
    fn reads_codex_turns_and_skips_exec() {
        let meta = |who: &str| {
            format!(r#"{{"timestamp":"2026-12-17T01:00:00.000Z","type":"session_meta","payload":{{"id":"x","cwd":"/Volumes/dev/app","originator":"{who}"}}}}"#)
        };
        let start = r#"{"timestamp":"2026-12-17T01:00:01.000Z","type":"event_msg","payload":{"type":"task_started"}}"#;
        let done = r#"{"timestamp":"2026-12-17T01:03:01.000Z","type":"event_msg","payload":{"type":"task_complete"}}"#;
        let mut s = Sum { kind: CODEX, ..Default::default() };
        for l in [meta("codex-tui").as_str(), start, done] {
            s.line(l);
        }
        assert!(!s.skip);
        assert_eq!(s.all_spans().collect::<Vec<_>>(), vec![(s.prompts[0], s.prompts[0] + 180_000)]);
        let mut e = Sum { kind: CODEX, ..Default::default() };
        e.line(&meta("codex_exec"));
        assert!(e.skip);
    }

    #[test]
    fn drops_turns_left_open_for_hours() {
        // 말하고 5분 일한 뒤 7시간 뒤에 알림에 답한 말은 통째로 뺀다 (시안과 같다)
        let late = answer("msg_9", "2026-12-17T08:00:00.000Z", 1);
        let s = claude(&[PROMPT, &answer("msg_8", "2026-12-17T01:05:00.000Z", 1), &late]);
        assert_eq!(s.all_spans().count(), 0);
        let next = PROMPT.replace("01:00:00.000Z", "09:00:00.000Z");
        let s = claude(&[PROMPT, &answer("msg_8", "2026-12-17T01:05:00.000Z", 1), &late, &next]);
        assert!(s.spans.is_empty());
    }

    #[test]
    fn finds_the_busiest_moment() {
        let spans = [(0, 10), (5, 15), (10, 20), (12, 13)];
        assert_eq!(peak(&spans, 0, 100), 3);
        // 이어 붙은 구간은 겹친 것이 아니다
        assert_eq!(peak(&[(0, 10), (10, 20)], 0, 100), 1);
        assert_eq!(peak(&spans, 16, 100), 1);

    }

    /// 로컬 날 `day`의 `h`시에 말하고 30분 일한 대화
    fn worked_at(sid: &str, day: i64, h: i64) -> Sum {
        let at = day_start(day) + h * HOUR;
        Sum {
            kind: CLAUDE,
            sid: sid.into(),
            hours: BTreeMap::from([(at.div_euclid(HOUR), [1000, 2_930_000])]),
            prompts: vec![at],
            open: Some((at, at + 30 * 60_000)),
            turns: vec![(at + 30 * 60_000, 30 * 60_000)],
            ..Default::default()
        }
    }

    #[test]
    fn builds_periods_and_a_new_record() {
        let today = day_of(iso_ms("2026-12-17T03:00:00.000Z").unwrap());
        let now = day_start(today) + 15 * HOUR;
        // 오늘 둘이 같이, 어제 혼자, 그리고 오늘 것의 복사본 (같은 대화 번호: 에이전트 · 토큰 모두 한 번만)
        let a = worked_at("a", today, 10);
        let copy = a.clone();
        let all = [a, worked_at("b", today, 10), worked_at("c", today - 1, 10), copy];
        let none = HashMap::new();
        let u = build(&all, &none, now);
        let today_p = u.periods.iter().find(|p| p.key == "today").unwrap();
        assert_eq!(today_p.agents, 2);
        assert_eq!(today_p.peak, 2);
        assert!(today_p.record);
        assert_eq!(today_p.bars.len(), 24);
        assert_eq!(today_p.bars[10], 2000);
        assert_eq!(today_p.work_ms, 2 * 30 * 60_000);
        assert!((today_p.cost - 2.0 * 2.93).abs() < 1e-6);
        let all_p = u.periods.iter().find(|p| p.key == "all").unwrap();
        assert_eq!(all_p.agents, 3);
        assert_eq!(all_p.tokens, 3000);
        assert_eq!(u.first, today - 1);
        // 잔디는 21주, 오늘 칸 = 토큰 2000 · 에이전트 2
        assert_eq!(u.grass_from, today - weekday(today) - 20 * 7);
        assert_eq!(*u.days.last().unwrap(), (2000, 2, 0));
        assert_eq!(u.days[u.days.len() - 2], (1000, 1, 0));
        // 어제가 최고였으면 새 기록이 아니다
        let u = build(&[worked_at("c", today - 1, 10), worked_at("d", today - 1, 10), worked_at("e", today, 9)], &none, now);
        assert!(!u.periods[0].record);
    }

    #[test]
    fn moves_worktrees_and_links_to_their_repository() {
        let dir = std::env::temp_dir().join(format!("skein-usage-{}", std::process::id()));
        let repo = dir.join("app");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join(".claude/worktrees/fix-1/src")).unwrap();
        std::os::unix::fs::symlink(&repo, dir.join("link")).unwrap();
        let real = std::fs::canonicalize(&repo).unwrap();
        let wt = repo.join(".claude/worktrees/fix-1/src");
        assert_eq!(repo_root(&wt.to_string_lossy()), Some(real.clone()));
        assert_eq!(repo_root(&dir.join("link").to_string_lossy()), Some(real));
        assert_eq!(repo_root(&dir.join("gone").to_string_lossy()), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 이 맥의 기록으로 처음 읽기 · 다시 읽기를 잰다:
    /// `GGL_USAGE_DIR=$(mktemp -d) cargo test --release measures_usage_scan -- --ignored --nocapture`
    /// (`GGL_USAGE_FG=1`이면 낮은 우선순위 없이. 처음 읽기는 요약 파일 폴더가 비어 있을 때)
    #[test]
    #[ignore]
    fn measures_usage_scan() {
        let mb = || crate::payroll::footprint(std::process::id() as i32) as f64 / 1e6;
        println!("메모리 처음 {:.1}MB", mb());
        let t = Instant::now();
        let n = transcripts().len();
        println!("기록 {n}개 찾기: {:.0}ms", t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        let s = low(sums).unwrap();
        println!("처음 읽기 (또는 남은 요약 불러오기): {:.1}s, 요약 {}개, 메모리 {:.1}MB", t.elapsed().as_secs_f64(), s.len(), mb());
        for _ in 0..3 {
            let t = Instant::now();
            let _ = low(sums).unwrap();
            println!("다시 읽기 (새 줄만): {:.0}ms, 메모리 {:.1}MB", t.elapsed().as_secs_f64() * 1000.0, mb());
        }
        let s = low(sums).unwrap();
        let t = Instant::now();
        let said = said();
        println!("말한 기록 {}개: {:.0}ms", said.len(), t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        let u = build(&s, &said, now_ms());
        println!("세기: {:.0}ms", t.elapsed().as_secs_f64() * 1000.0);
        for p in &u.periods {
            println!(
                "  {}: 토큰 {:.1}억 · ${:.0} · 에이전트 {} (Codex {}, 기록 없음 {}) · 동시에 최고 {}{} · 일한 시간 {:.0}시간",
                p.key,
                p.tokens as f64 / 1e8,
                p.cost,
                p.agents,
                p.codex,
                p.lost,
                p.peak,
                if p.record { " 새 기록" } else { "" },
                p.work_ms as f64 / HOUR as f64
            );
        }
        let worked = u.days.iter().filter(|d| d.0 > 0 || d.1 > 0).count();
        let file = std::fs::metadata(cache_path()).map(|m| m.len() / 1024).unwrap_or(0);
        println!("  첫 날 {} · 잔디 {}칸 · 일한 날 {worked} · 요약 파일 {file}KB", u.first, u.days.len());
        let t = Instant::now();
        let f = folders(4);
        println!("최근 폴더 {:.0}ms: {:?}", t.elapsed().as_secs_f64() * 1000.0, f.iter().map(|f| &f.short).collect::<Vec<_>>());
    }
}
