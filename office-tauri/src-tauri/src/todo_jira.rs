//! 할 일 ← Jira (2026-12-24). 사용자가 만든 API 토큰으로 `<회사>.atlassian.net`의 REST v3을 curl로 부른다.
//! - 토큰은 키체인에만 둔다 (`security`). 명령 줄에 안 보이게 curl에는 설정(`-K -`)으로, security에는 표준 입력으로 준다.
//! - 상태마다 Jira가 할 일 · 하는 중 · 끝을 알려 준다(statusCategory). 바꿀 때는 지금 상태에서 갈 수 있는 길(transition)로만 된다.
//! - 읽기는 공개된 Jira(hibernate · ecosystem.atlassian.net)로 시험했다 (`GGL_JIRA_JQL`, 토큰 없이).

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::notion::{Material, Opt, Pick, Said, StateProp, Table};
use crate::todo::{Phase, Todo};
use crate::todo_brief::run;
use crate::todo_text::{self as text, quote};

const SERVICE: &str = "com.neatkyu.skein.jira";
const FIELDS: &str = "summary,status,priority,duedate,created,updated,project,issuetype,labels,parent,comment";
const BAD_LOGIN: &str = "Jira에 로그인하지 못했어요. 이메일과 토큰을 확인해 주세요";

/// 이은 계정 (토큰은 키체인에)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Account {
    /// `회사.atlassian.net`
    pub site: String,
    pub email: String,
    /// Jira에 보이는 내 이름
    pub name: String,
}

