//! 할 일 ← GitHub (2026-12-24 「안에는 노션이랑 깃허브 지라 이렇게 설정할 수 있게」): 나에게 맡겨진 이슈와 리뷰를 부탁받은 PR.
//! 설정 → GitHub에서 로그인한 gh로 읽는다 (github.rs). 이슈에는 상태가 열림 · 닫힘뿐이라 바꾸는 때는 완료로 체크할 때 하나다.
//! 리뷰는 체크해도 GitHub에서는 아무것도 안 바뀐다 (리뷰는 사용자가 직접 남긴다).

use std::path::Path;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::github::api;
use crate::notion::{Material, Opt, Pick, Said, StateProp};
use crate::todo::{Phase, Todo};
use crate::todo_text as text;

pub const ISSUES: &str = "github:issues";
pub const REVIEWS: &str = "github:reviews";
const OPEN: &str = "열림";
const CLOSED: &str = "닫힘";

/// 설정에서 고르는 것
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Want {
    pub issues: bool,
    pub reviews: bool,
    /// Skein에 있는 저장소의 것만
    pub only: bool,
    /// 완료로 체크하면 이슈를 닫는다
    pub close: bool,
}

pub fn want(picks: &[Pick]) -> Want {
    let get = |id: &str| picks.iter().find(|p| p.id == id);
    let issues = get(ISSUES);
    Want {
        issues: issues.is_some_and(|p| p.on),
        reviews: get(REVIEWS).is_some_and(|p| p.on),
        only: issues.is_some_and(|p| p.only),
        close: issues.is_none_or(|p| p.done.is_some()),
    }
}

pub fn picks(w: &Want) -> [Pick; 2] {
    let o = |n: &str, phase| Opt { name: n.into(), phase };
    let state = StateProp { name: "상태".into(), kind: "github".into(), options: vec![o(OPEN, Phase::Todo), o(CLOSED, Phase::Done)] };
    let base = |id: &str, name: &str, on| Pick { id: id.into(), name: name.into(), on, only: w.only, ..Pick::default() };
    [
        Pick { state: Some(state), done: w.close.then(|| CLOSED.into()), ..base(ISSUES, "GitHub 이슈", w.issues) },
        base(REVIEWS, "GitHub 리뷰", w.reviews),
    ]
}

/// 라벨에서 우선순위 (`priority: high` · `P1` · `긴급`)
fn priority(labels: &[String]) -> Option<String> {
    let named = Regex::new(r"(?i)^(?:priority|prio|우선순위|중요도)\s*[:/=-]?\s*(\S.*)$").unwrap();
    let bare = Regex::new(r"(?i)^(p[0-4]|urgent|critical|blocker|긴급|최우선)$").unwrap();
    labels.iter().find_map(|l| named.captures(l.trim()).or_else(|| bare.captures(l.trim())).map(|c| c[1].to_string()))
}

fn todo(v: &Value, list: &str) -> Option<Todo> {
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let repo = v["repo"].as_str()?.split("/repos/").nth(1)?.to_string();
    let n = v["n"].as_u64()?;
    let labels: Vec<String> = v["labels"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(Into::into)).collect();
    let mut facts = vec![("저장소".to_string(), repo.clone())];
    facts.extend(priority(&labels).map(|p| ("우선순위".to_string(), p)));
    if !labels.is_empty() {
        facts.push(("라벨".into(), labels.join(", ")));
    }
    facts.extend(v["milestone"]["title"].as_str().map(|m| ("마일스톤".to_string(), m.to_string())));
    facts.extend(v["by"].as_str().map(|b| ("만든 사람".to_string(), b.to_string())));
    Some(Todo {
        id: format!("github:{repo}#{n}"),
        source: "github".into(),
        list: list.into(),
        key: Some(format!("{}#{n}", repo.rsplit('/').next()?)),
        title: s("title"),
        url: s("url"),
        state: (list == ISSUES).then(|| OPEN.into()),
        phase: Phase::Todo,
        due: v["milestone"]["due_on"].as_str().and_then(|d| d.get(..10)).map(Into::into),
        created: s("created"),
        edited: format!("{}|{}", v["talks"].as_u64().unwrap_or(0), s("edited")),
        facts,
    })
}

