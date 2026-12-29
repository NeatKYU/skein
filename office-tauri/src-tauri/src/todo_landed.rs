//! 할 일: 맡긴 업무가 개발계에 올라갔나 (업무 번호가 적힌 커밋이 개발계 브랜치로 들어갔는지, 2026-12-29 일 장부를 빼며 여기로 옮겼다).
//! 개발계 브랜치는 저장소의 배포 워크플로(`.github/workflows`)에서 찾는다. AI는 쓰지 않고, 못 찾으면 저절로 바꾸지 않는다.
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 리모트 새로고침 간격
const FETCH_EVERY: Duration = Duration::from_secs(10 * 60);

fn git(dir: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=8")
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// `git@github.com:team/x.git` · `https://github.com/team/x` → `team/x`
pub fn remote_key(root: &str) -> Option<String> {
    let url = git(root, &["remote", "get-url", "origin"])?;
    let url = url.trim_end_matches('/').trim_end_matches(".git");
    let path = match url.split_once("://") {
        Some((_, rest)) => rest.split_once('/').map(|(_, p)| p)?,
        None => url.split_once(':').map(|(_, p)| p)?,
    };
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    (parts.len() >= 2).then(|| format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1]))
}

/// 업무 번호(`TASK-1788`)가 적힌 커밋이 `since`(밀리초) 뒤에 이 저장소의 개발계 브랜치로 들어갔나 → 그 커밋
pub fn landed(cwd: &str, id: &str, since: i64) -> Option<String> {
    /// 저장소마다 찾은 개발계 브랜치 (없음도 기억한다)와 마지막으로 새로고침한 때
    static DEV: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
    static FETCHED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    let root = git(cwd, &["rev-parse", "--show-toplevel"])?;
    let branch = DEV.lock().unwrap().get_or_insert_with(HashMap::new).entry(root.clone()).or_insert_with(|| dev_branch(Path::new(&root))).clone()?;
    let due = {
        let mut at = FETCHED.lock().unwrap();
        let at = at.get_or_insert_with(HashMap::new);
        let due = at.get(&root).is_none_or(|t| t.elapsed() >= FETCH_EVERY);
        if due {
            at.insert(root.clone(), Instant::now());
        }
        due
    };
    if due {
        git(&root, &["fetch", "--quiet", "origin"]);
    }
    let rev = format!("refs/remotes/origin/{branch}");
    let log = git(&root, &["log", &rev, "-50", "--fixed-strings", &format!("--grep={id}"), "--format=%H%x1f%ct%x1f%B%x1e"])?;
    log.split('\u{1e}').find_map(|c| {
        let mut f = c.trim().splitn(3, '\u{1f}');
        let (hash, at, text) = (f.next()?, f.next()?.parse::<i64>().ok()?, f.next()?);
        (at * 1000 >= since && task_ids(text).iter().any(|t| t == id)).then(|| hash.to_string())
    })
}

/// 작업 번호 (`TASK-1788`, `CQ3-F2`는 아님): 대문자 둘 이상 + `-` + 숫자
fn task_ids(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_uppercase() && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
            let s = i;
            while i < b.len() && b[i].is_ascii_uppercase() {
                i += 1;
            }
            if i - s >= 2 && i + 1 < b.len() && b[i] == b'-' && b[i + 1].is_ascii_digit() {
                let mut e = i + 1;
                while e < b.len() && b[e].is_ascii_digit() {
                    e += 1;
                }
                if e == b.len() || !b[e].is_ascii_alphanumeric() {
                    out.push(text[s..e].to_string());
                }
                i = e;
            }
        } else {
            i += 1;
        }
    }
    out
}

// ───────────────────────── 개발계 브랜치 찾기 ─────────────────────────

/// 올리면 개발계에 배포하는 브랜치 (파일 이름 차례로 첫 개발계 배포 워크플로의 첫 브랜치)
fn dev_branch(root: &Path) -> Option<String> {
    let mut files: Vec<_> = std::fs::read_dir(root.join(".github/workflows"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "yml" || x == "yaml"))
        .collect();
    files.sort();
    files.iter().find_map(|p| dev_of(&p.file_name()?.to_string_lossy(), &std::fs::read_to_string(p).ok()?))
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string()
}

fn strip_comment(line: &str) -> &str {
    match line.find(" #") {
        Some(i) => &line[..i],
        None if line.trim_start().starts_with('#') => "",
        None => line,
    }
}

fn inline_list(v: &str) -> Vec<String> {
    let v = v.trim();
    if let Some(inner) = v.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
        inner.split(',').map(unquote).filter(|x| !x.is_empty()).collect()
    } else if v.is_empty() {
        vec![]
    } else {
        vec![unquote(v)]
    }
}

