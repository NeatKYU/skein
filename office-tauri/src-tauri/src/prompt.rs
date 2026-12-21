//! Claude 대화창의 입력칸 (채팅 보기와 터미널이 같은 쓰던 글을 쓰게, 2026-12-16 「입력한 내용이 같으면 좋겠어」).
//!
//! 키퍼가 기억하는 화면(`keep::screen(pane, true)`, 글자 모양 코드가 남은 것)을 다시 해석해서 칸마다 본다:
//! 입력칸 = 가로줄(`────`) 바로 아래 첫 칸이 `❯`인 줄부터 다음 가로줄 전까지. 둘째 줄부터는 두 칸 들여 쓴다.
//! 흐린 글씨(SGR 2)와 회색 글씨는 Claude가 보여 주는 보기 글(「Try "refactor <filepath>"」 · 다음 할 말 추천)이라 뺀다:
//! 같은 보기 글이 흐린 글씨로도, 회색(256색 240, 트루컬러면 회색 RGB)으로도 왔다 (2026-12-16 tmux에서 본 Claude 2.1.347).
//! 사람이 친 글은 기본 색이거나 밝은 흰색이다.
//! 허락 · 고르기 창의 `❯ 1. Yes`는 앞에 한 칸이 있고 위가 가로줄이 아니라서 입력칸으로 보지 않는다.
//!
//! 비우기는 실제 Claude Code(2.1.347)에서 해 봤다: Ctrl+U는 커서 앞의 그 줄을 지우고, 줄 처음에서 한 번 더 누르면
//! 앞줄과 붙는다 (빈 입력칸에서는 아무 일도 없다). 그래서 맨 아래 줄로 내려가(↓, 마지막 줄에서는 아무 일도 없다)
//! 줄 끝(Ctrl+E)에서 Ctrl+U를 줄 수 × 2 + 1번 누른다. Ctrl+C · Esc는 쓰지 않는다 (일하는 중이면 멈추고, 두 번이면 나간다).

use std::num::NonZeroU16;
use std::time::Duration;

use serde::Serialize;

use crate::keep;

/// 다시 해석할 때의 화면 크기 (실제 창보다 크기만 하면 된다)
const ROWS: u16 = 300;
const COLS: u16 = 500;
/// 입력칸이 이보다 길면 비우지 않는다 (붙여 넣은 긴 글은 Claude가 「[Pasted text #1]」로 접어 보여 준다)
const MAX_ROWS: usize = 120;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Input {
    /// 쓰던 글 (화면에서 접힌 줄은 다시 붙인 것)
    pub text: String,
    /// 화면에서 차지한 줄 수 (비울 때 누를 횟수)
    pub rows: usize,
    /// Claude가 접어 보여 주는 붙여 넣은 글 · 그림이 있다 (글로 옮길 수 없다)
    pub pasted: bool,
}

/// 한 줄을 칸마다: (보이는 글, 흐린 글을 뺀 글의 너비). 넓은 글자(한글)는 두 칸
struct Row {
    /// 칸마다 글자 (넓은 글자의 둘째 칸은 None)
    cells: Vec<Option<(String, bool)>>,
}

impl Row {
    fn all(&self, from: usize) -> String {
        self.cells.iter().skip(from).flatten().map(|(c, _)| if c.is_empty() { " " } else { c.as_str() }).collect()
    }
    /// 흐린 글을 뺀 글 (from 칸부터, 끝 공백은 뗀다)
    fn plain(&self, from: usize) -> String {
        let s: String = self.cells.iter().skip(from).flatten().map(|(c, dim)| if c.is_empty() || *dim { " " } else { c.as_str() }).collect();
        s.trim_end().replace('\u{a0}', " ")
    }
    /// 흐린 글을 뺀 마지막 글자까지의 칸 수 (from 칸부터)
    fn width(&self, from: usize) -> usize {
        let mut w = 0;
        for (i, cell) in self.cells.iter().enumerate().skip(from) {
            if let Some((c, dim)) = cell {
                if !c.trim().is_empty() && !dim {
                    w = i + 1 - from + usize::from(c.chars().any(wide));
                }
            }
        }
        w
    }
    /// `from` 칸부터 끝에 이어진 흐린 글 (보통 글 뒤의 것까지만)
    fn dim_tail(&self, from: usize) -> String {
        let cells: Vec<_> = self.cells.iter().skip(from).flatten().collect();
        let end = cells.iter().rposition(|(c, _)| !c.trim().is_empty()).map_or(0, |i| i + 1);
        let start = cells[..end].iter().rposition(|(c, dim)| !c.trim().is_empty() && !dim).map_or(0, |i| i + 1);
        let s: String = cells[start..end].iter().map(|(c, _)| if c.is_empty() { " " } else { c.as_str() }).collect();
        s.replace('\u{a0}', " ").trim().to_string()
    }
    fn is_rule(&self) -> bool {
        let t = self.all(0);
        let t = t.trim();
        t.chars().count() >= 20 && t.chars().all(|c| c == '─')
    }
    fn rule_width(&self) -> usize {
        self.all(0).trim_end().chars().count()
    }
}

/// 보기 글의 회색인지 (검정 · 흰색 · 기본 색은 아니다)
fn gray(c: vt100::Color) -> bool {
    match c {
        vt100::Color::Idx(i) => i == 8 || (234..=250).contains(&i),
        vt100::Color::Rgb(r, g, b) => {
            let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
            hi - lo <= 16 && (60..=190).contains(&((r as u16 + g as u16 + b as u16) / 3))
        }
        vt100::Color::Default => false,
    }
}

/// 넓은 글자인지 (접힌 줄을 다시 붙일 때 첫 낱말 너비를 셀 때만, 대강)
fn wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD)
}

fn text_width(s: &str) -> usize {
    s.chars().map(|c| if wide(c) { 2 } else { 1 }).sum()
}

