//! 할 일 (2026-12-23): 여러 업무 도구에서 나에게 맡겨진 일을 우리 모양 하나(`Todo`)로 모은다: 노션(notion.rs) · GitHub(todo_github.rs) ·
//! Jira(todo_jira.rs). 도구마다 `todos`(목록) · `page`(원문) · `set_state`(상태) 셋이 있고, 어느 묶음(`Pick`)이 어느 도구인지는 번호의 앞이 말한다.
//! - 「불러오기」를 누를 때만 읽는다 (노션은 크롬 화면을 읽어서 탭이 열린다, notion.rs. GitHub · Jira를 먼저 읽는다). 처음 보는 일은 NEW, 사용자가 열어 보면 없어진다.
//! - 업무의 원문(본문 · 댓글 · 첨부)을 읽어 그대로 보인다. 새 일 · 바뀐 일은 미리 읽어 둔다 (끌 수 있다). AI 정리는 시킬 때만 (todo_brief.rs).
//! - 상태는 우리가 시작한 일만 저절로 바꾼다: 보내서 일하기 시작하면 「하는 중」, 업무 번호가 적힌 커밋이 개발계에 들어가면 「개발계」.
//!   앞으로만 간다. **완료는 절대 저절로 안 한다**: 운영은 사용자가 직접 올리고, 그 뒤에 체크한다.
//! 저장: 앱 자료 폴더의 `todos.json`(읽은 일 · 정리 · 고른 표)과 `todo-media/`(받은 첨부).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::notion::{self, Check, Pick, Source, Stop, Table, Tried};
use crate::todo_brief::{self, Brief, Raw, READ};
use crate::{todo_github as github, todo_jira as jira};

const DAY_MS: i64 = 86_400_000;
/// 보낸 일의 커밋이 개발계에 들어갔는지 보는 간격
const EVERY: Duration = Duration::from_secs(5 * 60);
/// 목록에서 사라진 일을 기억해 두는 동안
const KEEP_DAYS: i64 = 14;
/// GitHub · Jira의 찾기는 방금 바꾼 상태를 조금 늦게 안다
const LATE: i64 = 120_000;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Todo,
    Doing,
    Done,
}

/// 어느 도구에서 왔든 같은 모양의 할 일
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Todo {
    /// `notion:<페이지>` · `github:<저장소>#<번호>` · `jira:<번호>`
    pub id: String,
    pub source: String,
    /// 온 곳 (노션 업무 표, GitHub 이슈 · 리뷰, Jira)
    pub list: String,
    /// 업무 번호 (TASK-1788, skein#12)
    pub key: Option<String>,
    pub title: String,
    pub url: String,
    /// 그 도구의 상태 이름 그대로
    pub state: Option<String>,
    pub phase: Phase,
    /// 마감일 YYYY-MM-DD
    pub due: Option<String>,
    pub created: String,
    pub edited: String,
    /// 다른 칸들 (파트, 우선순위 …)
    pub facts: Vec<(String, String)>,
}