/// 붙여 넣은 주소(아무 Jira 화면이나) → `회사.atlassian.net`
pub fn site(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_start_matches("https://").trim_start_matches("http://");
    let host = raw.split(['/', '?', '#']).next()?.to_lowercase();
    let host = if host.contains('.') { host } else { format!("{host}.atlassian.net") };
    let name = host.strip_suffix(".atlassian.net")?;
    (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some(host)
}

// ───────────────────────── 키체인 ─────────────────────────

fn slot(a: &Account) -> String {
    format!("{} {}", a.site, a.email)
}

fn save_token(a: &Account, token: &str) -> Result<(), String> {
    let line = format!("add-generic-password -U -s {SERVICE} -a {} -w {}\n", quote(&slot(a)), quote(token));
    let mut c = Command::new("/usr/bin/security");
    c.arg("-i");
    let ok = matches!(run(&mut c, Some(line.into_bytes()), Duration::from_secs(20)), Ok((true, _, _)));
    // security -i는 안 돼도 0으로 끝난다: 다시 읽어 본다
    if ok && load_token(a).as_deref() == Some(token) { Ok(()) } else { Err("키체인에 토큰을 두지 못했어요".into()) }
}

fn load_token(a: &Account) -> Option<String> {
    let mut c = Command::new("/usr/bin/security");
    c.args(["find-generic-password", "-s", SERVICE, "-a", &slot(a), "-w"]);
    run(&mut c, None, Duration::from_secs(20)).ok().filter(|r| r.0).map(|r| r.1.trim().to_string()).filter(|t| !t.is_empty())
}

pub fn drop_token(a: &Account) {
    let mut c = Command::new("/usr/bin/security");
    c.args(["delete-generic-password", "-s", SERVICE, "-a", &slot(a)]);
    let _ = run(&mut c, None, Duration::from_secs(20));
}

// ───────────────────────── 부르기 ─────────────────────────

/// 이은 Jira 하나. 토큰이 비면 로그인 없이 (공개 Jira로 시험할 때)
pub struct Jira {
    site: String,
    login: Option<String>,
}

impl Jira {
    fn new(a: &Account, token: &str) -> Jira {
        Jira { site: a.site.clone(), login: Some(format!("{}:{token}", a.email)) }
    }

    pub fn open(a: &Account) -> Result<Jira, String> {
        load_token(a).map(|t| Jira::new(a, &t)).ok_or_else(|| "설정에서 Jira를 다시 이어 주세요 (토큰이 없어요)".into())
    }

    /// curl 설정: 로그인과 주소
    fn config(&self, url: &str) -> String {
        let user = self.login.as_ref().map(|l| format!("user = {}\n", quote(l))).unwrap_or_default();
        format!("{user}url = {}\n", quote(url))
    }

    fn call(&self, path: &str, args: &[(&str, &str)], body: Option<Value>) -> Result<Value, String> {
        let mut conf = self.config(&format!("https://{}/rest/api/3/{path}", self.site));
        conf.push_str("header = \"Accept: application/json\"\n");
        match body {
            Some(b) => conf.push_str(&format!("header = \"Content-Type: application/json\"\ndata-raw = {}\n", quote(&b.to_string()))),
            None => {
                conf.push_str("get\n");
                args.iter().for_each(|(k, v)| conf.push_str(&format!("data-urlencode = {}\n", quote(&format!("{k}={v}")))));
            }
        }
        let mut c = Command::new("/usr/bin/curl");
        c.args(["-sS", "--proto", "=https", "--max-time", "30", "-w", "\n%{http_code}", "-K", "-"]);
        let (ok, out, _) = run(&mut c, Some(conf.into_bytes()), Duration::from_secs(35))?;
        if !ok {
            return Err("Jira에 닿지 못했어요. 주소와 네트워크를 확인해 주세요".into());
        }
        let (text, code) = out.rsplit_once('\n').unwrap_or(("", &out));
        let v: Value = serde_json::from_str(text).unwrap_or_default();
        match code.trim() {
            "200" | "201" | "204" => Ok(v),
            "401" => Err(BAD_LOGIN.into()),
            "403" => Err("Jira에서 이 일을 할 권한이 없어요".into()),
            "404" => Err("Jira에서 찾지 못했어요".into()),
            "429" => Err("Jira가 잠깐 쉬라고 해요. 조금 뒤에 다시 해 주세요".into()),
            n => {
                let why = v["errorMessages"][0].as_str().map(str::to_string).or_else(|| v["errors"].as_object()?.values().next()?.as_str().map(Into::into));
                Err(format!("Jira에서 안 됐어요: {}", why.unwrap_or_else(|| n.into())))
            }
        }
    }

    fn search(&self, jql: &str, fields: &str, max: usize) -> Result<Vec<Value>, String> {
        let (mut out, mut next) = (Vec::new(), String::new());
        loop {
            let mut args = vec![("jql", jql), ("fields", fields), ("maxResults", "100")];
            if !next.is_empty() {
                args.push(("nextPageToken", &next));
            }
            let mut v = self.call("search/jql", &args, None)?;
            let got = v["issues"].as_array_mut().map(std::mem::take).unwrap_or_default();
            let token = v["nextPageToken"].as_str().unwrap_or_default().to_string();
            let more = !got.is_empty() && !token.is_empty() && token != next && v["isLast"] != true;
            out.extend(got);
            if !more || out.len() >= max {
                return Ok(out);
            }
            next = token;
        }
    }

    /// 내 업무가 있는 프로젝트들의 상태
    fn states(&self, jql: &str) -> Result<Vec<Opt>, String> {
        let mut keys: Vec<String> = Vec::new();
        for i in self.search(jql, "project", 100)? {
            let k = i["fields"]["project"]["key"].as_str().unwrap_or_default().to_string();
            if !k.is_empty() && !keys.contains(&k) && keys.len() < 6 {
                keys.push(k);
            }
        }
        let mut out: Vec<Opt> = Vec::new();
        for k in keys {
            let v = self.call(&format!("project/{k}/statuses"), &[], None)?;
            for s in v.as_array().into_iter().flatten().flat_map(|t| t["statuses"].as_array().into_iter().flatten()) {
                let name = s["name"].as_str().unwrap_or_default();
                if !name.is_empty() && !out.iter().any(|o| o.name == name) {
                    out.push(Opt { name: name.into(), phase: phase(s) });
                }
            }
        }
        out.sort_by_key(|o| o.phase as u8);
        Ok(out)
    }

    fn todos(&self, jql: &str, pick: &Pick) -> Result<Vec<Todo>, String> {
        Ok(self.search(jql, FIELDS, 1000)?.iter().filter_map(|i| todo(i, &self.site, pick)).collect())
    }

    fn page(&self, key: &str, dir: &Path) -> Result<Material, String> {
        let v = self.call(&format!("issue/{key}"), &[("fields", "description,attachment,comment")], None)?;
        let f = &v["fields"];
        let mut talks: Vec<Value> = f["comment"]["comments"].as_array().cloned().unwrap_or_default();
        if f["comment"]["total"].as_u64().unwrap_or(0) > talks.len() as u64 {
            let all = self.call(&format!("issue/{key}/comment"), &[("maxResults", "100"), ("orderBy", "-created")], None)?;
            talks = all["comments"].as_array().cloned().unwrap_or(talks);
        }
        talks.sort_by_key(|c| text::seconds(c["created"].as_str().unwrap_or_default()));

        let files: Vec<&Value> = f["attachment"].as_array().into_iter().flatten().collect();
        let name = |a: &Value| a["filename"].as_str().unwrap_or("첨부").to_string();
        let (mut shots, rest): (Vec<&Value>, Vec<&Value>) = files.into_iter().partition(|a| a["mimeType"].as_str().is_some_and(|m| m.starts_with("image/") && !m.contains("svg")));
        shots.sort_by_key(|a| text::seconds(a["created"].as_str().unwrap_or_default()));
        let gets: Vec<String> = shots.iter().map(|a| {
            let own = a["content"].as_str().filter(|u| u.starts_with(&format!("https://{}/", self.site)));
            own.map(|u| self.config(u)).unwrap_or_default()
        }).collect();
        let mut got = text::download(&gets, dir);

        let mut m = Material { unseen: rest.iter().map(|a| name(a)).collect(), ..Material::default() };
        // 글 속의 그림은 미디어 번호만 있다: 받을 때 옮겨 간 주소에 그 번호가 들어 있다 (이름이 적혀 있으면 이름으로도)
        let mut order: Vec<(usize, &'static str)> = Vec::new();
        let mut put = |doc: &Value, place: &'static str| {
            text::adf(doc, &mut |n| {
                let (id, alt) = (n["attrs"]["id"].as_str().unwrap_or("?"), n["attrs"]["alt"].as_str());
                let i = got.iter().position(|g| g.as_ref().is_some_and(|g| g.1.contains(&format!("/{id}/")))).or_else(|| shots.iter().position(|a| alt == Some(&name(a))))?;
                Some(order.iter().position(|o| o.0 == i).unwrap_or_else(|| {
                    order.push((i, place));
                    order.len() - 1
                }) + 1)
            })
        };
        m.body = put(&f["description"], "body");
        for c in &talks {
            let text = put(&c["body"], "comment");
            m.comments.push(Said { who: c["author"]["displayName"].as_str().unwrap_or_default().into(), at: text::said_at(c["created"].as_str().unwrap_or_default()), text, reply: false });
        }
        // 글에 안 나온 그림은 본문 끝에
        for i in 0..shots.len() {
            if !order.iter().any(|o| o.0 == i) {
                order.push((i, "body"));
                m.body.push_str(&format!("{}\n", text::mark(order.len())));
            }
        }
        m.media = order.into_iter().map(|(i, from)| text::picture(name(shots[i]), from, got[i].take())).collect();
        Ok(m)
    }

    fn set_state(&self, key: &str, to: &str) -> Result<(), String> {
        let v = self.call(&format!("issue/{key}/transitions"), &[], None)?;
        let way = v["transitions"].as_array().into_iter().flatten().find(|t| t["to"]["name"] == to).and_then(|t| t["id"].as_str());
        let way = way.ok_or_else(|| format!("지금 상태에서 「{to}」로 바로 바꿀 수 없어요. Jira에서 바꿔 주세요"))?;
        self.call(&format!("issue/{key}/transitions"), &[], Some(json!({ "transition": { "id": way } })))?;
        let now = self.call(&format!("issue/{key}"), &[("fields", "status")], None)?;
        if now["fields"]["status"]["name"] == to { Ok(()) } else { Err("Jira에서 상태가 바뀌지 않았어요".into()) }
    }
}

fn phase(status: &Value) -> Phase {
    match status["statusCategory"]["key"].as_str() {
        Some("done") => Phase::Done,
        Some("indeterminate") => Phase::Doing,
        _ => Phase::Todo,
    }
}

fn todo(i: &Value, site: &str, pick: &Pick) -> Option<Todo> {
    let (key, f) = (i["key"].as_str()?, &i["fields"]);
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let state = f["status"]["name"].as_str().map(str::to_string);
    // 고른 표의 상태에 없으면 Jira가 알려 준 묶음으로
    let known = pick.state.as_ref().is_some_and(|p| p.options.iter().any(|o| Some(&o.name) == state.as_ref()));
    let labels: Vec<&str> = f["labels"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut facts: Vec<(String, String)> = Vec::new();
    for (k, v) in [("우선순위", s(&f["priority"]["name"])), ("프로젝트", s(&f["project"]["name"])), ("종류", s(&f["issuetype"]["name"])), ("상위 업무", s(&f["parent"]["fields"]["summary"])), ("라벨", labels.join(", "))] {
        if !v.is_empty() {
            facts.push((k.into(), v));
        }
    }
    Some(Todo {
        id: format!("jira:{key}"),
        source: "jira".into(),
        list: pick.id.clone(),
        key: Some(key.into()),
        title: s(&f["summary"]),
        url: format!("https://{site}/browse/{key}"),
        phase: if known { pick.phase(state.as_deref()) } else { phase(&f["status"]) },
        state,
        due: f["duedate"].as_str().map(Into::into),
        created: s(&f["created"]),
        edited: format!("{}|{}", f["comment"]["total"].as_u64().unwrap_or(0), s(&f["updated"])),
        facts,
    })
}

fn key(id: &str) -> Result<&str, String> {
    let k = id.strip_prefix("jira:").filter(|k| k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    k.ok_or_else(|| "없어진 할 일이에요".into())
}

/// 이메일과 토큰으로 이어 본다: 내 이름, 내 업무가 있는 프로젝트의 상태들
pub fn link(site_raw: &str, email: &str, token: &str) -> Result<(Account, Pick), String> {
    let site = site(site_raw).ok_or("회사이름.atlassian.net 주소를 넣어 주세요")?;
    let (email, token) = (email.trim(), token.trim());
    if !email.contains('@') || email.contains([':', ' ']) {
        return Err("Jira에 로그인할 때 쓰는 이메일을 넣어 주세요".into());
    }
    if token.is_empty() || !token.is_ascii() || token.contains([' ', '"', '\\']) {
        return Err("Atlassian에서 만든 API 토큰을 붙여 넣어 주세요".into());
    }
    let mut a = Account { site, email: email.into(), name: String::new() };
    let j = Jira::new(&a, token);
    a.name = j.call("myself", &[], None)?["displayName"].as_str().unwrap_or(email).into();
    let options = j.states("assignee = currentUser() ORDER BY updated DESC")?;
    save_token(&a, token)?;
    Ok((a.clone(), first_pick(&a, options)))
}

fn first_pick(a: &Account, options: Vec<Opt>) -> Pick {
    let states = if options.is_empty() { vec![] } else { vec![StateProp { name: "상태".into(), kind: "status".into(), options }] };
    let t = Table { id: format!("jira:{}", a.site), name: a.site.clone(), url: format!("https://{}", a.site), people: vec![], states, dates: vec![], board: false };
    Pick { on: true, who: a.name.clone(), ..crate::notion::first_pick(&t) }
}

/// 안 끝난 내 업무. 끝 묶음에 있어도 「개발계」로 고른 상태는 아직 하는 중이라 같이 읽는다
fn jql(pick: &Pick) -> String {
    let dev = pick.dev.as_ref().filter(|d| pick.phase(Some(d)) != Phase::Done).map(|d| format!(" OR status = {}", quote(d))).unwrap_or_default();
    format!("assignee = currentUser() AND (statusCategory != Done{dev}) ORDER BY updated DESC")
}

pub fn todos(a: &Account, pick: &Pick) -> Result<Vec<Todo>, String> {
    Jira::open(a)?.todos(&jql(pick), pick)
}

pub fn page(a: &Account, id: &str, dir: &Path) -> Result<Material, String> {
    Jira::open(a)?.page(key(id)?, dir)
}

pub fn set_state(a: &Account, id: &str, to: &str) -> Result<(), String> {
    Jira::open(a)?.set_state(key(id)?, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_atlassian_sites() {
        for (raw, want) in [
            ("https://acme.atlassian.net/browse/A-1?x=1", Some("acme.atlassian.net")),
            ("acme", Some("acme.atlassian.net")),
            (" Acme.atlassian.net/ ", Some("acme.atlassian.net")),
            ("https://evil.com/.atlassian.net", None),
            ("https://a@evil.atlassian.net", None),
            ("", None),
        ] {
            assert_eq!(site(raw).as_deref(), want, "{raw}");
        }
    }

    #[test]
    fn issues_become_todos() {
        let o = |n: &str, phase| Opt { name: n.into(), phase };
        let a = Account { site: "x.atlassian.net".into(), email: "a@b.c".into(), name: "규".into() };
        let p = first_pick(&a, vec![o("해야 할 일", Phase::Todo), o("진행 중", Phase::Doing), o("개발계 확인", Phase::Doing), o("완료", Phase::Done)]);
        assert_eq!((p.doing.as_deref(), p.dev.as_deref(), p.done.as_deref(), p.on), (Some("진행 중"), Some("개발계 확인"), Some("완료"), true));
        let v = json!({ "key": "AB-3", "fields": { "summary": "문구", "status": { "name": "검토", "statusCategory": { "key": "indeterminate" } }, "priority": { "name": "Highest" }, "duedate": "2026-12-30", "labels": [], "comment": { "total": 2 }, "updated": "u", "project": { "name": "앱" } } });
        let t = todo(&v, &a.site, &p).unwrap();
        assert_eq!((t.id.as_str(), t.url.as_str(), t.phase, t.edited.as_str()), ("jira:AB-3", "https://x.atlassian.net/browse/AB-3", Phase::Doing, "2|u"));
        assert_eq!((crate::notion::rank(&t.facts).0, t.due.as_deref(), key(&t.id)), (5, Some("2026-12-30"), Ok("AB-3")));
        assert!(key("jira:../x").is_err());
    }

    #[test]
    fn a_finished_state_used_for_dev_is_still_read() {
        let o = |n: &str, phase| Opt { name: n.into(), phase };
        let p = first_pick(&Account::default(), vec![o("진행 중", Phase::Doing), o("작업 완료", Phase::Done), o("배포 완료", Phase::Done)]);
        assert_eq!(jql(&p), "assignee = currentUser() AND (statusCategory != Done OR status = \"작업 완료\") ORDER BY updated DESC");
        assert_eq!(jql(&Pick::default()), "assignee = currentUser() AND (statusCategory != Done) ORDER BY updated DESC");
    }

    /// 공개 Jira로 읽기만 (로그인 없이): `GGL_JIRA_SITE=ecosystem.atlassian.net GGL_JIRA_JQL='project = FRGE AND …' [GGL_JIRA_ONE=FRGE-135] cargo test reads_a_public_jira -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_a_public_jira() {
        let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k}"));
        let j = Jira { site: site(&env("GGL_JIRA_SITE")).unwrap(), login: None };
        let options = j.states(&env("GGL_JIRA_JQL")).unwrap();
        println!("상태 {:?}", options.iter().map(|o| format!("{}:{:?}", o.name, o.phase)).collect::<Vec<_>>());
        let p = first_pick(&Account { site: j.site.clone(), ..Account::default() }, options);
        println!("{:?} → {:?} → {:?}", p.doing, p.dev, p.done);
        let l = j.todos(&env("GGL_JIRA_JQL"), &p).unwrap();
        println!("{}개", l.len());
        l.iter().take(5).for_each(|t| println!("{:?} {} {:?} {:?} {:?} {:?}", t.key, t.title, t.state, t.phase, t.due, t.facts));
        if let Ok(one) = std::env::var("GGL_JIRA_ONE") {
            let dir = std::env::temp_dir().join("skein-jira-test");
            let m = j.page(&one, &dir).unwrap();
            println!("{}\n── 댓글 {} · 그림 {} (받음 {}) · 못 연 것 {:?}", m.body, m.comments.len(), m.media.len(), m.media.iter().filter(|x| !x.shots.is_empty()).count(), m.unseen);
            m.comments.iter().take(4).for_each(|c| println!("{} {}: {}", c.who, c.at, c.text));
        }
    }

    /// 키체인에 두고 읽고 지우기 (가짜 토큰): `cargo test keeps_the_token -- --ignored`
    #[test]
    #[ignore]
    fn keeps_the_token_in_the_keychain() {
        let a = Account { site: "skein-test.atlassian.net".into(), email: "test@example.com".into(), name: String::new() };
        save_token(&a, "ATATT3x-fake_1=AB").unwrap();
        save_token(&a, "ATATT3x-fake_2=CD").unwrap();
        assert_eq!(load_token(&a).as_deref(), Some("ATATT3x-fake_2=CD"));
        drop_token(&a);
        assert_eq!(load_token(&a), None);
    }
}
