//! 업무 글을 화면이 읽는 줄 모양으로 (2026-12-24, GitHub · Jira). 노션은 notion_page.js가 같은 모양으로 읽어 온다:
//! 줄 앞에 `# ` · `- ` · `- [x] ` · `1. ` · `> ` · `| `, 코드는 ``` 사이, 목록 안은 두 칸씩 들이고, 첨부가 있던 자리에 `[첨부 2]`.
//! GitHub는 마크다운(`markdown`), Jira는 ADF라는 JSON(`adf`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use crate::notion::Media;

/// 업무 하나에서 받을 그림 수와 하나의 크기
const MAX_SHOTS: usize = 20;
const MAX_BYTES: &str = "26214400";

macro_rules! re {
    ($x:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| Regex::new($x).unwrap())
    }};
}

pub fn mark(n: usize) -> String {
    format!("[첨부 {n}]")
}

// ───────────────────────── GitHub 마크다운 ─────────────────────────

/// 글 한 줄 속의 꾸밈을 걷는다. 그림은 `pics`에 주소를 넣고 자리만 비운다
fn inline(line: &str, pics: &mut Vec<String>) -> String {
    let mut s = line.to_string();
    for r in [re!(r#"!\[[^\]]*\]\(\s*<?([^)\s>]+)>?[^)]*\)"#), re!(r#"(?i)<img\b[^>]*?\bsrc\s*=\s*["']([^"']+)["'][^>]*>"#)] {
        while let Some(c) = r.captures(&s) {
            pics.push(c[1].replace("&amp;", "&"));
            let at = c.get(0).unwrap().range();
            s.replace_range(at, "");
        }
    }
    // 그림에 걸린 링크는 그림을 빼면 껍데기만 남는다
    let s = re!(r"\[\s*\]\([^)]*\)").replace_all(&s, "");
    let s = re!(r#"\[([^\]]+)\]\(\s*<?([^)\s>]+)>?[^)]*\)"#).replace_all(&s, |c: &regex::Captures| if c[1] == c[2] { c[2].to_string() } else { format!("{} ({})", &c[1], &c[2]) });
    let s = re!(r"<(https?://[^>\s]+)>").replace_all(&s, "$1");
    let s = re!(r"(?i)</?(p|div|span|details|summary|b|strong|i|em|a|sup|sub|kbd|table|thead|tbody|tr|td|th|h[1-6]|ul|ol|li|picture|source|video|center|hr|code|pre|u|s|del|ins|blockquote|br)\b[^>]*>").replace_all(&s, "");
    let s = re!(r"\*\*(.+?)\*\*").replace_all(&s, "$1");
    let s = re!(r"~~(.+?)~~").replace_all(&s, "$1");
    let s = re!(r"(^|\s)__([^_].*?)__").replace_all(&s, "$1$2");
    let s = re!(r"(^|[\s(])\*([^\s*][^*]*)\*").replace_all(&s, "$1$2");
    let s = re!(r"`+([^`]+)`+").replace_all(&s, "$1");
    let s = re!(r"\\([\\`*_{}\[\]()#+\-.!|<>~])").replace_all(&s, "$1");
    let s = s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ").replace("&amp;", "&");
    s.trim().to_string()
}

/// 마크다운 → 줄들. `pics` 뒤에 그림 주소를 이어 붙인다 (자리의 번호 = 그 차례)
pub fn markdown(text: &str, pics: &mut Vec<String>) -> String {
    let text = text.replace("\r\n", "\n").replace('\t', "    ");
    let text = re!(r"(?s)<!--.*?-->").replace_all(&text, "");
    let text = re!(r"(?i)<br\s*/?>").replace_all(&text, "\n");
    let mut out = String::new();
    let mut code: Option<String> = None;
    // 목록이 들어간 자리들 (깊이 = 쌓인 수)
    let mut lists: Vec<usize> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(fence) = &code {
            if line.starts_with(fence.as_str()) && line.chars().all(|c| fence.starts_with(c)) {
                code = None;
                out.push_str("```\n");
            } else {
                out.push_str(if line == "```" { "` ` `" } else { raw });
                out.push('\n');
            }
            continue;
        }
        if let Some(c) = re!(r"^(`{3,}|~{3,})[^`]*$").captures(line) {
            code = Some(c[1].to_string());
            out.push_str("```\n");
            continue;
        }
        if line.is_empty() || re!(r"^([-*_]\s*){3,}$|^=+$").is_match(line) || re!(r"^>\s*\[!\w+\]$").is_match(line) {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        let mut head;
        let mut rest;
        if let Some(c) = re!(r"^([-*+]|\d+[.)])\s+(\[[ xX]\]\s+)?(.*)$").captures(line) {
            while lists.last().is_some_and(|l| *l >= indent) {
                lists.pop();
            }
            lists.push(indent);
            head = "  ".repeat(lists.len() - 1);
            head.push_str(match c.get(2).map(|b| b.as_str().trim()) {
                Some("[ ]") => "- [ ] ",
                Some(_) => "- [x] ",
                None if c[1].len() > 1 => "1. ",
                None => "- ",
            });
            rest = &line[c.get(3).unwrap().start()..];
        } else {
            rest = line;
            // 들여쓰지 않은 줄이 나오면 목록이 끝난 것
            while lists.last().is_some_and(|l| *l >= indent) {
                lists.pop();
            }
            let pad = "  ".repeat(lists.len());
            if let Some(c) = re!(r"^(#{1,6})\s+(.*?)\s*#*$").captures(line) {
                head = format!("{pad}{} ", "#".repeat(c[1].len().min(3)));
                rest = &line[c.get(2).unwrap().range()];
            } else if let Some(q) = line.strip_prefix('>') {
                head = format!("{pad}> ");
                rest = q.trim_start_matches(['>', ' ']);
            } else if line.starts_with('|') {
                let cells: Vec<String> = line.trim_matches('|').replace("\\|", "\u{1}").split('|').map(|c| inline(&c.replace('\u{1}', "|"), pics).replace(" | ", " / ")).collect();
                if !cells.iter().all(|c| !c.is_empty() && c.chars().all(|x| x == '-' || x == ':')) {
                    out.push_str(&format!("| {}\n", cells.iter().map(|c| if c.is_empty() { " " } else { c }).collect::<Vec<_>>().join(" | ")));
                }
                continue;
            } else {
                head = pad;
            }
        }
        let from = pics.len();
        let text = inline(rest, pics);
        if !text.is_empty() {
            out.push_str(&format!("{head}{text}\n"));
        }
        let pad = " ".repeat(head.len() - head.trim_start().len());
        (from..pics.len()).for_each(|i| out.push_str(&format!("{pad}{}\n", mark(i + 1))));
    }
    if code.is_some() {
        out.push_str("```\n");
    }
    out
}

// ───────────────────────── Jira ADF ─────────────────────────

/// ADF를 줄들로. `file` = 첨부 노드 → 몇 번째 첨부인가 (모르면 None)
pub fn adf(doc: &Value, file: &mut dyn FnMut(&Value) -> Option<usize>) -> String {
    let mut out = String::new();
    kids(doc).iter().for_each(|n| block(n, "", 0, file, &mut out));
    out
}

fn kids(n: &Value) -> &[Value] {
    n["content"].as_array().map(Vec::as_slice).unwrap_or_default()
}

/// 글 조각들 (줄바꿈은 그대로). 글 사이의 그림은 `files`에
fn words(n: &Value, file: &mut dyn FnMut(&Value) -> Option<usize>, files: &mut Vec<usize>) -> String {
    let a = &n["attrs"];
    let s = |k: &str| a[k].as_str().unwrap_or_default().to_string();
    match n["type"].as_str().unwrap_or_default() {
        "text" => {
            let t = n["text"].as_str().unwrap_or_default();
            let link = n["marks"].as_array().into_iter().flatten().find(|m| m["type"] == "link").and_then(|m| m["attrs"]["href"].as_str());
            match link {
                Some(l) if l.trim_end_matches('/') != t.trim_end_matches('/') => format!("{t} ({l})"),
                _ => t.into(),
            }
        }
        "hardBreak" => "\n".into(),
        "mention" => s("text"),
        "emoji" => Some(s("text")).filter(|t| !t.is_empty()).unwrap_or_else(|| s("shortName")),
        "status" => s("text"),
        "date" => s("timestamp").parse().map(|ms: i64| day(ms / 1000)).unwrap_or_default(),
        "inlineCard" | "blockCard" | "embedCard" => s("url"),
        "mediaInline" | "media" => {
            files.extend(file(n));
            String::new()
        }
        _ => kids(n).iter().map(|k| words(k, file, files)).collect(),
    }
}

fn block(n: &Value, head: &str, depth: usize, file: &mut dyn FnMut(&Value) -> Option<usize>, out: &mut String) {
    let pad = "  ".repeat(depth);
    // 글 한 덩어리: 첫 줄에만 줄머리
    let mut put = |text: &str, head: &str, files: &[usize]| {
        for (i, l) in text.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
            out.push_str(&format!("{pad}{}{l}\n", if i == 0 || head == "> " { head } else { "" }));
        }
        files.iter().for_each(|f| out.push_str(&format!("{pad}{}\n", mark(*f))));
    };
    let mut files = Vec::new();
    match n["type"].as_str().unwrap_or_default() {
        "heading" => {
            let t = words(n, file, &mut files);
            put(&t, &format!("{} ", "#".repeat(n["attrs"]["level"].as_u64().unwrap_or(1).clamp(1, 3) as usize)), &files);
        }
        "bulletList" | "orderedList" | "taskList" | "decisionList" => {
            for item in kids(n) {
                let head = match (n["type"].as_str(), item["attrs"]["state"].as_str()) {
                    (Some("orderedList"), _) => "1. ",
                    (Some("taskList"), Some("DONE")) => "- [x] ",
                    (Some("taskList"), Some(_)) => "- [ ] ",
                    _ => "- ",
                };
                match item["type"].as_str() {
                    // 목록 안의 목록
                    Some("taskList" | "bulletList" | "orderedList") => block(item, "", depth + 1, file, out),
                    Some("listItem") => {
                        for (i, k) in kids(item).iter().enumerate() {
                            block(k, if i == 0 { head } else { "" }, if i == 0 { depth } else { depth + 1 }, file, out);
                        }
                    }
                    _ => block(item, head, depth, file, out),
                }
            }
        }
        "codeBlock" => {
            let t = words(n, file, &mut files);
            out.push_str(&format!("```\n{}\n```\n", t.trim_end().replace("\n```", "\n` ` `")));
        }
        "blockquote" => kids(n).iter().for_each(|k| block(k, "> ", depth, file, out)),
        "panel" | "layoutSection" | "layoutColumn" | "bodiedExtension" => kids(n).iter().for_each(|k| block(k, head, depth, file, out)),
        "expand" | "nestedExpand" => {
            put(n["attrs"]["title"].as_str().unwrap_or_default(), "", &[]);
            kids(n).iter().for_each(|k| block(k, head, depth, file, out));
        }
        "table" => {
            for r in kids(n) {
                let cells: Vec<String> = kids(r).iter().map(|c| kids(c).iter().map(|k| words(k, file, &mut files).trim().replace('\n', " ")).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ").replace(" | ", " / ")).collect();
                out.push_str(&format!("| {}\n", cells.iter().map(|c| if c.is_empty() { " " } else { c }).collect::<Vec<_>>().join(" | ")));
            }
            files.iter().for_each(|f| out.push_str(&format!("{}\n", mark(*f))));
        }
        "rule" => {}
        _ => {
            let t = words(n, file, &mut files);
            put(&t, head, &files);
        }
    }
}

// ───────────────────────── 날짜 ─────────────────────────

fn local(sec: i64) -> libc::tm {
    let t = sec as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    tm
}

/// 이 맥의 시간대로 「12월 20일」, 올해가 아니면 「2025년 12월 20일」 (노션 댓글의 날짜와 같은 모양)
pub fn day(sec: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let (t, n) = (local(sec), local(now));
    let md = format!("{}월 {}일", t.tm_mon + 1, t.tm_mday);
    if t.tm_year == n.tm_year { md } else { format!("{}년 {md}", t.tm_year + 1900) }
}

/// `2026-12-20T03:04:05Z` · `2026-12-20T03:04:05.000+0900` → 초
pub fn seconds(iso: &str) -> Option<i64> {
    let c = re!(r"^(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d):(\d\d)(?:\.\d+)?(?:Z|([+-])(\d\d):?(\d\d))$").captures(iso)?;
    let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<i64>().ok()).unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    (tm.tm_year, tm.tm_mon, tm.tm_mday) = (n(1) as i32 - 1900, n(2) as i32 - 1, n(3) as i32);
    (tm.tm_hour, tm.tm_min, tm.tm_sec) = (n(4) as i32, n(5) as i32, n(6) as i32);
    let off = (n(8) * 3600 + n(9) * 60) * if c.get(7).is_some_and(|s| s.as_str() == "-") { -1 } else { 1 };
    Some(unsafe { libc::timegm(&mut tm) } as i64 - off)
}

pub fn said_at(iso: &str) -> String {
    seconds(iso).map(day).unwrap_or_default()
}

// ───────────────────────── 그림 ─────────────────────────

/// 받을 그림 하나: curl 설정 줄들 (주소 · 로그인)
pub type Get = String;

/// curl 설정에 넣을 값 (따옴표 · 줄바꿈으로 다른 설정이 끼어들지 않게)
pub fn quote(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// 그림들을 한꺼번에 받아 JPEG로 둔다: (파일, 마지막 주소). 못 받았거나 그림이 아니면 None
pub fn download(list: &[Get], dir: &Path) -> Vec<Option<(PathBuf, String)>> {
    let _ = std::fs::remove_dir_all(dir);
    if list.is_empty() || std::fs::create_dir_all(dir).is_err() {
        return vec![None; list.len()];
    }
    let one = |i: usize, get: &Get| {
        let (raw, jpg) = (dir.join(format!("{i}.raw")), dir.join(format!("{i}.jpg")));
        let mut c = Command::new("/usr/bin/curl");
        c.args(["-sSfL", "--proto", "=https", "--proto-redir", "=https", "--max-time", "40", "--max-filesize", MAX_BYTES, "-w", "%{url_effective}", "-K", "-", "-o"]).arg(&raw);
        let (ok, url, _) = crate::todo_brief::run(&mut c, Some(get.clone().into_bytes()), Duration::from_secs(45)).ok()?;
        let ok = ok && to_jpg(&raw, &jpg);
        let _ = std::fs::remove_file(&raw);
        ok.then_some((jpg, url))
    };
    std::thread::scope(|s| {
        let jobs: Vec<_> = list.iter().enumerate().map(|(i, g)| (i < MAX_SHOTS).then(|| s.spawn(move || one(i, g)))).collect();
        jobs.into_iter().map(|j| j.and_then(|j| j.join().ok().flatten())).collect()
    })
}

/// 큰 그림만 줄인다 (sips의 -Z는 작은 그림을 늘린다)
fn to_jpg(raw: &Path, jpg: &Path) -> bool {
    let sips = |args: &[&str]| {
        let mut c = Command::new("/usr/bin/sips");
        c.args(args).arg(raw);
        c
    };
    let Ok((true, info, _)) = crate::todo_brief::run(&mut sips(&["-g", "pixelWidth", "-g", "pixelHeight"]), None, Duration::from_secs(20)) else { return false };
    let big = info.lines().filter_map(|l| l.rsplit(' ').next()?.parse::<u32>().ok()).max().unwrap_or(0);
    let mut args = vec!["-s", "format", "jpeg", "-s", "formatOptions", "85"];
    if big > 2000 {
        args.extend(["-Z", "2000"]);
    }
    let mut c = sips(&args);
    c.arg("--out").arg(jpg);
    big > 0 && matches!(crate::todo_brief::run(&mut c, None, Duration::from_secs(30)), Ok((true, _, _))) && jpg.exists()
}

/// `url` = 못 받았을 때 대신 보여 줄 주소나 파일 이름
pub fn picture(url: String, from: &'static str, got: Option<(PathBuf, String)>) -> Media {
    Media { url: String::new(), name: url, video: false, from, shots: got.map(|g| (0, g.0)).into_iter().collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn markdown_becomes_our_lines() {
        let mut pics = vec!["앞의 그림".to_string()];
        let t = markdown(
            "<!-- 안내\n지워짐 -->\r\n#### 할 일\r\n1. **굵게** 하고 [문서](https://a.b/c)\n   - 안쪽 `코드`\n     이어짐\n2) 둘째 ![샷](https://x/1.png)\n- [x] 끝\n- [ ] 남음\n\n---\n> [!NOTE]\n> 인용 <b>글</b>\n\n| 화면 | 값 |\n|:--|--|\n| 가 | a \\| b |\n\n```ts\nconst a = **b**;\n\n<img src=\"no\">\n```\n<details><summary>더 보기</summary>\n<img width=\"300\" src=\"https://x/2.png?a=1&amp;b=2\" />\n\nVec<String> 그대로 https://a.b/d",
            &mut pics,
        );
        assert_eq!(
            t,
            "### 할 일\n1. 굵게 하고 문서 (https://a.b/c)\n  - 안쪽 코드\n    이어짐\n1. 둘째\n[첨부 2]\n- [x] 끝\n- [ ] 남음\n> 인용 글\n| 화면 | 값\n| 가 | a / b\n```\nconst a = **b**;\n\n<img src=\"no\">\n```\n더 보기\n[첨부 3]\nVec<String> 그대로 https://a.b/d\n"
        );
        assert_eq!(pics[1..], ["https://x/1.png", "https://x/2.png?a=1&b=2"]);
    }

    #[test]
    fn jira_documents_become_our_lines() {
        let p = |t: &str| json!({ "type": "paragraph", "content": [{ "type": "text", "text": t }] });
        let doc = json!({ "type": "doc", "content": [
            { "type": "heading", "attrs": { "level": 5 }, "content": [{ "type": "text", "text": "바꿀 것" }] },
            { "type": "paragraph", "content": [{ "type": "text", "text": "문서", "marks": [{ "type": "link", "attrs": { "href": "https://a.b" } }] }, { "type": "hardBreak" }, { "type": "mention", "attrs": { "text": "@규" } }] },
            { "type": "orderedList", "content": [
                { "type": "listItem", "content": [p("하나"), { "type": "bulletList", "content": [{ "type": "listItem", "content": [p("안쪽")] }] }] },
                { "type": "listItem", "content": [p("둘")] } ] },
            { "type": "taskList", "content": [{ "type": "taskItem", "attrs": { "state": "DONE" }, "content": [{ "type": "text", "text": "끝" }] }, { "type": "taskItem", "attrs": { "state": "TODO" }, "content": [{ "type": "text", "text": "남음" }] }] },
            { "type": "mediaSingle", "content": [{ "type": "media", "attrs": { "id": "m1" } }] },
            { "type": "blockquote", "content": [p("인용")] },
            { "type": "codeBlock", "content": [{ "type": "text", "text": "a\n  b" }] },
            { "type": "table", "content": [{ "type": "tableRow", "content": [{ "type": "tableHeader", "content": [p("화면")] }, { "type": "tableCell", "content": [] }] }] },
        ] });
        let t = adf(&doc, &mut |n| (n["attrs"]["id"] == "m1").then_some(3));
        assert_eq!(t, "### 바꿀 것\n문서 (https://a.b)\n@규\n1. 하나\n  - 안쪽\n1. 둘\n- [x] 끝\n- [ ] 남음\n[첨부 3]\n> 인용\n```\na\n  b\n```\n| 화면 |  \n");
        assert_eq!(adf(&Value::Null, &mut |_| None), "");
    }

    #[test]
    fn reads_times_with_offsets() {
        assert_eq!(seconds("2026-12-20T03:04:05Z"), seconds("2026-12-20T12:04:05.000+0900"));
        assert_eq!(seconds("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(seconds("어제"), None);
        assert!(said_at("2020-05-06T12:00:00Z").starts_with("2020년 5월 "));
    }

    #[test]
    fn a_value_cannot_add_curl_settings() {
        assert_eq!(quote("a\"b\\c\nurl = x"), "\"a\\\"b\\\\curl = x\"");
    }
}