/// 워크플로 하나가 개발계 배포면 그 브랜치. `on.push.branches` · `environment`만 읽는 작은 YAML 읽기 (워크플로는 모양이 거의 같다)
fn dev_of(file: &str, text: &str) -> Option<String> {
    let lines: Vec<(usize, String)> = text
        .lines()
        .map(strip_comment)
        .filter(|l| !l.trim().is_empty())
        .map(|l| (l.len() - l.trim_start().len(), l.trim().to_string()))
        .collect();
    let (mut branches, mut envs, mut names, mut jobs) = (vec![], vec![], vec![], vec![]);
    let mut i = 0;
    while i < lines.len() {
        let (ind, l) = &lines[i];
        if *ind == 0 {
            if let Some(v) = l.strip_prefix("name:") {
                names.push(unquote(v));
            }
        }
        if *ind == 0 && (l == "on:" || l == "\"on\":" || l == "'on':") {
            // on: 아래에서 push: 를 찾는다
            let mut j = i + 1;
            while j < lines.len() && lines[j].0 > 0 {
                if lines[j].1 == "push:" {
                    let pi = lines[j].0;
                    let mut k = j + 1;
                    while k < lines.len() && lines[k].0 > pi {
                        if let Some(v) = lines[k].1.strip_prefix("branches:") {
                            branches.extend(inline_list(v));
                            let mut m = k + 1;
                            while m < lines.len() && lines[m].0 > lines[k].0 && lines[m].1.starts_with('-') {
                                branches.push(unquote(&lines[m].1[1..]));
                                m += 1;
                            }
                        }
                        k += 1;
                    }
                }
                j += 1;
            }
            i = j;
            continue;
        }
        if let Some(v) = l.strip_prefix("environment:") {
            let v = v.trim();
            if v.is_empty() {
                if let Some(n) = lines.get(i + 1).and_then(|(_, n)| n.strip_prefix("name:")) {
                    envs.push(unquote(n));
                }
            } else if let Some(n) = v.split("name:").nth(1) {
                envs.push(unquote(n.trim_end_matches('}')));
            } else {
                envs.push(unquote(v));
            }
        }
        // jobs: 아래 이름 (deploy-prod: 같은)
        if *ind == 2 && l.ends_with(':') && !l.contains(' ') {
            jobs.push(l.trim_end_matches(':').to_string());
        }
        i += 1;
    }
    let toks = |words: &[String]| -> Vec<String> {
        let joined = words.join(" ").to_lowercase();
        joined.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(String::from).collect()
    };
    let has = |toks: &[String], set: &[&str]| toks.iter().any(|t| set.contains(&t.as_str()));
    const PROD: &[&str] = &["prod", "production", "release", "live", "운영"];
    const DEV: &[&str] = &["dev", "development", "develop", "test", "testing", "staging", "stage", "qa", "beta", "개발", "개발계"];
    // 파일 이름 → 환경 → 워크플로 이름 → 브랜치 → 작업 이름 차례로, 한쪽만 나오는 첫 곳을 믿는다
    // (운영 워크플로에도 `test-gate` 같은 시험 작업이 있다)
    let tiers = [vec![file.to_string()], envs.clone(), names, branches.clone(), jobs];
    let dev = tiers.iter().map(|w| toks(w)).find_map(|t| match (has(&t, PROD), has(&t, DEV)) {
        (true, false) => Some(false),
        (false, true) => Some(true),
        _ => None,
    });
    // 시험만 하는 워크플로는 뺀다
    let deploy = !envs.is_empty() || has(&toks(&tiers.concat()), &["deploy", "release", "publish", "cd", "배포"]);
    if dev == Some(true) && deploy { branches.into_iter().next() } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_dev_branch() {
        let prod = "name: Deploy\non:\n  push:\n    branches:\n      - release\n  workflow_dispatch:\njobs:\n  deploy:\n    environment: production\n";
        assert_eq!(dev_of("deploy_api_prod.yml", prod), None);
        let dev = "on:\n  push:\n    branches: [develop]\njobs:\n  build:\n    environment:\n      name: development\n";
        assert_eq!(dev_of("deploy-admin-test-client.yaml", dev).as_deref(), Some("develop"));
        assert_eq!(dev_of("deploy_api_dev.yml", "on:\n  push:\n    branches:\n      - test # 개발계\n").as_deref(), Some("test"));
        assert_eq!(dev_of("release.yml", "on:\n  push:\n    tags: ['v*']\njobs:\n  release:\n    runs-on: macos\n"), None);
        assert_eq!(dev_of("deploy-docs.yaml", "on:\n  push:\n    branches:\n      - main\n"), None);
        assert_eq!(dev_of("playwright-e2e-test.yml", "on:\n  push:\n    branches: [develop]\n"), None, "시험만 하는 것");
    }

    #[test]
    fn task_numbers() {
        assert_eq!(task_ids("✨ 모서리 아이콘 (TASK-1788)"), vec!["TASK-1788"]);
        assert_eq!(task_ids("여는 날짜 (TASK-1778) · CQ3-F2 · ab-12 · X-1"), vec!["TASK-1778"]);
        assert!(task_ids("feat(app-icon): 앱 아이콘").is_empty());
    }

    /// 진짜 저장소에서 찾은 개발계 브랜치: `GGL_REPOS=<폴더>:<폴더> cargo test dev_branch_of_real_repos -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn dev_branch_of_real_repos() {
        for r in std::env::var("GGL_REPOS").unwrap().split(':') {
            println!("{r} → {:?} ({:?})", dev_branch(Path::new(r)), remote_key(r));
        }
    }
}