fn rows_of(formatted: &str) -> Vec<Row> {
    let mut vt = vt100::Parser::new(NonZeroU16::new(ROWS).unwrap(), NonZeroU16::new(COLS).unwrap(), 0);
    vt.process(formatted.as_bytes());
    let screen = vt.screen();
    (0..ROWS)
        .map(|r| Row {
            cells: (0..COLS)
                .map(|c| match screen.cell(r, c) {
                    Some(cell) if cell.is_wide_continuation() => None,
                    Some(cell) => Some((cell.contents().to_string(), cell.dim() || gray(cell.fgcolor()))),
                    None => Some((String::new(), false)),
                })
                .collect(),
        })
        .collect()
}

/// 화면(글자 모양 코드가 남은 것)에서 입력칸을 찾는다. 없으면 (허락 · 고르기 창, Claude가 아님) None
pub fn read(formatted: &str) -> Option<Input> {
    input_in(&rows_of(formatted))
}

fn input_in(rows: &[Row]) -> Option<Input> {
    let start = (1..rows.len()).rev().find(|&r| rows[r].all(0).starts_with('❯') && rows[r - 1].is_rule())?;
    let end = (start + 1..rows.len().min(start + 1 + MAX_ROWS)).find(|&r| rows[r].is_rule())?;
    // 글이 쓸 수 있는 칸: 앞 두 칸(`❯ `, 들여쓰기)과 오른쪽 끝 한 칸(커서 자리)을 뺀다 (폭 100에서 89칸 + 낱말 8칸을 다음 줄로 넘겼다)
    let avail = rows[start - 1].rule_width().saturating_sub(3).max(1);
    let lines: Vec<(String, usize)> = (start..end).map(|r| (rows[r].plain(2), rows[r].width(2))).collect();
    let mut text = String::new();
    for (i, (line, _)) in lines.iter().enumerate() {
        if i > 0 {
            let (prev, pw) = &lines[i - 1];
            let first = line.split(' ').next().unwrap_or_default();
            // Claude는 낱말 사이에서 접는다: 앞줄 끝에 다음 낱말이 안 들어갔으면 접힌 줄, 앞줄이 꽉 찼으면 낱말 중간에서 접힌 줄
            let sep = if prev.is_empty() || line.is_empty() {
                "\n"
            } else if *pw >= avail {
                ""
            } else if pw + 1 + text_width(first) > avail {
                " "
            } else {
                "\n"
            };
            text.push_str(sep);
        }
        text.push_str(line);
    }
    let text = text.trim_end().to_string();
    let pasted = text.contains("[Pasted text #") || text.contains("[Image #");
    Some(Input { text, rows: end - start, pasted })
}

/// 지금 자리의 입력칸
pub fn input_of(pane: &str) -> Result<Option<Input>, String> {
    Ok(read(&keep::screen(pane, true)?))
}

// ── 허락 · 고르기 창 (2026-12-17 화면 점검 P1 「채팅에서 바로 허락 · 거절」) ──
// Claude는 허락 창을 띄우면 입력칸을 감추고 화면 아래에 번호 보기를 늘어놓는다 (` ❯ 1. Yes` / `   2. Yes, and don't ask again …` /
// `   3. No, and tell Claude what to do differently (esc)`). 보기는 허락 종류마다 둘이기도 셋이기도 해서 「↓ 한 번 + Enter」처럼
// 눈감고 누르지 않는다: 화면에서 보기와 커서(❯, Codex는 ›)를 읽고, 고른 보기가 같은 글인지 본 뒤 ↑↓로 옮기고, 옮겨진 것을
// 다시 읽어 확인하고 Enter. 숫자 키는 쓰지 않는다 (창마다 받는지 확인하지 못했다).

/// 허락 · 고르기 창의 보기 하나
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    /// 보기 번호 (1부터)
    pub n: usize,
    /// 보기 글 (접힌 줄 · 아래 설명 줄은 빈칸 하나로 이어 붙인다)
    pub text: String,
    /// 커서가 이 보기에 있다
    pub on: bool,
    /// `text` 끝의 흐린 글 (고르는 창에서 보기 아래에 붙는 설명, 2026-12-21). 폰은 이름과 설명을 나눠 그린다
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// 허락 · 고르기 창 하나 (채팅 보기 · 폰의 허락 카드, 폰 목록, 2026-12-21): 보기들과 무엇을 묻는지
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Window {
    pub choices: Vec<Choice>,
    pub asked: Asked,
    /// 글을 직접 써서 답하는 보기의 번호 (AskUserQuestion의 「Type something else」). 여럿 고르는 창은 없음
    pub free: Option<usize>,
    /// 여럿 고르는 창 (`1. [ ] …`): 고른 뒤 번호 없는 「Submit」 줄로 내려가야 해서 폰은 터미널로 보낸다
    pub multi: bool,
}

/// 창이 묻는 것
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct Asked {
    /// 명령이 아닌 일의 이름 (「파일 고치기」 …). 명령이나 물음이면 빈 글
    #[serde(skip_serializing_if = "String::is_empty")]
    pub what: String,
    /// 허락할 명령 · 파일 · 주소, 고르는 창이면 물음
    pub text: String,
    /// 명령 · 경로라 고정폭으로 보인다
    pub mono: bool,
}

/// 창 머리 → 폰에 보일 이름 (Claude Code 2.1.352에서 본 것, 없는 것은 머리 글 그대로)
const WINDOWS: [(&str, &str); 8] = [
    ("Edit file", "파일 고치기"),
    ("Create file", "파일 만들기"),
    ("Overwrite file", "파일 덮어쓰기"),
    ("Edit notebook", "노트북 고치기"),
    ("Read file", "파일 읽기"),
    ("Fetch", "웹 열기"),
    ("Web search", "웹 찾기"),
    ("Tool use", "도구 쓰기"),
];

/// 보기 줄이면 (번호가 시작하는 칸, 커서인지, 번호, 글)
fn choice_line(line: &str) -> Option<(usize, bool, usize, String)> {
    let indent = line.chars().take_while(|c| *c == ' ').count();
    let rest: String = line.chars().skip(indent).collect();
    let (on, col, rest) = match rest.strip_prefix(['❯', '›']) {
        Some(r) => {
            let r2 = r.trim_start_matches(' ');
            (true, indent + 1 + (r.chars().count() - r2.chars().count()), r2.to_string())
        }
        None => (false, indent, rest),
    };
    let dot = rest.find(". ")?;
    let n: usize = rest[..dot].parse().ok()?;
    let text = rest[dot + 2..].trim().to_string();
    ((1..=9).contains(&n) && !text.is_empty()).then_some((col, on, n, text))
}