/// 이 일을 맡긴 에이전트
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Run {
    pub pane: String,
    pub session: Option<String>,
    pub cwd: String,
    pub at: i64,
    /// 사용자가 보내서 일하기 시작했다
    pub sent: bool,
    /// 「하는 중」으로 바꾸는 것을 끝냈다 (사용자가 되돌려도 다시 안 바꾼다)
    pub moved: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
struct Checked {
    at: i64,
    /// 체크하기 전 상태 (풀면 되돌린다)
    from: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct Rec {
    todo: Todo,
    seen: bool,
    /// 저장소 폴더
    project: Option<String>,
    /// 저장소를 사용자가 골랐다
    by_me: bool,
    /// 읽어 둔 원문과 그때의 `todo.edited`
    raw: Option<Raw>,
    raw_edited: String,
    raw_problem: Option<String>,
    brief: Option<Brief>,
    brief_problem: Option<String>,
    run: Option<Run>,
    checked: Option<Checked>,
    /// 개발계에 들어간 것으로 친 커밋 (같은 커밋으로 두 번 바꾸지 않는다)
    landed: Option<String>,
    /// 우리가 상태를 바꾼 시각
    changed_at: i64,
    /// 크롬으로 읽을 때: 업무 페이지에 적힌 마감일 (표에는 그 칸이 안 보일 수 있다)
    due: Option<String>,
    /// 목록에서 사라진 시각
    gone_at: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
struct Store {
    /// 읽어 오는 묶음들 (노션 표마다 하나, GitHub 이슈 · 리뷰, Jira)
    #[serde(alias = "notion")]
    picks: Vec<Pick>,
    /// 한 번이라도 읽은 표
    lists: BTreeSet<String>,
    /// 새 업무의 원문을 미리 읽어 둔다
    #[serde(alias = "auto_brief")]
    auto_read: bool,
    recs: BTreeMap<String, Rec>,
    /// 이은 노션 표 · 칸반 (설정에 다시 보여 줄 것), 마지막으로 크롬을 써 본 결과, 읽은 시각
    tables: Vec<Table>,
    /// 2026-12-23에는 하나만 이을 수 있었다 (`load`가 옮긴다)
    #[serde(skip_serializing_if = "Option::is_none")]
    table: Option<Table>,
    tried: Option<Tried>,
    jira: Option<jira::Account>,
    read_at: Option<i64>,
    /// 스프린트 이름 → 끝나는 날. 마감일이 빈 업무의 D-day로 쓴다
    ends: BTreeMap<String, String>,
}

impl Default for Store {
    fn default() -> Self {
        Store { picks: vec![], lists: BTreeSet::new(), auto_read: true, recs: BTreeMap::new(), tables: vec![], table: None, tried: None, jira: None, read_at: None, ends: BTreeMap::new() }
    }
}

impl Store {
    fn pick(&self, list: &str) -> Option<&Pick> {
        self.picks.iter().find(|p| p.id == list)
    }
    /// 새 묶음은 뒤에, 있던 것은 그 자리에서 바꾼다
    fn put(&mut self, pick: Pick) {
        match self.picks.iter_mut().find(|p| p.id == pick.id) {
            Some(p) => *p = pick,
            None => self.picks.push(pick),
        }
    }
}

// ───────────────────────── 저장 ─────────────────────────

static DIR: OnceLock<PathBuf> = OnceLock::new();
static STORE: Mutex<Option<Store>> = Mutex::new(None);

pub fn set_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

fn dir() -> PathBuf {
    // 시험: `GGL_TODO_DIR`에 따로 둔다
    if let Some(d) = std::env::var_os("GGL_TODO_DIR") {
        return PathBuf::from(d);
    }
    DIR.get().cloned().unwrap_or_else(|| std::env::temp_dir().join("skein"))
}

fn media_dir(id: &str) -> PathBuf {
    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    dir().join("todo-media").join(safe)
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn load() -> Store {
    let path = dir().join("todos.json");
    let Ok(text) = std::fs::read_to_string(&path) else { return Store::default() };
    let mut s: Store = serde_json::from_str(&text).unwrap_or_else(|_| {
        let _ = std::fs::rename(&path, path.with_extension("json.bad"));
        Store::default()
    });
    s.tables.extend(s.table.take());
    s.recs.values_mut().for_each(drop_ghost);
    s
}

/// 2026-12-24 전에는 댓글이 없는 노션 업무에서 댓글 입력칸의 내 얼굴 글자를 이름 · 날짜 없는 댓글 하나로 읽었다
fn drop_ghost(r: &mut Rec) {
    if let Some(raw) = r.raw.as_mut().filter(|raw| raw.read < READ && notion::talks(&r.todo.edited) == 0) {
        raw.comments.retain(|c| !(c.who.is_empty() && c.at.is_empty()));
    }
}

fn look<T>(f: impl FnOnce(&Store) -> T) -> T {
    f(STORE.lock().unwrap().get_or_insert_with(load))
}

fn edit<T>(f: impl FnOnce(&mut Store) -> T) -> T {
    let mut g = STORE.lock().unwrap();
    let s = g.get_or_insert_with(load);
    let out = f(s);
    let (path, tmp) = (dir().join("todos.json"), dir().join("todos.json.tmp"));
    let _ = std::fs::create_dir_all(dir());
    if let Ok(text) = serde_json::to_string(s) {
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
    out
}

// ───────────────────────── 화면에 주는 모양 ─────────────────────────

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[serde(flatten)]
    pub todo: Todo,
    /// 우선순위 (5 = 가장 먼저, 3 = 보통, 0 = 안 적힘)와 그 이름
    pub rank: u8,
    pub rank_name: Option<String>,
    /// 댓글 수
    pub talks: u32,
    pub is_new: bool,
    pub project: Option<String>,
    /// none | reading | ready | failed
    pub raw_state: &'static str,
    pub raw: Option<Raw>,
    pub raw_problem: Option<String>,
    /// none | making | ready | failed
    pub brief_state: &'static str,
    pub brief: Option<Brief>,
    pub brief_problem: Option<String>,
    pub run: Option<Run>,
    pub checked_at: Option<i64>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// 이은 표가 있다 (도크에 「할 일」이 생긴다)
    pub on: bool,
    pub auto_read: bool,
    pub syncing: bool,
    pub synced_at: Option<i64>,
    pub problems: Vec<Problem>,
    pub lists: Vec<Pick>,
    pub todos: Vec<Item>,
}

/// 어느 도구에서 무엇이 안 됐나
#[derive(Serialize, Clone, Debug)]
pub struct Problem {
    pub source: Source,
    pub say: String,
}

/// 저장하지 않는 지금 형편
#[derive(Default)]
struct Now {
    syncing: bool,
    problems: BTreeMap<Source, String>,
    reading: BTreeSet<String>,
    /// 읽는 중인 업무에서 먼저 받은 글과 댓글 (+ 찍을 첨부가 남았나). 다 읽으면 `Rec.raw`가 된다
    early: BTreeMap<String, (Raw, bool)>,
    making: BTreeSet<String>,
    /// 일하고 있던 자리 (일을 끝내면 개발계를 본다)
    busy: HashSet<String>,
    roots: Vec<String>,
}

static NOW: Mutex<Option<Now>> = Mutex::new(None);

fn now<T>(f: impl FnOnce(&mut Now) -> T) -> T {
    f(NOW.lock().unwrap().get_or_insert_with(Now::default))
}

fn step(busy: bool, name: &'static str, failed: bool, ready: bool) -> &'static str {
    if busy {
        name
    } else if failed {
        "failed"
    } else if ready {
        "ready"
    } else {
        "none"
    }
}

pub fn view() -> View {
    let (syncing, problems, reading, mut early, making) = now(|n| (n.syncing, n.problems.clone(), n.reading.clone(), n.early.clone(), n.making.clone()));
    look(|s| {
        let on: Vec<Pick> = s.picks.iter().filter(|p| p.on).cloned().collect();
        let recent = now_ms() - 2 * DAY_MS;
        let show = |r: &&Rec| {
            on.iter().any(|p| p.id == r.todo.list) && r.checked.as_ref().map_or(r.gone_at.is_none(), |c| c.at > recent)
        };
        let mut item = |r: &Rec| {
            let (raw_state, raw) = match early.remove(&r.todo.id) {
                Some((raw, shots)) => (if shots { "shots" } else { "ready" }, Some(raw)),
                None => (step(reading.contains(&r.todo.id), "reading", r.raw_problem.is_some(), r.raw.is_some()), r.raw.clone()),
            };
            Item {
                rank: notion::rank(&r.todo.facts).0,
                rank_name: notion::rank(&r.todo.facts).1,
                talks: notion::talks(&r.todo.edited),
                is_new: !r.seen && r.checked.is_none(),
                project: r.project.clone(),
                raw_state,
                raw,
                raw_problem: r.raw_problem.clone(),
                brief_state: step(making.contains(&r.todo.id), "making", r.brief_problem.is_some(), r.brief.is_some()),
                brief: r.brief.clone(),
                brief_problem: r.brief_problem.clone(),
                run: r.run.clone(),
                checked_at: r.checked.as_ref().map(|c| c.at),
                todo: r.todo.clone(),
            }
        };
        View {
            on: !on.is_empty(),
            auto_read: s.auto_read,
            syncing,
            synced_at: s.read_at,
            problems: problems.into_iter().filter(|(src, _)| on.iter().any(|p| p.source() == *src)).map(|(source, say)| Problem { source, say }).collect(),
            todos: s.recs.values().filter(show).map(&mut item).collect(),
            lists: on.clone(),
        }
    })
}

// ───────────────────────── 읽어 오기 ─────────────────────────

/// 읽어 온 표 하나를 기억에 합친다. `began` = 읽기 시작한 시각 (그 뒤에 우리가 바꾼 상태는 덮지 않는다)
fn merge(s: &mut Store, pick: &Pick, list: Vec<Todo>, began: i64) {
    let notion = pick.source() == Source::Notion;
    let began = if notion { began } else { began - LATE };
    // 처음 읽는 표면 전부 NEW로 하지 않는다 (아무것도 안 알려 주는 것과 같다)
    let first = s.lists.insert(pick.id.clone());
    let at = now_ms();
    let ids: HashSet<String> = list.iter().map(|t| t.id.clone()).collect();
    for mut t in list {
        let Some(r) = s.recs.get_mut(&t.id) else {
            s.recs.insert(t.id.clone(), Rec { seen: first, todo: t, ..Rec::default() });
            continue;
        };
        if r.changed_at >= began {
            (t.state, t.phase, t.edited) = (r.todo.state.clone(), r.todo.phase, r.todo.edited.clone());
        } else if pick.done.is_some() && t.phase != Phase::Done {
            // 완료로 바꿨던 일을 노션에서 다시 열었다
            r.checked = None;
        }
        // 노션 표에는 없고 업무 페이지에만 있는 것은 읽어 둔 대로
        if notion {
            // 칸반의 칸이 상태 묶음(「진행 중」)이거나 카드에 상태가 안 보이면, 업무 페이지에서 읽은 진짜 이름(「리뷰 중」)을 지킨다
            let real = |v: &Option<String>| v.as_ref().is_some_and(|v| pick.state.as_ref().is_some_and(|p| p.options.iter().any(|o| o.name == *v)));
            if !real(&t.state) && real(&r.todo.state) && (t.state.is_none() || t.phase == r.todo.phase) {
                (t.state, t.phase) = (r.todo.state.clone(), r.todo.phase);
            }
            t.created = std::mem::take(&mut r.todo.created);
            t.due = r.due.clone().or(t.due);
            let more: Vec<_> = r.todo.facts.iter().filter(|(n, _)| !t.facts.iter().any(|(m, _)| m == n)).cloned().collect();
            t.facts.extend(more);
        }
        r.todo = t;
        r.gone_at = None;
    }
    for r in s.recs.values_mut().filter(|r| r.todo.list == pick.id && !ids.contains(&r.todo.id)) {
        if r.changed_at < began {
            r.gone_at.get_or_insert(at);
        }
    }
    let old: Vec<String> = s.recs.iter().filter(|(_, r)| r.gone_at.is_some_and(|g| at - g > KEEP_DAYS * DAY_MS)).map(|(k, _)| k.clone()).collect();
    for id in old {
        s.recs.remove(&id);
        let _ = std::fs::remove_dir_all(media_dir(&id));
    }
}

/// 크롬을 써 본 결과를 남긴다 (설정의 준비 점검)
fn note_try(r: &Result<(), Stop>, table: bool) {
    let stop = match r {
        Ok(()) => None,
        // 어디가 문제인지 모르면 예전 결과를 그대로 둔다
        Err(Stop { at: None, .. }) => return,
        Err(Stop { at: Some(at), say }) => Some((*at, say.clone())),
    };
    edit(|s| s.tried = Some(Tried { at: now_ms(), table: table && stop.is_none(), stop }));
}

/// 앱이 아는 저장소들: `주인/이름` → 폴더 (같은 저장소의 작업 폴더가 여럿이면 짧은 쪽)
fn repos() -> HashMap<String, String> {
    static KEYS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
    let mut roots = now(|n| n.roots.clone());
    roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
    let mut g = KEYS.lock().unwrap();
    let keys = g.get_or_insert_with(HashMap::new);
    roots.into_iter().filter_map(|r| Some((keys.entry(r.clone()).or_insert_with(|| crate::ledger::remote_key(&r)).as_ref()?.to_lowercase(), r))).collect()
}

fn read(pick: &Pick, began: i64) -> Result<(), String> {
    let list = match pick.source() {
        Source::Notion => return read_notion(pick, began),
        Source::Github => github::todos(pick)?,
        Source::Jira => jira::todos(&look(|s| s.jira.clone()).ok_or("설정에서 Jira를 이어 주세요")?, pick)?,
    };
    let repos = if pick.source() == Source::Github { repos() } else { HashMap::new() };
    let root = |id: &str| github::split(id).and_then(|(repo, _)| repos.get(&repo.to_lowercase()).cloned());
    let list: Vec<Todo> = list.into_iter().filter(|t| !pick.only || root(&t.id).is_some()).collect();
    edit(|s| {
        merge(s, pick, list, began);
        // GitHub 업무는 어느 저장소 일인지 이미 안다
        for r in s.recs.values_mut().filter(|r| r.todo.list == pick.id && r.project.is_none() && !r.by_me) {
            r.project = root(&r.todo.id);
        }
        s.read_at = Some(now_ms());
    });
    Ok(())
}

fn read_notion(pick: &Pick, began: i64) -> Result<(), String> {
    let today = today();
    let ends = look(|s| s.ends.clone());
    let got = notion::todos(pick, &|name| ends.get(name).is_some_and(|d| *d >= today));
    let r = got.as_ref().map(|_| ()).map_err(Clone::clone);
    note_try(&r, true);
    let mut got = got.map_err(|e| e.say)?;
    edit(|s| {
        s.ends.extend(got.ends);
        for t in got.todos.iter_mut().filter(|t| t.due.is_none()) {
            t.due = notion::sprint(&t.facts).and_then(|n| s.ends.get(&n).cloned());
        }
        if got.missing > 0 {
            // 덜 읽었으면 안 보이는 일을 없어진 것으로 치지 않는다
            let have: HashSet<String> = got.todos.iter().map(|t| t.id.clone()).collect();
            got.todos.extend(s.recs.values().filter(|r| r.todo.list == pick.id && r.gone_at.is_none() && r.checked.is_none() && !have.contains(&r.todo.id)).map(|r| r.todo.clone()));
        }
        merge(s, pick, got.todos, began);
        s.read_at = Some(now_ms());
    });
    if got.missing > 0 { Err(format!("업무 {}개를 못 읽었어요", got.missing)) } else { Ok(()) }
}

/// 오늘 (이 맥의 시간대) YYYY-MM-DD
fn today() -> String {
    let t = (now_ms() / 1000) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    format!("{}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
}

/// `only` = 이 묶음만 (방금 설정에서 고친 것)
fn sync(only: Option<&str>) {
    let mut picks: Vec<Pick> = look(|s| s.picks.iter().filter(|p| p.on && only.is_none_or(|o| o == p.id)).cloned().collect());
    if picks.is_empty() {
        return;
    }
    now(|n| n.syncing = true);
    changed();
    // 노션은 크롬을 열어야 해서 오래 걸린다: 빠른 것부터 보인다
    picks.sort_by_key(|p| p.source() == Source::Notion);
    let mut bad: BTreeMap<Source, String> = BTreeMap::new();
    for pick in &picks {
        let began = now_ms();
        if let Err(e) = read(pick, began) {
            bad.entry(pick.source()).or_insert(e);
        }
        changed();
    }
    now(|n| {
        n.syncing = false;
        picks.iter().for_each(|p| drop(n.problems.remove(&p.source())));
        n.problems.extend(bad);
    });
    changed();
    settle();
    want_reads();
}

// ───────────────────────── 상태 ─────────────────────────

fn put_state(id: &str, name: &str) -> Result<(), String> {
    let (list, state) = look(|s| s.recs.get(id).map(|r| (r.todo.list.clone(), r.todo.state.clone()))).ok_or("없어진 할 일이에요")?;
    if state.as_deref() == Some(name) {
        return Ok(());
    }
    let pick = look(|s| s.pick(&list).cloned()).ok_or("이어 둔 표가 아니에요")?;
    let prop = pick.state.as_ref().ok_or("이 표에는 상태 칸이 없어요")?;
    match pick.source() {
        // 시험(`states_follow_the_work`)에서는 크롬을 열지 않는다
        Source::Notion if cfg!(test) && pick.url.is_empty() => {}
        Source::Notion => {
            let r = notion::set_state(id, &prop.name, name);
            note_try(&r, true);
            r.map_err(|e| e.say)?;
        }
        Source::Github => github::set_state(id, name)?,
        Source::Jira => jira::set_state(&look(|s| s.jira.clone()).ok_or("설정에서 Jira를 이어 주세요")?, id, name)?,
    }
    edit(|s| {
        if let Some(r) = s.recs.get_mut(id) {
            r.todo.phase = pick.phase(Some(name));
            r.todo.state = Some(name.into());
            r.changed_at = now_ms();
        }
    });
    Ok(())
}

/// 저절로 바꾸는 상태 둘. 형편을 보고 정하니 여러 번 불러도 같다 (네트워크가 끊겼으면 다음에 다시)
fn settle() {
    struct Plan {
        id: String,
        title: String,
        to: String,
        commit: Option<String>,
    }
    let started: Vec<(String, Option<String>)> = look(|s| {
        let need = |r: &&Rec| r.checked.is_none() && r.gone_at.is_none() && r.run.as_ref().is_some_and(|x| x.sent && !x.moved);
        s.recs.values().filter(need).map(|r| (r.todo.id.clone(), s.pick(&r.todo.list).and_then(|p| p.doing.clone()).filter(|_| r.todo.phase == Phase::Todo))).collect()
    });
    let mut plans: Vec<Plan> = Vec::new();
    for (id, to) in started {
        match to {
            Some(to) => plans.push(Plan { title: String::new(), id, to, commit: None }),
            None => edit(|s| s.recs.get_mut(&id).and_then(|r| r.run.as_mut()).map(|x| x.moved = true).unwrap_or(())),
        }
    }
    // 개발계: 우리가 보낸 일 가운데 업무 번호가 있는 것만, 보낸 뒤에 들어간 커밋만
    let waiting: Vec<(Rec, String)> = look(|s| {
        let live = |r: &&Rec| r.checked.is_none() && r.gone_at.is_none() && r.run.as_ref().is_some_and(|x| x.sent);
        s.recs.values().filter(live).filter_map(|r| Some((r.clone(), s.pick(&r.todo.list)?.dev.clone()?))).filter(|(r, dev)| r.todo.state.as_ref() != Some(dev) && r.todo.phase != Phase::Done).collect()
    });
    for (r, dev) in waiting {
        let (Some(key), Some(run)) = (&r.todo.key, &r.run) else { continue };
        let Some((_, commit)) = crate::ledger::landed(&run.cwd, key, run.at) else { continue };
        if r.landed.as_ref() != Some(&commit) {
            plans.retain(|p| p.id != r.todo.id);
            plans.push(Plan { id: r.todo.id.clone(), title: r.todo.title.clone(), to: dev, commit: Some(commit) });
        }
    }
    for p in plans {
        match put_state(&p.id, &p.to) {
            Ok(()) => {
                edit(|s| {
                    if let Some(r) = s.recs.get_mut(&p.id) {
                        r.run.iter_mut().for_each(|x| x.moved = true);
                        if p.commit.is_some() {
                            r.landed = p.commit.clone();
                        }
                    }
                });
                if p.commit.is_some() {
                    tell(Note::Landed { title: p.title, state: p.to });
                }
            }
            Err(e) => {
                let source = look(|s| s.recs.get(&p.id).and_then(|r| s.pick(&r.todo.list)).map(Pick::source));
                now(|n| source.map(|src| n.problems.insert(src, e)));
            }
        }
        changed();
    }
}

/// 완료 체크. 상태를 못 바꿨으면 체크도 안 된다
pub fn check(id: &str, on: bool) -> Result<(), String> {
    let (state, done, from) = look(|s| {
        let r = s.recs.get(id)?;
        let p = s.pick(&r.todo.list)?;
        Some((r.todo.state.clone(), p.state.as_ref().and(p.done.clone()), r.checked.as_ref().and_then(|c| c.from.clone())))
    })
    .ok_or("없어진 할 일이에요")?;
    match (on, &done, &from) {
        (true, Some(done), _) => put_state(id, done)?,
        (false, Some(_), Some(from)) => put_state(id, from)?,
        // 체크하기 전에 상태가 비어 있었다: 처음 상태로 (노션의 상태 칸은 비울 수 없다)
        (false, Some(_), None) => {
            if let Some(first) = look(|s| Some(s.pick(&s.recs.get(id)?.todo.list)?.state.as_ref()?.options.iter().find(|o| o.phase == Phase::Todo)?.name.clone())) {
                put_state(id, &first)?;
            }
        }
        _ => {}
    }
    edit(|s| {
        if let Some(r) = s.recs.get_mut(id) {
            r.checked = on.then(|| Checked { at: now_ms(), from: state });
            r.seen = true;
            r.gone_at = None;
        }
    });
    Ok(())
}

/// 상태를 직접 고른다. 끝난 상태를 고르면 체크한 것과 같다
pub fn choose_state(id: &str, name: &str) -> Result<(), String> {
    let before = look(|s| s.recs.get(id).and_then(|r| r.todo.state.clone()));
    put_state(id, name)?;
    edit(|s| {
        if let Some(r) = s.recs.get_mut(id) {
            r.seen = true;
            r.gone_at = None;
            match (r.todo.phase, &r.checked) {
                (Phase::Done, None) => r.checked = Some(Checked { at: now_ms(), from: before }),
                (Phase::Done, Some(_)) => {}
                _ => r.checked = None,
            }
        }
    });
    Ok(())
}

/// 열어 봤다: NEW가 없어지고, 원문이 없거나 바뀌었으면 읽는다
pub fn open(id: &str) {
    if look(|s| s.recs.get(id).is_some_and(|r| !r.seen)) {
        edit(|s| s.recs.get_mut(id).map(|r| r.seen = true));
    }
    if look(|s| s.recs.get(id).is_some_and(|r| stale(r) && r.checked.is_none())) {
        read_soon(id);
    }
}

/// 첨부 그림 하나 (화면에 보여 준다). 그 업무의 첨부 목록에 있는 이름만
pub fn shot(id: &str, name: &str) -> Result<Vec<u8>, String> {
    let file = look(|s| {
        let raw = s.recs.get(id)?.raw.as_ref()?;
        raw.files.iter().map(PathBuf::from).find(|f| f.file_name().is_some_and(|n| n == name))
    });
    std::fs::read(file.ok_or("없는 그림이에요")?).map_err(|_| "그림을 열지 못했어요".into())
}

pub fn set_project(id: &str, root: Option<String>) {
    edit(|s| {
        if let Some(r) = s.recs.get_mut(id) {
            (r.by_me, r.project) = (root.is_some(), root);
        }
    });
}

// ───────────────────────── 에이전트에게 맡기기 ─────────────────────────

/// 에이전트 입력칸에 붙일 글. 보내는 것은 사용자가 한다
pub fn prompt(id: &str) -> Result<String, String> {
    let early = now(|n| n.early.get(id).cloned());
    let mut r = look(|s| s.recs.get(id).cloned()).ok_or("없어진 할 일이에요")?;
    let Some((raw, shots)) = early else { return Ok(write_prompt(&r)) };
    r.raw = Some(raw);
    Ok(write_prompt(&r) + if shots { "- 첨부 그림은 아직 받지 못했어요. [첨부 1]처럼 적힌 자리가 꼭 필요하면 먼저 물어봐 주세요.\n" } else { "" })
}

fn write_prompt(r: &Rec) -> String {
    let t = &r.todo;
    let review = t.list == github::REVIEWS;
    let mut o = format!("{}\n\n{}{}\n{}\n", if review { "PR 리뷰를 도와주세요." } else { "업무를 하나 맡아 주세요." }, t.key.as_ref().map(|k| format!("[{k}] ")).unwrap_or_default(), t.title, t.url);
    match &r.brief {
        Some(b) => {
            if !b.summary.is_empty() {
                o.push_str(&format!("\n{}\n", b.summary));
            }
            if !b.requirements.is_empty() {
                o.push_str("\n요구사항\n");
                b.requirements.iter().enumerate().for_each(|(i, n)| o.push_str(&format!("{}. {}\n", i + 1, n.text)));
            }
            if !b.questions.is_empty() {
                o.push_str("\n아직 정해지지 않은 것 (코드를 봐도 모르겠으면 먼저 물어봐 주세요)\n");
                b.questions.iter().for_each(|q| o.push_str(&format!("- {q}\n")));
            }
        }
        None => {}
    }
    match &r.raw {
        Some(raw) => {
            if r.brief.is_none() {
                o.push_str(&format!("\n업무에 적힌 글 그대로예요.\n\n{}", todo_brief::plain(raw)));
            }
            if !raw.files.is_empty() {
                o.push_str("\n첨부 (직접 열어 봐 주세요. 동영상은 떼어 낸 장면이에요)\n");
                raw.files.iter().for_each(|f| o.push_str(&format!("- {}: {f}\n", todo_brief::label(f))));
            }
        }
        None if r.brief.is_none() => o.push_str("\n업무 내용은 아직 읽지 못했어요. 모르는 것은 먼저 물어봐 주세요.\n"),
        None => {}
    }
    if review {
        o.push_str("\n진행\n- 바뀐 코드를 읽고, 잘못될 수 있는 곳을 파일과 줄로 짚어 주세요.\n- 코드는 고치지 말고, GitHub에 리뷰나 댓글도 올리지 마세요. 제가 보고 직접 올려요.\n");
        return o;
    }
    o.push_str("\n진행\n- 고치고 테스트한 다음 개발계까지 올려 주세요.\n- 운영에는 올리지 마세요. 운영은 제가 직접 올려요.\n");
    // GitHub는 #12만 적어도 그 저장소의 이슈로 이어진다
    if let Some(k) = t.key.as_ref().map(|k| if t.source == "github" { k.trim_start_matches(|c| c != '#') } else { k }) {
        o.push_str(&format!("- 커밋 제목 끝에 ({k})를 붙여 주세요.\n"));
    }
    o
}

pub fn started(id: &str, pane: String, cwd: String) {
    edit(|s| {
        if let Some(r) = s.recs.get_mut(id) {
            r.seen = true;
            r.run = Some(Run { pane, cwd, at: now_ms(), ..Run::default() });
        }
    });
}

/// 맡긴 대화를 다시 열었다 (자리만 바뀐다)
pub fn resumed(id: &str, pane: String) {
    edit(|s| s.recs.get_mut(id).and_then(|r| r.run.as_mut()).map(|x| x.pane = pane));
}

/// 에이전트 자리 하나의 지금
#[derive(Clone, Debug, Default)]
pub struct Seat {
    pub pane: String,
    pub status: String,
    pub session: Option<String>,
    pub cwd: String,
}

/// 맡긴 그 에이전트인지. 자리 번호는 다시 쓰일 수 있어서 대화나 폴더가 같은지도 본다 (`/clear`는 대화만, 작업 폴더를 옮기면 폴더만 바뀐다)
fn same_run(run: &Run, s: &Seat) -> bool {
    s.pane == run.pane && (run.session.is_none() || s.session == run.session || s.cwd == run.cwd)
}

/// 에이전트 목록이 바뀔 때마다 (main.rs의 watch). 처음 일하기 시작하면 보낸 것으로 치고, 일을 끝내면 개발계를 본다
pub fn on_office(seats: &[Seat]) {
    let mine: Vec<(String, Run)> = look(|s| s.recs.iter().filter_map(|(id, r)| Some((id.clone(), r.run.clone()?))).collect());
    let mut nudge = false;
    for (id, run) in mine {
        let Some(Seat { pane, status, session, .. }) = seats.iter().find(|s| same_run(&run, s)) else { continue };
        let working = status == "working";
        let first = working && !run.sent;
        if first || (session.is_some() && *session != run.session) {
            edit(|s| {
                if let Some(x) = s.recs.get_mut(&id).and_then(|r| r.run.as_mut()) {
                    x.session = session.clone().or(x.session.take());
                    if first {
                        (x.sent, x.at) = (true, now_ms());
                    }
                }
            });
        }
        let stopped = now(|n| if working { n.busy.insert(pane.clone()) && false } else { n.busy.remove(pane) });
        nudge |= first || stopped;
    }
    if nudge {
        ask(Job::Settle);
        changed();
    }
}

// ───────────────────────── 원문과 정리 ─────────────────────────

/// 원문을 새로 읽을 까닭이 있나 (안 읽었거나, 읽은 뒤 제목 · 댓글 수가 달라졌거나, 노션 댓글을 예전 방법으로 읽었다)
fn stale(r: &Rec) -> bool {
    let old = |raw: &Raw| raw.read < READ && !raw.comments.is_empty() && r.todo.id.starts_with("notion:");
    r.raw.as_ref().is_none_or(old) || r.todo.edited != r.raw_edited
}

/// 미리 읽어 둘 일을 줄 세운다. 업무마다 크롬 탭을 열어야 해서 NEW와, 읽은 뒤 바뀐 것만. 나머지는 열어 볼 때
fn want_reads() {
    let want: Vec<String> = look(|s| {
        if !s.auto_read {
            return vec![];
        }
        let need = |r: &&Rec| {
            let mine = r.gone_at.is_none() && r.checked.is_none() && s.pick(&r.todo.list).is_some_and(|p| p.on);
            mine && stale(r) && (r.raw.is_some() || (!r.seen && r.raw_problem.is_none()))
        };
        let mut list: Vec<&Rec> = s.recs.values().filter(need).collect();
        // NEW 먼저, 그다음 마감이 가까운 것
        list.sort_by_key(|r| (r.seen, r.todo.due.is_none(), r.todo.due.clone()));
        list.into_iter().map(|r| r.todo.id.clone()).collect()
    });
    for id in want {
        ask(Job::Read(id, false));
    }
}

/// 업무의 본문 · 댓글 · 첨부. 노션은 페이지에만 있는 마감일 · 만든 날도 채운다
fn read_material(id: &str, pick: &Pick) -> Result<notion::Material, String> {
    let shots = notion::shots_dir(&media_dir(id));
    match pick.source() {
        Source::Github => return github::page(id, &shots),
        Source::Jira => return jira::page(&look(|s| s.jira.clone()).ok_or("설정에서 Jira를 이어 주세요")?, id, &shots),
        Source::Notion => {}
    }
    let talks = look(|s| s.recs.get(id).map_or(0, |r| notion::talks(&r.todo.edited)));
    let got = notion::page(id, pick, &shots, talks, &mut |m, shots| {
        now(|n| n.early.insert(id.to_string(), (todo_brief::text_only(m), shots)));
        changed();
    });
    note_try(&got.as_ref().map(|_| ()).map_err(Clone::clone), true);
    let p = got.map_err(|e| e.say)?;
    edit(|s| {
        s.ends.extend(p.end.clone());
        if let Some(r) = s.recs.get_mut(id) {
            r.due = p.due.clone();
            r.todo.due = p.due.or(p.end.map(|e| e.1)).or(r.todo.due.take());
            r.todo.created = p.created.unwrap_or_default();
            r.todo.facts = p.facts;
            if let (Some(state), None) = (p.state, &r.checked) {
                r.todo.phase = pick.phase(Some(&state));
                r.todo.state = Some(state);
            }
        }
    });
    Ok(p.material)
}

/// 하나 읽는다. `force`가 아니면 읽은 뒤 바뀐 것이 없을 때 그대로 둔다
fn read_one(id: &str, force: bool) {
    let rec = look(|s| s.recs.get(id).cloned()).filter(|r| force || stale(r));
    let pick = rec.as_ref().and_then(|r| look(|s| s.pick(&r.todo.list).cloned()));
    if let (Some(rec), Some(pick)) = (rec, pick) {
        now(|n| n.reading.insert(id.to_string()));
        changed();
        let got = read_material(id, &pick).and_then(|m| todo_brief::keep(m, &media_dir(id)));
        let _ = std::fs::remove_dir_all(notion::shots_dir(&media_dir(id)));
        // 첨부를 찍다 멈췄으면 글은 남긴다
        let early = now(|n| n.early.get(id).map(|e| e.0.clone()));
        edit(|s| {
            let Some(r) = s.recs.get_mut(id) else { return };
            r.raw_edited = rec.todo.edited.clone();
            r.raw_problem = got.as_ref().err().cloned();
            if let Some(raw) = got.ok().or(early) {
                // 원문이 달라졌으면 예전 정리는 틀린 말이 된다 (읽는 법만 바뀐 것은 달라진 것이 아니다)
                let same = |old: &Raw| old.body == raw.body && (old.comments == raw.comments || (old.read < READ && rec.raw_edited == rec.todo.edited));
                if r.raw.as_ref().is_some_and(|old| !same(old)) {
                    r.brief = None;
                }
                r.raw = Some(raw);
            }
        });
    }
    now(|n| (n.early.remove(id), n.reading.remove(id)));
    changed();
}

/// 읽어 둔 원문을 Claude가 요구사항으로 정리한다 (사용자가 시킬 때만)
fn brief(id: &str) {
    if look(|s| s.recs.get(id).is_some_and(|r| r.raw.is_none())) {
        read_one(id, true);
    }
    if let Some((todo, raw)) = look(|s| s.recs.get(id).and_then(|r| Some((r.todo.clone(), r.raw.clone()?)))) {
        let roots = now(|n| n.roots.clone());
        let name = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
        let names: Vec<String> = roots.iter().map(|r| name(r)).collect::<BTreeSet<_>>().into_iter().collect();
        let past: Vec<(String, String)> = look(|s| s.recs.values().filter(|r| r.by_me).filter_map(|r| Some((r.todo.title.clone(), name(r.project.as_ref()?)))).take(12).collect());
        let got = todo_brief::make(&todo, &raw, &names, &past);
        edit(|s| {
            let Some(r) = s.recs.get_mut(id) else { return };
            r.brief_problem = got.as_ref().err().cloned();
            if let Ok((b, project)) = got {
                r.brief = Some(b);
                let root = project.and_then(|p| roots.iter().find(|r| name(r) == p).cloned());
                let known = r.todo.source == "github" && r.project.is_some();
                if !r.by_me && !known && root.is_some() {
                    r.project = root;
                }
            }
        });
    }
    now(|n| n.making.remove(id));
    changed();
}

// ───────────────────────── 뒤에서 도는 일 ─────────────────────────

enum Job {
    /// 불러오기 (한 묶음만이면 그 번호)
    Sync(Option<String>),
    Settle,
    /// 원문 읽기 (사용자가 눌렀나)
    Read(String, bool),
    Brief(String),
}

/// 그 업무를 읽으라는 것을 모두 뺀다: 뺀 것이 있나
fn drop_reads(jobs: &mut Vec<Job>, id: &str) -> bool {
    let n = jobs.len();
    jobs.retain(|j| !matches!(j, Job::Read(x, _) if x == id));
    jobs.len() < n
}

/// 화면에 한 줄로 알릴 것
#[derive(Serialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Note {
    /// 개발계에 올라가서 상태를 바꿨다
    Landed { title: String, state: String },
}

type OnChange = Box<dyn Fn() + Send + Sync>;
type OnNote = Box<dyn Fn(Note) + Send + Sync>;
static ON_CHANGE: OnceLock<OnChange> = OnceLock::new();
static ON_NOTE: OnceLock<OnNote> = OnceLock::new();
/// (목록 · 상태, 원문 · 정리): 원문은 하나에 이십 초쯤 걸려서 따로 돈다
static JOBS: OnceLock<Mutex<(Sender<Job>, Sender<Job>)>> = OnceLock::new();

fn changed() {
    if let Some(f) = ON_CHANGE.get() {
        f();
    }
}

fn tell(n: Note) {
    if let Some(f) = ON_NOTE.get() {
        f(n);
    }
}

fn ask(job: Job) {
    if let Some(j) = JOBS.get() {
        let j = j.lock().unwrap();
        let _ = match job {
            Job::Read(..) | Job::Brief(_) => j.1.send(job),
            _ => j.0.send(job),
        };
    }
}

/// 앱을 켤 때 한 번. 이은 표가 없으면 아무것도 안 한다
pub fn start(on_change: OnChange, on_note: OnNote) {
    let _ = ON_CHANGE.set(on_change);
    let _ = ON_NOTE.set(on_note);
    let (a, quick) = channel::<Job>();
    let (b, slow) = channel::<Job>();
    if JOBS.set(Mutex::new((a, b))).is_err() {
        return;
    }
    std::thread::spawn(move || {
        // 켤 때 화면이 뜨는 것부터
        std::thread::sleep(Duration::from_secs(4));
        loop {
            match quick.recv_timeout(EVERY) {
                Ok(Job::Sync(only)) => sync(only.as_deref()),
                Ok(_) | Err(RecvTimeoutError::Timeout) => settle(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    std::thread::spawn(move || {
        let mut jobs: Vec<Job> = Vec::new();
        loop {
            if jobs.is_empty() {
                let Ok(j) = slow.recv() else { return };
                jobs.push(j);
            }
            jobs.extend(slow.try_iter());
            // 사용자가 마지막에 누른 것부터 (지금 보고 있는 것), 미리 읽기는 그다음에 차례대로
            let mine = |j: &Job| matches!(j, Job::Read(_, true) | Job::Brief(_));
            match jobs.remove(jobs.iter().rposition(mine).unwrap_or(0)) {
                Job::Read(id, force) => {
                    drop_reads(&mut jobs, &id);
                    read_one(&id, force);
                    // 읽는 동안 그 줄을 또 누른 것까지 이것으로 됐다 (한 번 더 읽느라 뒤의 업무가 이십 초씩 더 기다렸다)
                    jobs.extend(slow.try_iter());
                    if drop_reads(&mut jobs, &id) {
                        now(|n| n.reading.remove(&id));
                        changed();
                    }
                }
                Job::Brief(id) => {
                    if jobs.iter().any(|j| matches!(j, Job::Read(x, _) if *x == id)) {
                        read_one(&id, false);
                    }
                    jobs.retain(|j| !matches!(j, Job::Brief(x) | Job::Read(x, _) if *x == id));
                    brief(&id);
                }
                _ => {}
            }
        }
    });
}

pub fn sync_soon() {
    ask(Job::Sync(None));
}

/// 원문을 (다시) 읽는다: 사용자가 눌렀다
pub fn read_soon(id: &str) {
    now(|n| n.reading.insert(id.to_string()));
    ask(Job::Read(id.into(), true));
}

/// 사용자가 「AI로 정리」를 눌렀다
pub fn brief_soon(id: &str) {
    now(|n| n.making.insert(id.to_string()));
    ask(Job::Brief(id.into()));
}

pub fn set_roots(roots: Vec<String>) {
    now(|n| n.roots = roots);
}

pub fn set_auto(on: bool) {
    edit(|s| s.auto_read = on);
    if on {
        want_reads();
    }
}

// ───────────────────────── 이을 곳 고르기 (설정 → 할 일) ─────────────────────────

/// 묶음 하나를 고친다 (노션 · Jira). 그 묶음만 다시 읽는다
pub fn save_pick(pick: Pick, reguess: bool) -> Pick {
    let pick = if reguess { let s = pick.state.clone(); notion::with_state(pick, s) } else { pick };
    edit(|s| s.put(pick.clone()));
    changed();
    ask(Job::Sync(Some(pick.id.clone())));
    pick
}

pub fn github_want() -> github::Want {
    look(|s| github::want(&s.picks))
}

pub fn set_github(w: github::Want) -> github::Want {
    edit(|s| github::picks(&w).into_iter().for_each(|p| s.put(p)));
    changed();
    [github::ISSUES, github::REVIEWS].iter().for_each(|id| ask(Job::Sync(Some(id.to_string()))));
    github_want()
}

/// 설정에 보여 줄 Jira: 이은 계정과 상태 고르기
#[derive(Serialize, Clone, Debug)]
pub struct JiraLink {
    pub account: Option<jira::Account>,
    pub pick: Option<Pick>,
}

pub fn jira_get() -> JiraLink {
    look(|s| JiraLink { account: s.jira.clone(), pick: s.picks.iter().find(|p| p.source() == Source::Jira).cloned() })
}

pub fn jira_link(site: &str, email: &str, token: &str) -> Result<JiraLink, String> {
    let (account, pick) = jira::link(site, email, token)?;
    let id = pick.id.clone();
    edit(|s| {
        s.picks.retain(|p| p.source() != Source::Jira || p.id == pick.id);
        s.jira = Some(account);
        s.put(pick);
    });
    now(|n| n.problems.remove(&Source::Jira));
    changed();
    ask(Job::Sync(Some(id)));
    Ok(jira_get())
}

pub fn jira_forget() -> JiraLink {
    if let Some(a) = look(|s| s.jira.clone()) {
        jira::drop_token(&a);
    }
    edit(|s| {
        s.jira = None;
        s.picks.retain(|p| p.source() != Source::Jira);
    });
    now(|n| n.problems.remove(&Source::Jira));
    changed();
    jira_get()
}

/// 설정에 보여 줄 노션: 준비 점검과 이은 표 · 칸반들
#[derive(Serialize, Clone, Debug)]
pub struct Link {
    pub checks: Vec<Check>,
    /// 마지막으로 크롬을 써 본 시각
    pub at: Option<i64>,
    pub tables: Vec<Table>,
    /// 표마다 하나 (같은 차례)
    pub picks: Vec<Pick>,
}

pub fn link() -> Link {
    let (tried, tables, picks) = look(|s| {
        let both: Vec<(Table, Pick)> = s.tables.iter().filter_map(|t| Some((t.clone(), s.pick(&t.id)?.clone()))).collect();
        let (t, p) = both.into_iter().unzip();
        (s.tried.clone(), t, p)
    });
    Link { checks: notion::checks(tried.as_ref()), at: tried.map(|t| t.at), tables, picks }
}

/// 준비 점검: 앞의 것이 다 됐으면 크롬으로 노션을 한 번 열어 본다
pub fn link_check() -> Link {
    let first = link();
    let stuck = first.checks.iter().any(|c| c.ok == Some(false) && (c.key == notion::At::Claude || c.say.as_deref().is_some_and(|s| s.contains("설치"))));
    if stuck {
        return first;
    }
    let url = first.tables.first().map(|t| t.url.clone());
    let r = notion::probe(url.as_deref());
    note_try(&r, url.is_some());
    link()
}

/// 업무 표나 칸반의 주소를 넣었다: 담당자들과 상태를 읽어 둔다. 내 이름을 고르면 켜진다. 이미 이은 데이터베이스면 보기만 바꾼 것이다
pub fn link_table(url: &str) -> Result<Link, String> {
    let got = notion::table(url);
    if notion::address(url).is_some() {
        note_try(&got.as_ref().map(|_| ()).map_err(Clone::clone), true);
    }
    let t = got.map_err(|e| e.say)?;
    edit(|s| {
        let old = s.pick(&t.id).cloned();
        let mut p = notion::first_pick(&t);
        p.who = old.as_ref().map(|o| o.who.clone()).filter(|w| t.people.contains(w)).unwrap_or_default();
        // 다른 표에서 고른 이름이 여기에도 있으면 나다
        if p.who.is_empty() {
            p.who = s.picks.iter().filter(|o| o.source() == Source::Notion).map(|o| o.who.clone()).find(|w| t.people.contains(w)).unwrap_or_default();
        }
        p.on = !p.who.is_empty();
        s.put(p);
        match s.tables.iter_mut().find(|o| o.id == t.id) {
            Some(o) => *o = t.clone(),
            None => s.tables.push(t.clone()),
        }
    });
    changed();
    if look(|s| s.pick(&t.id).is_some_and(|p| p.on)) {
        ask(Job::Sync(Some(t.id)));
    }
    Ok(link())
}

pub fn link_forget(id: &str) -> Link {
    edit(|s| {
        s.picks.retain(|p| p.id != id);
        s.tables.retain(|t| t.id != id);
    });
    now(|n| n.problems.remove(&Source::Notion));
    changed();
    link()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notion::{Opt, StateProp};

    fn pick() -> Pick {
        let o = |n: &str, phase| Opt { name: n.into(), phase };
        Pick {
            id: "db".into(),
            on: true,
            state: Some(StateProp {
                name: "상태".into(),
                kind: "status".into(),
                options: vec![o("시작 전", Phase::Todo), o("작업 중", Phase::Doing), o("작업 완료", Phase::Done), o("배포 완료", Phase::Done)],
            }),
            doing: Some("작업 중".into()),
            dev: Some("작업 완료".into()),
            done: Some("배포 완료".into()),
            ..Pick::default()
        }
    }

    fn todo(id: &str) -> Todo {
        Todo { id: id.into(), list: "db".into(), title: id.into(), ..Todo::default() }
    }

    #[test]
    fn new_means_never_seen_before() {
        let (mut s, p) = (Store::default(), pick());
        // 처음 이을 때: 있던 일을 전부 NEW로 하지 않는다
        merge(&mut s, &p, vec![todo("a"), todo("b")], now_ms());
        assert!(s.recs["a"].seen && s.recs["b"].seen);
        merge(&mut s, &p, vec![todo("a"), todo("c")], now_ms() + 1);
        assert!(!s.recs["c"].seen);
        assert!(s.recs["b"].gone_at.is_some() && s.recs["a"].gone_at.is_none());
    }

    #[test]
    fn a_slow_read_does_not_undo_our_change() {
        let (mut s, p) = (Store::default(), pick());
        let t = |state: &str, phase| Todo { state: Some(state.into()), phase, ..todo("a") };
        merge(&mut s, &p, vec![t("시작 전", Phase::Todo)], now_ms());
        let began = now_ms();
        let r = s.recs.get_mut("a").unwrap();
        (r.todo.state, r.todo.phase, r.changed_at) = (Some("배포 완료".into()), Phase::Done, began + 5);
        r.checked = Some(Checked { at: began + 5, from: Some("시작 전".into()) });
        merge(&mut s, &p, vec![t("시작 전", Phase::Todo)], began);
        assert_eq!(s.recs["a"].todo.state.as_deref(), Some("배포 완료"));
        assert!(s.recs["a"].checked.is_some());
        // 나중에 노션에서 다시 열면 체크가 풀린다
        merge(&mut s, &p, vec![t("작업 중", Phase::Doing)], began + 10);
        assert!(s.recs["a"].checked.is_none());
        assert_eq!(s.recs["a"].todo.phase, Phase::Doing);
    }

    #[test]
    fn a_reused_seat_is_not_our_agent() {
        let run = Run { pane: "k9".into(), session: Some("a".into()), cwd: "/web".into(), ..Run::default() };
        let seat = |pane: &str, session: &str, cwd: &str| Seat { pane: pane.into(), status: "idle".into(), session: Some(session.into()), cwd: cwd.into() };
        assert!(same_run(&run, &seat("k9", "a", "/web/.worktrees/x")));
        assert!(same_run(&run, &seat("k9", "after-clear", "/web")));
        assert!(!same_run(&run, &seat("k9", "b", "/server")));
        assert!(!same_run(&run, &seat("k8", "a", "/web")));
    }

    #[test]
    fn landing_on_dev_is_not_done() {
        let p = pick();
        assert_eq!(p.phase(Some("작업 완료")), Phase::Doing);
        assert_eq!(p.phase(Some("배포 완료")), Phase::Done);
        assert_eq!(p.phase(None), Phase::Todo);
    }

    #[test]
    fn the_prompt_keeps_production_for_the_user() {
        let need = |t: &str| crate::todo_brief::Need { text: t.into(), from: "body".into() };
        let r = Rec {
            todo: Todo { key: Some("TASK-7".into()), title: "문구".into(), url: "https://n/7".into(), source: "notion".into(), id: "notion:p7".into(), ..Todo::default() },
            brief: Some(Brief { summary: "안내가 안 보인다".into(), requirements: vec![need("세 줄 이하로"), need("링크를 위로")], ..Brief::default() }),
            raw: Some(Raw { body: "완료 화면이 안 보여요\n[첨부 1]\n".into(), files: vec!["/m/1.jpg".into()], ..Raw::default() }),
            ..Rec::default()
        };
        let t = write_prompt(&r);
        assert!(t.contains("1. 세 줄 이하로\n2. 링크를 위로") && t.contains("- 첨부 1: /m/1.jpg") && !t.contains("완료 화면이"), "{t}");
        assert!(t.contains("운영에는 올리지 마세요") && t.contains("(TASK-7)"), "{t}");
        // 정리를 안 했으면 원문 그대로, 원문도 없으면 없다고
        let t = write_prompt(&Rec { brief: None, ..r.clone() });
        assert!(t.contains("완료 화면이 안 보여요\n[첨부 1]") && t.contains("/m/1.jpg"), "{t}");
        assert!(write_prompt(&Rec { brief: None, raw: None, ..r }).contains("먼저 물어봐 주세요"));
    }

    #[test]
    fn a_review_is_only_read() {
        let r = Rec { todo: Todo { list: github::REVIEWS.into(), source: "github".into(), key: Some("web#3".into()), title: "고침".into(), ..Todo::default() }, raw: Some(Raw::default()), ..Rec::default() };
        let t = write_prompt(&r);
        assert!(t.contains("PR 리뷰를 도와주세요") && t.contains("댓글도 올리지 마세요") && !t.contains("개발계") && !t.contains("커밋"), "{t}");
        let t = write_prompt(&Rec { todo: Todo { list: github::ISSUES.into(), ..r.todo.clone() }, ..r });
        assert!(t.contains("[web#3] 고침") && t.contains("끝에 (#3)를"), "{t}");
    }

    #[test]
    fn a_table_linked_before_is_kept() {
        let old = r#"{"notion":[{"id":"chrome:a","on":true,"who":"규"}],"table":{"id":"chrome:a","name":"표","url":"u","people":["규"],"states":[],"dates":[]}}"#;
        let mut s: Store = serde_json::from_str(old).unwrap();
        s.tables.extend(s.table.take());
        assert_eq!((s.picks[0].who.as_str(), s.tables[0].name.as_str(), s.tables[0].board, s.auto_read), ("규", "표", false, true));
        let again: Store = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!((again.picks.len(), again.tables.len()), (1, 1));
        // 둘째를 더해도 첫째는 그대로
        s.put(Pick { id: "github:issues".into(), ..Pick::default() });
        s.put(Pick { id: "chrome:a".into(), who: "나".into(), ..Pick::default() });
        assert_eq!(s.picks.iter().map(|p| (p.source(), p.who.as_str())).collect::<Vec<_>>(), [(Source::Notion, "나"), (Source::Github, "")]);
    }

    #[test]
    fn search_that_lags_does_not_undo_a_close() {
        let mut s = Store::default();
        let p = github::picks(&github::Want { issues: true, close: true, ..Default::default() })[0].clone();
        let t = |phase| Todo { list: p.id.clone(), phase, state: Some("열림".into()), ..todo("github:a/b#1") };
        merge(&mut s, &p, vec![t(Phase::Todo)], now_ms());
        let r = s.recs.get_mut("github:a/b#1").unwrap();
        (r.todo.phase, r.changed_at, r.checked) = (Phase::Done, now_ms(), Some(Checked { at: now_ms(), from: None }));
        merge(&mut s, &p, vec![t(Phase::Todo)], now_ms() + 1000);
        assert!(s.recs["github:a/b#1"].checked.is_some());
        merge(&mut s, &p, vec![t(Phase::Todo)], now_ms() + LATE + 1000);
        assert!(s.recs["github:a/b#1"].checked.is_none(), "GitHub에서 다시 열었다");
    }

    #[test]
    fn reads_again_only_when_the_task_changed() {
        let mut r = Rec { todo: Todo { edited: "1|문구".into(), ..Todo::default() }, ..Rec::default() };
        assert!(stale(&r));
        (r.raw, r.raw_edited) = (Some(Raw::default()), "1|문구".into());
        assert!(!stale(&r));
        r.todo.edited = "2|문구".into();
        assert!(stale(&r));
    }

    #[test]
    fn one_read_answers_every_click() {
        let mut jobs = vec![Job::Read("a".into(), true), Job::Read("b".into(), true), Job::Brief("a".into()), Job::Read("a".into(), false)];
        assert!(drop_reads(&mut jobs, "a"));
        assert!(matches!(&jobs[..], [Job::Read(b, true), Job::Brief(a)] if b == "b" && a == "a"));
        assert!(!drop_reads(&mut jobs, "a"));
    }

    /// 예전에는 얼굴 글자 · 답글 수가 댓글에 섞였다
    #[test]
    fn comments_read_the_old_way_are_read_again() {
        let said = |who: &str| notion::Said { who: who.into(), text: "규\n".into(), ..Default::default() };
        let rec = |id: &str, talks: u32, who: &str| {
            let edited = format!("{talks}|문구");
            Rec { todo: Todo { id: id.into(), edited: edited.clone(), ..Todo::default() }, raw: Some(Raw { comments: vec![said(who)], ..Raw::default() }), raw_edited: edited, ..Rec::default() }
        };
        let mut r = rec("notion:a", 1, "가람");
        drop_ghost(&mut r);
        assert!(stale(&r) && r.raw.as_ref().unwrap().comments.len() == 1);
        r.raw.as_mut().unwrap().read = READ;
        assert!(!stale(&r));
        assert!(!stale(&rec("github:a/b#1", 1, "garam")));
        // 댓글이 없는데 생긴 것은 지우기만 한다
        let mut ghost = rec("notion:b", 0, "");
        drop_ghost(&mut ghost);
        assert!(!stale(&ghost) && ghost.raw.unwrap().comments.is_empty());
    }

    #[test]
    fn what_the_page_says_stays_when_the_table_is_read_again() {
        let mut s = Store::default();
        let p = pick();
        merge(&mut s, &p, vec![Todo { due: Some("2026-12-25".into()), ..todo("a") }], now_ms());
        let r = s.recs.get_mut("a").unwrap();
        (r.due, r.todo.created, r.todo.facts) = (Some("2026-12-24".into()), "2026-12-18".into(), vec![("담당".into(), "규".into())]);
        merge(&mut s, &p, vec![Todo { due: Some("2026-12-25".into()), facts: vec![("Tags".into(), "Bug".into())], ..todo("a") }, todo("b")], now_ms() + 1);
        let t = &s.recs["a"].todo;
        assert_eq!((t.due.as_deref(), t.created.as_str(), t.facts.len()), (Some("2026-12-24"), "2026-12-18", 2));
    }

    #[test]
    fn a_board_column_does_not_hide_the_real_state() {
        let mut s = Store::default();
        let o = |n: &str, phase| notion::Opt { name: n.into(), phase };
        let state = notion::StateProp { name: "상태".into(), kind: "status".into(), options: vec![o("시작 전", Phase::Todo), o("리뷰 중", Phase::Doing), o("배포함", Phase::Done)] };
        let p = Pick { state: Some(state), ..pick() };
        let card = |v: Option<&str>, phase| Todo { state: v.map(Into::into), phase, ..todo("a") };
        merge(&mut s, &p, vec![card(Some("진행 중"), Phase::Doing)], now_ms());
        // 업무 페이지를 읽어 진짜 이름을 알았다
        s.recs.get_mut("a").unwrap().todo.state = Some("리뷰 중".into());
        let mut again = |c| {
            merge(&mut s, &p, vec![c], now_ms() + 1);
            (s.recs["a"].todo.state.clone().unwrap(), s.recs["a"].todo.phase)
        };
        assert_eq!(again(card(Some("진행 중"), Phase::Doing)), ("리뷰 중".into(), Phase::Doing));
        assert_eq!(again(card(None, Phase::Todo)), ("리뷰 중".into(), Phase::Doing));
        // 다른 칸으로 옮겼으면 옮긴 대로
        assert_eq!(again(card(Some("할 일"), Phase::Todo)), ("할 일".into(), Phase::Todo));
        assert_eq!(again(card(Some("배포함"), Phase::Done)), ("배포함".into(), Phase::Done));
    }

    /// 크롬으로 진짜 노션을 앱과 같은 길로 (읽기만): 표 잇기 → 이름 고르기 → 불러오기 → 하나 정리.
    /// `GGL_TODO_DIR=<시험 폴더> GGL_NOTION_URL=… GGL_NOTION_WHO=… GGL_NOTION_ONE=TASK-1 cargo test works_through_chrome -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn works_through_chrome() {
        let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k}"));
        let _ = std::fs::remove_dir_all(env("GGL_TODO_DIR"));
        std::fs::create_dir_all(env("GGL_TODO_DIR")).unwrap();
        let c = link_table(&env("GGL_NOTION_URL")).unwrap();
        println!("점검 {:?}", c.checks);
        let p = c.picks[0].clone();
        println!("표 {} (칸반 {}) · 마감 {:?} · {:?} → {:?} → {:?}", p.name, c.tables[0].board, p.due, p.doing, p.dev, p.done);
        assert!(!p.on, "이름을 고르기 전에는 꺼져 있다");
        save_pick(Pick { who: env("GGL_NOTION_WHO"), on: true, ..p }, false);
        sync(None);
        let v = view();
        println!("{}개 · {:?} · 읽은 시각 {:?} · NEW {}", v.todos.len(), v.problems, v.synced_at.is_some(), v.todos.iter().filter(|t| t.is_new).count());
        let one = v.todos.iter().find(|t| t.todo.key.as_deref() == Some(&env("GGL_NOTION_ONE")) || t.todo.title == env("GGL_NOTION_ONE")).unwrap().todo.clone();
        println!("마감 {:?}", v.todos.iter().map(|t| t.todo.due.clone()).collect::<BTreeSet<_>>());
        // 없는 상태: 메뉴까지 열어 보고 아무것도 안 고른다
        println!("없는 상태 → {:?}", put_state(&one.id, "없는 상태 (시험)"));
        set_roots(vec!["/x/Sun-Onboarding".into(), "/x/freezz-web-client".into(), "/x/mobility-core-service".into()]);
        read_one(&one.id, true);
        brief(&one.id);
        let t = view().todos.into_iter().find(|t| t.todo.id == one.id).unwrap();
        println!("{} {:?} · 저장소 {:?} · 상태 {:?}\n{}", t.brief_state, t.brief_problem, t.project, t.todo.state, prompt(&one.id).unwrap());
        println!("{:#?}", t.brief);
    }

    /// 글과 댓글이 첨부보다 먼저 오는지, 읽는 동안 또 눌러도 한 번만 읽는지 진짜 노션으로 (읽기만).
    /// `GGL_TODO_DIR=<앱의 todos.json을 복사해 둔 시험 폴더> GGL_NOTION_ONE=<첨부가 있는 업무의 id> cargo test text_comes_before -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn text_comes_before_the_shots() {
        static SEEN: Mutex<Vec<(&str, usize, usize)>> = Mutex::new(Vec::new());
        let id = std::env::var("GGL_NOTION_ONE").unwrap();
        edit(|s| s.recs.get_mut(&id).unwrap().raw = None);
        let (t0, one) = (std::time::Instant::now(), id.clone());
        start(
            Box::new(move || {
                let t = view().todos.into_iter().find(|t| t.todo.id == one).unwrap();
                let at = (t.raw_state, t.raw.as_ref().map_or(0, |r| r.comments.len()), t.raw.as_ref().map_or(0, |r| r.files.len()));
                let mut seen = SEEN.lock().unwrap();
                if seen.last() != Some(&at) {
                    println!("{:?} {at:?}", t0.elapsed());
                    seen.push(at);
                }
            }),
            Box::new(|_| {}),
        );
        for wait in [6, 6, 0] {
            open(&id);
            std::thread::sleep(Duration::from_secs(wait));
        }
        let busy = || now(|n| !n.reading.is_empty());
        while busy() {
            std::thread::sleep(Duration::from_millis(200));
        }
        // 뒤에 남은 읽기가 있으면 곧 다시 시작한다
        std::thread::sleep(Duration::from_secs(3));
        assert!(!busy(), "한 번 더 읽는다");
        let states: Vec<&str> = SEEN.lock().unwrap().iter().map(|s| s.0).collect();
        assert_eq!(states, ["reading", "shots", "ready"]);
    }

    /// 보내기 → 개발계 → 완료 체크에 따라 상태가 바뀌는지, 진짜 저장소로 (노션은 열지 않는다)
    #[test]
    fn states_follow_the_work() {
        let dir = std::env::temp_dir().join(format!("skein-todo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 이 시험만 저장소(todos.json · 일 장부 규칙)를 쓴다
        std::env::set_var("GGL_TODO_DIR", &dir);
        std::env::set_var("GGL_LEDGER_DIR", &dir);
        let (up, repo) = (dir.join("up.git"), dir.join("web"));
        let sh = |cmd: &str| assert!(std::process::Command::new("/bin/bash").args(["-ec", cmd]).current_dir(&dir).status().unwrap().success(), "{cmd}");
        sh(&format!(
            "git init -q --bare -b develop {0}; git clone -q {0} {1} 2>/dev/null; cd {1}; git config user.email t@t; git config user.name t; git checkout -q -b develop; git commit -q --allow-empty -m 'chore: 예전 (TASK-7)'; git push -q origin develop",
            up.display(), repo.display()
        ));
        let root = std::fs::canonicalize(&repo).unwrap().to_string_lossy().into_owned();
        crate::ledger::save(vec![crate::ledger::RepoConfig {
            key: "t/web".into(),
            root,
            on: true,
            dev: crate::ledger::Target::Branch { name: "develop".into() },
            prod: Default::default(),
            android: Default::default(),
            more_tags: vec![],
        }])
        .unwrap();
        let one = Todo { key: Some("TASK-7".into()), state: Some("시작 전".into()), ..todo("a") };
        edit(|s| {
            s.picks = vec![pick()];
            merge(s, &pick(), vec![one], now_ms());
        });
        let get = || view().todos.into_iter().next().unwrap();
        let state = || get().todo.state.unwrap();

        // 붙이기만 했을 때는 그대로, 일하기 시작하면 바뀐다
        started("a", "k9".into(), repo.to_string_lossy().into());
        let seat = |status: &str, session: Option<&str>| Seat { pane: "k9".into(), status: status.into(), session: session.map(Into::into), cwd: repo.to_string_lossy().into() };
        on_office(&[seat("idle", None)]);
        settle();
        assert_eq!(state(), "시작 전");
        on_office(&[seat("working", Some("s1"))]);
        settle();
        assert_eq!((state().as_str(), get().run.unwrap().session.as_deref()), ("작업 중", Some("s1")));

        // 예전 커밋(같은 번호)에는 안 속고, 새 커밋이 개발계에 들어가면 바뀐다
        settle();
        assert_eq!(state(), "작업 중");
        std::thread::sleep(Duration::from_millis(1200));
        sh(&format!("cd {}; git commit -q --allow-empty -m 'feat: 문구 (TASK-7)'; git push -q origin develop", repo.display()));
        settle();
        assert_eq!(state(), "작업 완료");
        // 다시 고치라고 되돌리면 같은 커밋으로 또 올리지 않는다
        choose_state("a", "작업 중").unwrap();
        settle();
        assert_eq!(state(), "작업 중");

        // 완료는 체크할 때만. 풀면 되돌아간다
        check("a", true).unwrap();
        assert_eq!((state().as_str(), get().checked_at.is_some()), ("배포 완료", true));
        check("a", false).unwrap();
        assert_eq!((state().as_str(), get().checked_at.is_some()), ("작업 중", false));
        check("a", true).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        edit(|s| merge(s, &pick(), vec![], now_ms()));
        assert!(get().checked_at.is_some(), "노션 목록에서 빠져도 오늘 끝낸 일로 남는다");
        link_forget("db");
        assert!(!view().on && view().todos.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