/// 열려 있는 것 모두
pub fn todos(pick: &Pick) -> Result<Vec<Todo>, String> {
    let q = if pick.id == REVIEWS { "review-requested:@me is:open is:pr archived:false" } else { "assignee:@me is:open is:issue archived:false" };
    let jq = "{cut: .incomplete_results}, (.items[] | {n: .number, title, url: .html_url, repo: .repository_url, labels: [.labels[].name], milestone, created: .created_at, edited: .updated_at, talks: .comments, by: .user.login})";
    let out = api(&["--paginate", "-X", "GET", "search/issues", "-f", &format!("q={q}"), "-f", "per_page=100", "--jq", jq])?;
    let rows: Vec<Value> = out.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    if rows.iter().any(|r| r["cut"] == true) {
        return Err("GitHub이 일부만 알려 줬어요. 다시 불러와 주세요".into());
    }
    Ok(rows.iter().filter_map(|r| todo(r, &pick.id)).collect())
}

/// `github:주인/이름#12` → (주인/이름, 12)
pub fn split(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("github:")?.split_once('#')
}

/// 화면 글(html)에서 그림들의 받을 주소. 비공개 저장소의 그림은 잠깐만 열리는 주소가 여기에만 있다
fn sources(html: &str) -> Vec<(String, Option<String>)> {
    let img = Regex::new(r"<img\b[^>]*>").unwrap();
    let attr = |tag: &str, name: &str| Regex::new(&format!(r#"\s{name}="([^"]*)""#)).unwrap().captures(tag).map(|c| c[1].replace("&amp;", "&"));
    img.find_iter(html).filter_map(|m| Some((attr(m.as_str(), "src")?, attr(m.as_str(), "data-canonical-src")))).collect()
}

/// 글에 적힌 그림 주소 → 받을 주소
fn find(url: &str, list: &[(String, Option<String>)]) -> Option<String> {
    let name = url.split('?').next()?.rsplit('/').next().filter(|n| n.len() > 8)?;
    let hit = list.iter().find(|(src, real)| src == url || real.as_deref() == Some(url)).or_else(|| list.iter().find(|(src, _)| src.contains(name)))?;
    // GitHub이 맡아 둔 그림만 받는다 (남이 적은 주소로 바로 가지 않는다)
    let host = hit.0.strip_prefix("https://")?.split('/').next()?;
    host.ends_with(".githubusercontent.com").then(|| hit.0.clone())
}

pub fn page(id: &str, dir: &Path) -> Result<Material, String> {
    let (repo, n) = split(id).ok_or("없어진 할 일이에요")?;
    let get = |path: &str, more: &[&str]| -> Result<String, String> { api(&[&[path, "-H", "Accept: application/vnd.github.full+json"], more].concat()) };
    let main: Value = serde_json::from_str(&get(&format!("repos/{repo}/issues/{n}"), &[])?).map_err(|_| "GitHub 이슈를 읽지 못했어요")?;
    let talks = if main["comments"].as_u64() == Some(0) { String::new() } else { get(&format!("repos/{repo}/issues/{n}/comments?per_page=100"), &["--paginate", "--jq", ".[] | {body, body_html, created_at, user: .user.login}"])? };

    let (mut m, mut pics, mut gets, mut from) = (Material::default(), Vec::new(), Vec::new(), Vec::new());
    let mut read = |v: &Value, place: &'static str| {
        let at = pics.len();
        let t = text::markdown(v["body"].as_str().unwrap_or_default(), &mut pics);
        let list = sources(v["body_html"].as_str().unwrap_or_default());
        for url in &pics[at..] {
            gets.push(find(url, &list).map(|u| format!("url = {}\n", text::quote(&u))).unwrap_or_default());
            from.push(place);
        }
        t
    };
    m.body = read(&main, "body");
    for c in talks.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let text = read(&c, "comment");
        m.comments.push(Said { who: c["user"].as_str().unwrap_or_default().into(), at: text::said_at(c["created_at"].as_str().unwrap_or_default()), text, reply: false });
    }
    let got = text::download(&gets, dir);
    m.media = pics.into_iter().zip(from).zip(got).map(|((url, from), got)| text::picture(url, from, got)).collect();
    Ok(m)
}