/// 화면 아래쪽의 번호 보기들. 입력칸이 보이거나(허락 창이 아니다) 보기 모양이 아니면 빈 목록
pub fn choices(formatted: &str) -> Vec<Choice> {
    choices_in(&rows_of(formatted))
}

/// 줄마다 보이는 글 (NBSP는 빈칸으로, 끝 빈칸은 뗀다)
fn plain_lines(rows: &[Row]) -> Vec<String> {
    rows.iter().map(|r| r.all(0).replace('\u{a0}', " ").trim_end().to_string()).collect()
}

fn choices_in(rows: &[Row]) -> Vec<Choice> {
    menu(rows, &plain_lines(rows)).map(|(_, c)| c).unwrap_or_default()
}

/// 번호 보기들과 1번 보기의 줄 번호 (`lines` = `plain_lines(rows)`)
fn menu(rows: &[Row], lines: &[String]) -> Option<(usize, Vec<Choice>)> {
    if input_in(rows).is_some() {
        return None;
    }
    let last = lines.iter().rposition(|l| !l.trim().is_empty())?;
    // 맨 아래 글 줄에서 12줄 안의 마지막 보기 줄, 거기서 위로 1번 보기
    let bottom = (last.saturating_sub(12)..=last).rev().find(|&r| choice_line(&lines[r]).is_some())?;
    let top = (bottom.saturating_sub(40)..=bottom).rev().find(|&r| matches!(choice_line(&lines[r]), Some((_, _, 1, _))))?;
    let mut out: Vec<Choice> = Vec::new();
    let mut col = 0;
    for (r, line) in lines.iter().enumerate().take(last + 1).skip(top) {
        if let Some((c, on, n, text)) = choice_line(line) {
            if n != out.len() + 1 {
                return None;
            }
            col = c;
            // 번호(`1. `)는 늘 흐리다: 그 뒤부터 본다
            let note = rows[r].dim_tail(c + n.to_string().len() + 2);
            out.push(Choice { n, text, on, note });
        } else if line.trim().is_empty() {
            if r > bottom {
                break;
            }
        } else if line.chars().take_while(|c| *c == ' ').count() > col {
            // 접힌 줄 · 보기 아래의 설명 줄
            let c = out.last_mut().expect("1번 보기부터 시작한다");
            let dim = rows[r].dim_tail(0);
            // 흐린 글은 끝에 이어진 것만 설명이다: 뒤에 보통 글이 또 오면 앞의 흐린 글은 이름의 일부
            if dim != line.trim() {
                c.note.clear();
            } else if !c.note.is_empty() {
                c.note.push(' ');
            }
            c.note.push_str(&dim);
            c.text.push(' ');
            c.text.push_str(line.trim());
        } else if r > bottom {
            break;
        } else {
            return None;
        }
    }
    (out.len() >= 2 && out.iter().filter(|c| c.on).count() == 1).then_some((top, out))
}

/// 화면에 뜬 허락 · 고르기 창
pub fn window(formatted: &str) -> Option<Window> {
    let rows = rows_of(formatted);
    let lines = plain_lines(&rows);
    let (top, choices) = menu(&rows, &lines)?;
    let (ask, asked) = asked_in(&rows, &lines, top);
    let multi = choices.iter().any(|c| ["[ ]", "[✔]", "[x]"].iter().any(|b| c.text.starts_with(b)));
    // 글을 쓰는 보기는 이름까지 다 흐리다 (빈 칸의 보기 글). 다른 창에서 흐린 보기는 못 고르는 것일 수 있어 묻는 창에서만
    // (커서가 가 있으면 첫 글자는 커서 색이라 글로도 본다)
    let blank = |c: &Choice| c.note == c.text || c.text.starts_with("Type something");
    let free = choices.iter().rev().find(|c| ask && !multi && blank(c)).map(|c| c.n);
    Some(Window { choices, asked, free, multi })
}

/// 창이 무엇을 묻는지: (고르는 창 `Ask`인지, 묻는 것). 2026-12-21 Claude Code 2.1.352 (tmux)에서 본 모양:
/// 가로줄(`────`) · 머리(「Bash command」, 팀원이 부른 것이면 「 · from the … agent」가 붙는다) · 설명이나 파일 이름 ·
/// 점선(`╌╌╌╌`) 사이의 명령 · 바뀔 줄 · 주소 · 「Do you want to proceed?」 · 보기. 고르는 창은 「Ask · 저장 위치」 아래가 바로 물음이다.
/// 2.1.351까지는 점선 없이 명령과 설명이 들여쓴 채 있었다 (그때는 둘 다 보인다). 가로줄이 없으면(Codex) 빈 것: 대화 기록에서 읽는다
fn asked_in(rows: &[Row], lines: &[String], top: usize) -> (bool, Asked) {
    let Some(rule) = (top.saturating_sub(120)..top).rev().find(|&r| rows[r].is_rule()) else { return Default::default() };
    let Some(at) = (rule + 1..top).find(|&r| !lines[r].trim().is_empty()) else { return Default::default() };
    let cols = rows[rule].rule_width();
    let blank = |r: usize| lines[r].trim().is_empty();
    let dashed = |r: usize| lines[r].trim().chars().count() >= 20 && lines[r].trim().chars().all(|c| c == '╌');
    let head = lines[at].trim();
    if head == "Ask" || head.starts_with("Ask ") {
        let text = joined(&lines[at + 1..top], cols, " ");
        return (true, Asked { what: String::new(), text, mono: false });
    }
    let head = head.split(" · ").next().unwrap_or(head).trim();
    // 머리에 바로 이어진 줄 (설명 · 파일 이름)
    let sub_end = (at + 1..top).find(|&r| blank(r) || dashed(r)).unwrap_or(top);
    let sub = joined(&lines[at + 1..sub_end], cols, " ");
    // 보기 바로 위의 물음 (「Do you want to proceed?」)
    let ask_end = (sub_end..top).rev().find(|&r| !blank(r)).map_or(sub_end, |r| r + 1);
    let ask_from = (sub_end..ask_end).rev().find(|&r| blank(r) || dashed(r)).map_or(sub_end, |r| r + 1);
    let ask = joined(&lines[ask_from..ask_end], cols, " ");
    let marks: Vec<usize> = (sub_end..ask_from).filter(|&r| dashed(r)).collect();
    let body = match (marks.first(), marks.last()) {
        (Some(&a), Some(&b)) if a < b => a + 1..b,
        _ => sub_end..ask_from,
    };
    let body = joined(&lines[body], cols, "");
    let (what, text) = match head {
        "Bash command" => ("", body),
        "Fetch" => {
            let url = body.lines().find_map(|l| l.strip_prefix("url: ")).map(|u| u.trim().to_string());
            ("웹 열기", url.unwrap_or(sub))
        }
        // 「Read(/etc/hosts)」
        "Read file" => ("파일 읽기", body.strip_prefix("Read(").and_then(|b| b.strip_suffix(')')).map(String::from).unwrap_or(body)),
        _ => {
            let what = WINDOWS.iter().find(|(k, _)| *k == head).map_or(head, |(_, v)| v);
            (what, if sub.is_empty() { body } else { sub })
        }
    };
    let mono = !text.is_empty();
    (false, Asked { what: what.into(), text: if mono { text } else { ask }, mono })
}

/// 창 안의 줄들을 글 하나로: 앞 여백과 명령 왼쪽의 막대(`│ `)를 떼고, 창 폭에 맞춰 접힌 줄은 다시 잇는다. 명령은 접힐 때 낱말 앞의
/// 빈칸이 다음 줄 앞에 남아서 그대로 붙이고(`glue` = ""), 물음은 그 빈칸이 없어서 하나 넣는다 (`glue` = " ")
fn joined(lines: &[String], cols: usize, glue: &str) -> String {
    let mut out = String::new();
    let mut end = 0;
    for line in lines {
        let t = line.strip_prefix(' ').unwrap_or(line);
        let t = t.strip_prefix('│').map(|r| r.strip_prefix(' ').unwrap_or(r)).unwrap_or(t);
        let t = if glue.is_empty() { t } else { t.trim_start() };
        if !out.is_empty() {
            let first = text_width(t.trim_start().split(' ').next().unwrap_or_default());
            let folded = !t.trim().is_empty() && end + 1 + first > cols.saturating_sub(3) && (!glue.is_empty() || t.starts_with(' '));
            out.push_str(if folded { glue } else { "\n" });
        }
        out.push_str(t);
        end = text_width(line);
    }
    out.trim().to_string()
}

/// Codex 입력칸(`›`)의 글. 보낼 수 있을 때만 Some (빈 입력칸이면 빈 글: 흐린 보기 글 「Ask Codex to do anything」은 뺀다).
/// 보낼 수 있다 = 화면 아래쪽에 `›`로 시작하는 줄(번호 보기가 아닌)이 있고, 고르는 창이 없고, 그 아래가 다른 모드의 안내가 아닐 때.
/// 2026-12-17 Codex 0.165.0 (tmux): 쉬는 Codex에서 Esc를 한 번 누르면 「esc again to edit previous message」, 두 번이면
/// 「Browsing transcript · ↑↓/jk scroll · ←→/hl prompts · ⌃t details · ↵ rewind · esc back」(대화 훑기)라
/// 거기에 글 + Enter를 보내면 글자는 단축키가 되고 Enter는 되감기다. 일하는 동안에도 입력칸은 보인다 (보내면 Codex가 줄 세운다)
pub fn codex_input(formatted: &str) -> Option<String> {
    let rows = rows_of(formatted);
    if !choices_in(&rows).is_empty() {
        return None;
    }
    let lines = plain_lines(&rows);
    let last = lines.iter().rposition(|l| !l.trim().is_empty())?;
    let at = (last.saturating_sub(12)..=last).rev().find(|&r| lines[r].starts_with('›') && choice_line(&lines[r]).is_none())?;
    let below = lines[at + 1..=last].join("\n");
    if ["Browsing transcript", "esc again", "rewind", "esc back"].iter().any(|w| below.contains(w)) {
        return None;
    }
    Some(rows[at].plain(1).trim().to_string())
}

/// 지금 자리의 허락 · 고르기 창 보기들
pub fn choices_of(pane: &str) -> Result<Vec<Choice>, String> {
    Ok(choices(&keep::screen(pane, true)?))
}

/// 지금 자리의 허락 · 고르기 창
pub fn window_of(pane: &str) -> Result<Option<Window>, String> {
    Ok(window(&keep::screen(pane, true)?))
}

/// 보기 n을 고른다 (채팅 보기의 허락 단추). 화면에서 같은 보기(번호 · 글)인지 보고, 커서를 ↑↓로 옮긴 뒤 옮겨진 것을 확인하고 Enter
pub fn pick(pane: &str, n: usize, text: &str) -> Result<(), String> {
    move_to(pane, n, text)?;
    keep::write(pane, "\r")
}

/// 묻는 창에 글을 직접 써서 답한다 (폰, 2026-12-21): 「Type something else」 보기(n)로 옮겨 글을 붙여 넣고, 그 보기가 쓴 글로 바뀐 것을
/// 본 뒤 Enter. 실제 Claude Code 2.1.352에서 이 순서로 답이 갔다. 칸이 한 줄이라 줄바꿈은 빈칸으로
pub fn pick_with(pane: &str, n: usize, text: &str, say: &str) -> Result<(), String> {
    let say = say.split_whitespace().collect::<Vec<_>>().join(" ");
    if say.is_empty() {
        return Err("보낼 글이 없어요".into());
    }
    move_to(pane, n, text)?;
    keep::write(pane, &format!("\x1b[200~{say}\x1b[201~"))?;
    let until = std::time::Instant::now() + Duration::from_secs(1);
    loop {
        std::thread::sleep(Duration::from_millis(60));
        if choices_of(pane)?.iter().any(|c| c.on && c.n == n && c.text != text) {
            return keep::write(pane, "\r");
        }
        if std::time::Instant::now() > until {
            return Err("글이 들어갔는지 확인하지 못했어요. 터미널에서 답해 주세요".into());
        }
    }
}