/// 이슈를 닫거나 다시 연다
pub fn set_state(id: &str, to: &str) -> Result<(), String> {
    let (repo, n) = split(id).ok_or("없어진 할 일이에요")?;
    let args: &[&str] = if to == CLOSED { &["-f", "state=closed", "-f", "state_reason=completed"] } else { &["-f", "state=open"] };
    let path = format!("repos/{repo}/issues/{n}");
    let now = api(&[&["-X", "PATCH", &path, "--jq", ".state"], args].concat())?;
    if (now.trim() == "closed") == (to == CLOSED) { Ok(()) } else { Err("GitHub에서 이슈가 바뀌지 않았어요".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn issues_become_todos() {
        let v = json!({ "n": 7, "title": "문구", "url": "https://github.com/a/b/issues/7", "repo": "https://api.github.com/repos/a/b", "labels": ["bug", "Priority: High"], "milestone": { "title": "1월", "due_on": "2027-01-10T08:00:00Z" }, "created": "2026-12-01T00:00:00Z", "edited": "2026-12-02T00:00:00Z", "talks": 3, "by": "x" });
        let t = todo(&v, ISSUES).unwrap();
        assert_eq!((t.id.as_str(), t.key.as_deref(), t.due.as_deref(), t.edited.as_str()), ("github:a/b#7", Some("b#7"), Some("2027-01-10"), "3|2026-12-02T00:00:00Z"));
        assert_eq!((crate::notion::rank(&t.facts).0, split(&t.id)), (4, Some(("a/b", "7"))));
        assert_eq!(todo(&v, REVIEWS).unwrap().state, None);
        assert_eq!(priority(&["우선순위/긴급".into()]).as_deref(), Some("긴급"));
        assert_eq!(priority(&["feature".into(), "p1".into()]).as_deref(), Some("p1"));
        assert_eq!(priority(&["highlight".into()]), None);
    }

    #[test]
    fn choices_survive_a_round_trip() {
        assert_eq!(want(&[]), Want { close: true, ..Want::default() });
        for w in [Want { issues: true, reviews: false, only: true, close: false }, Want { issues: false, reviews: true, only: false, close: true }] {
            assert_eq!(want(&picks(&w)), w);
        }
        assert_eq!(picks(&want(&[]))[0].phase(Some(CLOSED)), Phase::Done);
    }

    #[test]
    fn only_pictures_github_keeps_are_fetched() {
        let html = r#"<p><a href="x"><img width="3" src="https://private-user-images.githubusercontent.com/1/2-0a1b2c3d-1111.png?jwt=a&amp;b" alt=""></a><img src="https://camo.githubusercontent.com/d/6874" data-canonical-src="https://x.com/pic-long-name.png"><img src="https://evil.com/other-long-name.png"></p>"#;
        let l = sources(html);
        assert_eq!(find("https://github.com/user-attachments/assets/0a1b2c3d-1111", &l).as_deref(), Some("https://private-user-images.githubusercontent.com/1/2-0a1b2c3d-1111.png?jwt=a&b"));
        assert_eq!(find("https://x.com/pic-long-name.png", &l).as_deref(), Some("https://camo.githubusercontent.com/d/6874"));
        assert_eq!(find("https://evil.com/other-long-name.png", &l), None);
    }

    /// 진짜 GitHub으로 읽기만. 글은 안 찍고 개수만: `cargo test reads_the_real_github -- --ignored --nocapture`,
    /// 하나를 더 보려면 `GGL_GITHUB_ONE=주인/이름#12` (공개 이슈도 된다)
    #[test]
    #[ignore]
    fn reads_the_real_github() {
        for p in picks(&Want { issues: true, reviews: true, ..Want::default() }) {
            let l = todos(&p).unwrap();
            println!("{}: {}개 · 마감 있음 {} · 라벨 있음 {}", p.name, l.len(), l.iter().filter(|t| t.due.is_some()).count(), l.iter().filter(|t| t.facts.iter().any(|f| f.0 == "라벨")).count());
        }
        if let Ok(one) = std::env::var("GGL_GITHUB_ONE") {
            let dir = std::env::temp_dir().join("skein-gh-test");
            let m = page(&format!("github:{one}"), &dir).unwrap();
            println!("{}\n── 댓글 {} · 그림 {} (받음 {})", m.body, m.comments.len(), m.media.len(), m.media.iter().filter(|x| !x.shots.is_empty()).count());
            m.comments.iter().take(3).for_each(|c| println!("{} {}: {}", c.who, c.at, c.text));
        }
    }
}