/// 화면에서 같은 보기(번호 · 글)인지 보고 커서를 ↑↓로 거기까지 옮긴다
fn move_to(pane: &str, n: usize, text: &str) -> Result<(), String> {
    let changed = || "허락 창이 바뀌었어요. 다시 확인해 주세요".to_string();
    let list = choices_of(pane)?;
    if !list.iter().any(|c| c.n == n && c.text == text) {
        return Err(changed());
    }
    let now = list.iter().find(|c| c.on).map(|c| c.n).ok_or_else(changed)?;
    let key = if n > now { "\x1b[B" } else { "\x1b[A" };
    for _ in 0..n.abs_diff(now) {
        keep::write(pane, key)?;
        std::thread::sleep(Duration::from_millis(25));
    }
    if n != now {
        let until = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            std::thread::sleep(Duration::from_millis(40));
            if choices_of(pane)?.iter().any(|c| c.on && c.n == n && c.text == text) {
                break;
            }
            if std::time::Instant::now() > until {
                return Err("보기를 옮기지 못했어요. 터미널에서 답해 주세요".into());
            }
        }
    }
    Ok(())
}

/// 허락 창에서 거절 (Esc = 「No, and tell Claude what to do differently」). 창이 이미 닫혔으면 보내지 않는다:
/// 일하는 중에 Esc가 가면 하던 일을 멈춘다
pub fn refuse(pane: &str) -> Result<(), String> {
    if choices_of(pane)?.is_empty() {
        return Err("허락 창이 이미 닫혔어요".into());
    }
    keep::write(pane, "\x1b")
}

/// 입력칸을 비운다 (맨 아래 줄 끝으로 가서 Ctrl+U). 키를 하나씩 조금 쉬며 넣는다: 한꺼번에 넣으면 키 하나로 읽을 수 있다
pub fn clear(pane: &str, rows: usize) -> Result<(), String> {
    for _ in 0..rows {
        keep::write(pane, "\x1b[B")?;
        std::thread::sleep(Duration::from_millis(8));
    }
    keep::write(pane, "\x05")?;
    std::thread::sleep(Duration::from_millis(8));
    for _ in 0..rows * 2 + 1 {
        keep::write(pane, "\x15")?;
        std::thread::sleep(Duration::from_millis(4));
    }
    Ok(())
}

/// 붙여 넣기 (괄호 붙여 넣기라 줄바꿈이 Enter가 되지 않는다). 한 줄짜리 `/명령` · `!명령`은 쳐 넣는다 (붙이면 명령이 아니라 글이 된다)
pub fn body(text: &str) -> String {
    let typed = !text.contains('\n') && (text.starts_with('/') || text.starts_with('!'));
    if typed {
        text.to_string()
    } else {
        format!("\x1b[200~{text}\x1b[201~")
    }
}

/// 보내기 (채팅 보기의 `agent_send`, 폰의 `say`): 글을 괄호 붙여넣기로 넣고 조금 뒤 Enter.
/// Codex는 입력칸(›)이 보이고 비어 있을 때만 보낸다 (`codex_input`: Esc 두 번 뒤의 대화 훑기에서는 Enter가 되감기다.
/// 쓰던 글은 Claude처럼 비우지 않는다: Codex 입력칸 지우기 키는 아직 시험하지 않았다).
/// Claude는 터미널 입력칸에 남은 글(채팅 입력칸으로 옮겨 왔던 것)을 비우고 보낸다 (같이 붙어 두 번 가지 않게).
/// `files`(폰이 보낸 사진, 2026-12-17 폰 점검 MP3)는 글보다 먼저 경로 하나씩 따로 붙여 넣는다: 맥 대화창에 그림을 끌어 놓을 때처럼
/// 그림 경로 하나만 붙여 넣으면 Claude · Codex가 그림으로 붙인다 (`[Image #N]`)
pub fn send(pane: &str, codex: bool, text: &str, files: &[String]) -> Result<(), String> {
    let text = text.replace("\r\n", "\n");
    if codex {
        match codex_input(&keep::screen(pane, true)?) {
            None => return Err("Codex 입력칸이 안 보여요 (대화 훑기 · 고르는 창). 터미널에서 확인해 주세요".into()),
            Some(t) if !t.is_empty() => {
                return Err("Codex 입력칸에 쓰던 글이 있어요. 터미널에서 보내거나 지운 뒤에 보내 주세요".into())
            }
            Some(_) => {}
        }
    } else if let Some(now) = input_of(pane)? {
        if now.pasted {
            return Err("터미널 입력칸에 붙여 넣은 글 · 그림이 있어요. 터미널에서 보내거나 지운 뒤에 보내 주세요".into());
        }
        if !now.text.is_empty() {
            clear(pane, now.rows)?;
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    for f in files {
        keep::write(pane, &format!("\x1b[200~{}\x1b[201~", shell_quote(f)))?;
        // 그림을 읽어 붙이는 동안 기다린다 (다음 붙여넣기가 그 앞에 끼지 않게)
        std::thread::sleep(Duration::from_millis(400));
    }
    if !text.is_empty() {
        keep::write(pane, &body(&if files.is_empty() { text } else { format!(" {text}") }))?;
        std::thread::sleep(Duration::from_millis(150));
    }
    keep::write(pane, "\r")
}

/// 셸이 한 낱말로 읽게 (맥 대화창에 끌어 놓을 때의 `shellQuote`와 같다)
fn shell_quote(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    for c in path.chars() {
        if c.is_whitespace() || "\\'\"()&;|<>$`!*?[]{}#~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// 입력칸을 이 글로 바꾼다 (채팅에서 쓰던 글을 터미널로). 붙여 넣은 글 · 그림이 접혀 있으면 지우지 않는다
pub fn replace(pane: &str, text: &str) -> Result<(), String> {
    let now = input_of(pane)?.ok_or("Claude 입력칸을 찾지 못했어요 (허락 · 고르기 창이 떠 있으면 거기서 답한 뒤에)")?;
    if now.pasted {
        return Err("터미널 입력칸에 붙여 넣은 글 · 그림이 있어서 바꾸지 않았어요".into());
    }
    if now.text == text {
        return Ok(());
    }
    if now.rows > MAX_ROWS {
        return Err("터미널 입력칸이 너무 길어서 바꾸지 않았어요".into());
    }
    if !now.text.is_empty() {
        clear(pane, now.rows)?;
    }
    if !text.is_empty() {
        std::thread::sleep(Duration::from_millis(30));
        keep::write(pane, &body(text))?;
    }
    // 화면이 바뀐 뒤에 돌아간다 (곧바로 채팅으로 돌아와 입력칸을 읽어도 바뀐 글이게)
    std::thread::sleep(Duration::from_millis(150));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 실제 Claude 화면처럼 그린 것을 키퍼처럼 기억했다가 `contents_formatted`로 꺼낸다
    fn screen(cols: u16, body: &str) -> String {
        let mut vt = vt100::Parser::new(NonZeroU16::new(20).unwrap(), NonZeroU16::new(cols).unwrap(), 0);
        vt.process(body.as_bytes());
        vt.screen().contents_formatted()
    }

    fn rule(n: usize) -> String {
        format!("\x1b[38;5;245m{}\x1b[39m", "─".repeat(n))
    }

    #[test]
    fn empty_input_with_dim_placeholder() {
        let s = screen(40, &format!("{}\r\n❯\u{a0}\x1b[2mTry \"refactor <filepath>\"\x1b[0m\r\n{}\r\n\r\n  ⏵⏵ auto mode on", rule(40), rule(40)));
        assert_eq!(read(&s), Some(Input { text: String::new(), rows: 1, pasted: false }));
    }

    #[test]
    fn gray_placeholder_is_not_text() {
        let s = screen(40, &format!("{}\r\n❯\u{a0}\x1b[38;5;240mTry \"refactor <filepath>\"\x1b[39m\r\n{}\r\n", rule(40), rule(40)));
        assert_eq!(read(&s).unwrap().text, "");
        let s = screen(40, &format!("{}\r\n❯\u{a0}\x1b[38;2;153;153;153mTry \"fix lint errors\"\x1b[39m\r\n{}\r\n", rule(40), rule(40)));
        assert_eq!(read(&s).unwrap().text, "");
        // 사람이 친 글 (기본 색 · 밝은 흰색 · 검정)
        let s = screen(40, &format!("{}\r\n❯\u{a0}\x1b[1;38;5;231m이것도\x1b[0m 고쳐\r\n{}\r\n", rule(40), rule(40)));
        assert_eq!(read(&s).unwrap().text, "이것도 고쳐");
        let s = screen(40, &format!("{}\r\n❯\u{a0}\x1b[38;2;0;0;0m검정 글\x1b[39m\r\n{}\r\n", rule(40), rule(40)));
        assert_eq!(read(&s).unwrap().text, "검정 글");
    }

    #[test]
    fn multi_line_input_keeps_inner_spaces_and_blank_lines() {
        let s = screen(40, &format!("응답 끝\r\n{}\r\n❯\u{a0}first line   hello\r\n\r\n  third line\r\n{}\r\n", rule(40), rule(40)));
        assert_eq!(read(&s), Some(Input { text: "first line   hello\n\nthird line".into(), rows: 3, pasted: false }));
    }

    #[test]
    fn joins_word_wrapped_line() {
        // 2026-12-16 실제 Claude(폭 100)가 접은 모양 그대로
        let first = "이건 아주 긴 한 줄짜리 입력이에요 단어 사이에 띄어쓰기가 있고 터미널 폭을 넘어가면 어떻게";
        let second = "접히는지 보려고 일부러 길게 쓰고 있어요 abcdefghijklmnopqrstuvwxyz0123456789 끝";
        let s = screen(100, &format!("{}\r\n❯\u{a0}{first}\r\n  {second}\r\n{}\r\n", rule(100), rule(100)));
        let got = read(&s).unwrap();
        assert_eq!(got.text, format!("{first} {second}"));
        assert_eq!(got.rows, 2);
    }

    #[test]
    fn short_lines_stay_separate() {
        let s = screen(60, &format!("{}\r\n❯\u{a0}L1 aaa\r\n  L2 bbb\r\n{}\r\n", rule(60), rule(60)));
        assert_eq!(read(&s).unwrap().text, "L1 aaa\nL2 bbb");
    }

    #[test]
    fn permission_menu_is_not_input() {
        let s = screen(50, &format!("{}\r\n Bash command\r\n   npm run build\r\n Do you want to proceed?\r\n ❯ 1. Yes\r\n   2. No\r\n", rule(50)));
        assert_eq!(read(&s), None);
        let s = screen(50, " ❯ No, exit\r\n   Yes, I trust this folder\r\n");
        assert_eq!(read(&s), None);
    }

    #[test]
    fn reads_permission_choices() {
        let s = screen(
            60,
            &format!(
                "{}\r\n Bash command\r\n\r\n   touch a.txt\r\n\r\n Do you want to proceed?\r\n ❯ 1. Yes\r\n   2. Yes, and don't ask again for touch commands in\r\n      /tmp/x\r\n   3. No, and tell Claude what to do differently (esc)\r\n\r\n Esc to cancel · Tab to amend\r\n",
                rule(60)
            ),
        );
        let c = choices(&s);
        assert_eq!(c.len(), 3);
        assert_eq!(c[0], Choice { n: 1, text: "Yes".into(), on: true, note: String::new() });
        assert_eq!(c[1].text, "Yes, and don't ask again for touch commands in /tmp/x");
        assert_eq!(c[2], Choice { n: 3, text: "No, and tell Claude what to do differently (esc)".into(), on: false, note: String::new() });
        // 2026-12-17 Claude Code 2.1.351 (tmux 폭 110)에서 찍은 모양: 커서 뒤가 NBSP, 긴 보기는 접혀 있다
        let s = screen(
            80,
            " Do you want to proceed?\r\n ❯\u{a0}1. Yes\r\n   2. Yes, and always allow access to /private/tmp/p1test from this\r\n      project\r\n   3. Yes, and switch to auto mode · auto mode handles these prompts for you\r\n   4. No\r\n\r\n tab to amend · ctrl+x r to report unwanted prompt · esc to cancel\r\n",
        );
        let c = choices(&s);
        assert_eq!(c.iter().map(|c| c.n).collect::<Vec<_>>(), [1, 2, 3, 4]);
        assert_eq!(c[1].text, "Yes, and always allow access to /private/tmp/p1test from this project");
        assert_eq!(c[3], Choice { n: 4, text: "No".into(), on: false, note: String::new() });
        // 커서를 옮긴 뒤 · 보기가 둘인 창 · Codex(›)
        let s = screen(50, " Do you want to proceed?\r\n   1. Yes\r\n ❯ 2. No\r\n");
        assert_eq!(choices(&s).iter().find(|c| c.on).map(|c| c.n), Some(2));
        let s = screen(60, "  Allow command?\r\n› 1. Yes, proceed (y)\r\n  2. No, and tell Codex what to do differently (esc)\r\n");
        assert_eq!(choices(&s)[0], Choice { n: 1, text: "Yes, proceed (y)".into(), on: true, note: String::new() });
    }

    /// 2026-12-21 Claude Code 2.1.352 (tmux 폭 100)에서 찍은 창들: 머리 · 설명 · 점선 사이의 명령 · 물음 · 보기
    fn asks(body: &str) -> Window {
        window(&screen(100, &format!("⏺ 앞 대화\r\n\r\n{}\r\n{}", rule(100), body.replace('\n', "\r\n")))).expect("창")
    }

    #[test]
    fn reads_what_a_permission_window_asks() {
        let dash = "╌".repeat(100);
        let proceed = " Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n tab to amend · esc to cancel";
        // 폭에 맞춰 접힌 명령: 접힌 자리의 빈칸은 다음 줄 앞에 남아 있다. 설명(Claude가 쓴 말)은 명령이 아니다
        let w = asks(&format!(
            " \x1b[1mBash command\x1b[0m\n \x1b[38;5;240m빌드 돌리기\x1b[39m\n\n{dash}\n \x1b[2m│ \x1b[0mmkdir -p out && touch out/a.txt out/b.txt && printf \"%s\\n\" one two three four five six seven\n \x1b[2m│  \x1b[0meight nine ten > out/numbers.txt\n{dash}\n\n{proceed}"
        ));
        let cmd = "mkdir -p out && touch out/a.txt out/b.txt && printf \"%s\\n\" one two three four five six seven eight nine ten > out/numbers.txt";
        assert_eq!(w.asked, Asked { what: String::new(), text: cmd.into(), mono: true });
        assert_eq!((w.choices.len(), w.free, w.multi), (2, None, false));
        // 여러 줄 명령은 줄 그대로
        let w = asks(&format!(" Bash command\n 빈 파일 만들기\n\n{dash}\n │ touch x1.txt\n │ touch x2.txt\n{dash}\n\n{proceed}"));
        assert_eq!(w.asked.text, "touch x1.txt\ntouch x2.txt");
        // 팀원이 부른 허락 (팀장의 대화 기록에는 명령이 없다)
        let w = asks(&format!(
            " Bash command · from the general-purpose agent                   ctrl+x r to report unwanted prompt\n Create from-helper.txt\n\n{dash}\n touch from-helper.txt\n{dash}\n\n{proceed}"
        ));
        assert_eq!(w.asked, Asked { what: String::new(), text: "touch from-helper.txt".into(), mono: true });
        // 파일 고치기 · 폴더 밖 읽기 · 웹
        let w = asks(&format!(
            " Edit file\n memo.md\n\n{dash}\n 1  첫 줄\n 2 -둘째 줄\n 2 +바꾼 줄\n{dash}\n\n Do you want to make this edit to memo.md?\n ❯ 1. Yes\n   2. No\n"
        ));
        assert_eq!(w.asked, Asked { what: "파일 고치기".into(), text: "memo.md".into(), mono: true });
        let w = asks(&format!(" Read file\n\n{dash}\n Read(/private/etc/hosts)\n{dash}\n\n{proceed}"));
        assert_eq!(w.asked, Asked { what: "파일 읽기".into(), text: "/private/etc/hosts".into(), mono: true });
        let w = asks(&format!(
            " Fetch · from the web-fetch agent\n Claude wants to fetch content from example.com\n\n{dash}\n url: https://example.com/\n │ prompt: 제목만\n{dash}\n\n Do you want to allow Claude to fetch this content?\n ❯ 1. Yes\n   2. No\n"
        ));
        assert_eq!(w.asked, Asked { what: "웹 열기".into(), text: "https://example.com/".into(), mono: true });
        // 2.1.351까지의 모양 (점선 없음): 명령과 설명이 같이 보인다
        let w = asks(&format!(" Bash command\n\n   npm run build\n   빌드 돌리기\n\n{proceed}"));
        assert!(w.asked.mono && w.asked.text.starts_with("npm run build\n"), "{:?}", w.asked);
        // Codex는 가로줄이 없다: 무엇인지는 대화 기록에서
        let s = screen(60, "  Allow command?\r\n› 1. Yes, proceed (y)\r\n  2. No (esc)\r\n");
        assert_eq!(window(&s).unwrap().asked, Asked::default());
    }

    #[test]
    fn reads_question_windows() {
        // 고르는 창: 물음, 보기마다 흐린 설명, 맨 끝은 직접 쓰는 칸(이름까지 흐리다)
        let q = " \x1b[1mAsk \x1b[0m\x1b[38;5;240m· \x1b[39m저장 위치\n\n  저장 위치를 어디로 할까요?\n  \x1b[38;5;27m❯ \x1b[38;5;240m1. \x1b[38;5;27m이 맥에만\x1b[39m\n\x1b[38;5;27m       \x1b[38;5;240m이 컴퓨터 안에만 저장해요.\x1b[39m\n    \x1b[38;5;240m2. \x1b[39m서버에\n       \x1b[38;5;240m여러 기기에서 봐요.\x1b[39m\n    \x1b[38;5;240m3. Type something else\x1b[39m\n\n  \x1b[38;5;240m↑/↓ to navigate · enter to select · esc to cancel\x1b[39m";
        let w = asks(q);
        assert_eq!(w.asked, Asked { what: String::new(), text: "저장 위치를 어디로 할까요?".into(), mono: false });
        assert_eq!((w.free, w.multi), (Some(3), false));
        assert_eq!((w.choices[0].text.as_str(), w.choices[0].note.as_str()), ("이 맥에만 이 컴퓨터 안에만 저장해요.", "이 컴퓨터 안에만 저장해요."));
        assert_eq!(w.choices[1].note, "여러 기기에서 봐요.");
        // 여럿 고르기는 터미널에서 (번호 없는 Submit 줄까지 내려가야 한다)
        let w = asks(" Ask  색 ✔   화면   Submit\n\n  어떤 화면에 넣을까요?\n  ❯ 1. [✔] 목록\n    2. [ ] 대화\n    3. [ ] Type something else\n       Next\n\n  ↑/↓ to navigate · space to toggle · esc to cancel");
        assert_eq!((w.free, w.multi, w.asked.text.as_str()), (None, true, "어떤 화면에 넣을까요?"));
        // 여러 물음의 마지막 「Submit」 칸: 고른 것들이 물음 자리에
        let w = asks(" Ask  색 ✔   화면 ✔   Submit\n\n  색:    빨강\n  화면:  목록\n\n  ❯ 1. Submit answers\n    2. Cancel\n\n  ↑/↓ to navigate · enter to select · esc to cancel");
        assert_eq!(w.asked.text, "색:    빨강\n화면:  목록");
        assert_eq!((w.choices[0].text.as_str(), w.free), ("Submit answers", None));
    }

    #[test]
    fn reads_the_codex_composer() {
        // 2026-12-17 Codex 0.165.0 (tmux)에서 본 모양: 쉼 · 글을 친 채 · 일하는 중 · Esc 한 번 · 두 번 · 허락 창
        let idle = screen(90, "  >_ OpenAI Codex (v0.165.0)\r\n\r\n› \x1b[2mAsk Codex to do anything\x1b[0m\r\n\r\n  GPT-5.6-Luna medium · ~\r\n  ? for shortcuts");
        assert_eq!(codex_input(&idle).as_deref(), Some(""));
        let typed = screen(90, "› hello there\r\n\r\n  GPT-5.6-Luna medium · ~");
        assert_eq!(codex_input(&typed).as_deref(), Some("hello there"));
        let working = screen(90, "› 1+1?\r\n\r\n• Working (4s • esc to interrupt)\r\n\r\n› \r\n  ? for shortcuts");
        assert_eq!(codex_input(&working).as_deref(), Some(""));
        let esc = screen(90, "› \x1b[2mAsk Codex to do anything\x1b[0m\r\n  GPT-5.6-Luna medium · ~ · Calculate 1+1\r\n  esc again to edit previous message");
        assert_eq!(codex_input(&esc), None);
        let browse = screen(90, "› \x1b[2mAsk Codex to do anything\x1b[0m\r\n  Browsing transcript · ↑↓/jk scroll · ←→/hl prompts · ⌃t details · ↵ rewind · esc back");
        assert_eq!(codex_input(&browse), None);
        let allow = screen(90, "  Allow command?\r\n  $ date\r\n› 1. Yes\r\n  2. No");
        assert_eq!(codex_input(&allow), None);
    }

    #[test]
    fn numbered_text_is_not_a_menu() {
        // 입력칸이 보이면 허락 창이 아니다 (입력칸에 번호 목록을 쓰는 중)
        let s = screen(40, &format!("{}\r\n❯\u{a0}1. 이렇게 쓴 글\r\n  2. 둘째\r\n{}\r\n", rule(40), rule(40)));
        assert!(choices(&s).is_empty());
        // 답에 든 번호 목록 (커서가 없다)
        assert!(choices(&screen(40, "고칠 곳:\r\n1. 하나\r\n2. 둘\r\n")).is_empty());
        // 1번이 없다
        assert!(choices(&screen(40, " ❯ 2. 둘\r\n   3. 셋\r\n")).is_empty());
    }

    #[test]
    fn marks_folded_paste() {
        let s = screen(50, &format!("{}\r\n❯\u{a0}이거 봐줘 [Pasted text #1 +40 lines]\r\n{}\r\n", rule(50), rule(50)));
        assert!(read(&s).unwrap().pasted);
    }

    #[test]
    fn typed_commands_are_not_pasted() {
        assert_eq!(body("/compact"), "/compact");
        assert_eq!(body("!ls"), "!ls");
        assert_eq!(body("고쳐줘"), "\x1b[200~고쳐줘\x1b[201~");
        assert_eq!(body("/a\nb"), "\x1b[200~/a\nb\x1b[201~");
    }
}

#[cfg(test)]
mod real {
    /// tmux로 찍은 진짜 Claude · Codex 화면 (`tmux capture-pane -p -e`, 줄 끝에 \r을 붙여서): GGL_PROMPT_SCREEN=<파일>
    #[test]
    #[ignore]
    fn reads_a_captured_screen() {
        let path = std::env::var("GGL_PROMPT_SCREEN").expect("GGL_PROMPT_SCREEN");
        let text = std::fs::read_to_string(path).unwrap();
        println!("{:?}", super::read(&text));
        println!("{:#?}", super::window(&text));
        println!("Codex 입력칸 {:?}", super::codex_input(&text));
    }
}
