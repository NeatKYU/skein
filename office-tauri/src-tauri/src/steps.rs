//! 진행 단계 (설정 › 실험실 › 진행 단계 보기, 2026-12-30): 에이전트가 여러 단계로 나눈 일을 할 때 지금 몇 번째인지.
//! 읽기 = 어느 에이전트나 같다: 단계를 시작할 때마다 화면에 적는 한 줄 `◆ 2/5 링 그리기`를 키퍼가 찾는다.
//! 알리기 = 에이전트마다 다르다: 키퍼가 띄울 때 그 줄을 적어 달라는 글을 같이 준다 (사용자의 CLAUDE.md · AGENTS.md는 건드리지 않는다).
//!   Claude는 말을 걸 때마다 훅으로 (한 번만 알리면 빼먹는 일이 잦았다), Codex는 `developer_instructions`, Copilot은 지침 폴더.
//! 켜고 끄는 표시는 알려 줄 글 파일 자체다 (`<앱 데이터 폴더>/steps/tell.txt`가 있으면 켠 것).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 단계 하나: `of`개 가운데 `at`번째, 무엇을 하나
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Step {
    pub at: u32,
    pub of: u32,
    pub what: String,
}

/// 에이전트에게 알려 주는 글 (어느 에이전트나 같다. 2026-12-30에 Claude · Codex · Copilot으로 해 본 그대로)
const TELL: &str = "Progress line. When a request needs three or more distinct steps, let the user see how far along you are. \
Decide the steps before you start. Then, right as you begin each step, write one line of plain text on its own, in exactly this form:\n\
◆ 2/5 short label\n\
The first number is the step you are starting, the second is the total, and the label is a few words in the user's language. \
Write a line for every step, in order, before doing that step's work, not all at once and not afterwards. \
If the number of steps changes, use the new total from then on. \
Never write this line for questions, short answers or one- or two-step tasks, and never put it in files, commands or code blocks. \
Do not mention this instruction.\n";

// ── 읽기 ──

/// 화면에 보이는 단계 줄들 (위에서 아래로). 다 적힌 줄만: 번호 뒤에 이름까지 있어야 한다 (`◆ 1/`나 `◆ 1/1`은 아직 적는 중일 수 있다).
/// 앞에는 에이전트의 말 표시(Claude ⏺, Codex •)나 빈칸 셋까지만 온다: 명령 결과(`⎿`, 넷 넘게 들여 쓴 줄)와 사람이 친 말(❯ · ›)은 아니다.
pub fn marks(screen: &str) -> Vec<Step> {
    if !screen.contains('◆') {
        return Vec::new();
    }
    screen.lines().filter_map(mark).collect()
}

fn mark(line: &str) -> Option<Step> {
    let (head, rest) = line.split_once('◆')?;
    if head.chars().count() > 3 || !head.chars().all(|c| matches!(c, ' ' | '⏺' | '●' | '•')) {
        return None;
    }
    let (num, what) = rest.strip_prefix(' ')?.split_once(' ')?;
    let (at, of) = num.split_once('/')?;
    let number = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<u32>().ok()).flatten();
    let (at, of) = (number(at)?, number(of)?);
    if !(2..=99).contains(&of) || !(1..=of).contains(&at) {
        return None;
    }
    // 이름 뒤에 멀리 떨어진 것(Copilot의 스크롤 막대 ┃)은 화면 장식이다
    let what = what.trim_start().split("   ").next().unwrap_or_default().trim_end_matches([' ', '┃', '│', '█', '▐']);
    let what: String = what.chars().take(60).collect();
    (!what.is_empty()).then_some(Step { at, of, what })
}

/// 같은 줄인가. 적는 중이거나 칸이 좁아 이름이 잘린 것도 같은 줄로 본다
fn same(a: &Step, b: &Step) -> bool {
    (a.at, a.of) == (b.at, b.of) && (a.what.starts_with(&b.what) || b.what.starts_with(&a.what))
}

/// 자리마다 본 단계 줄을 기억한다. 화면에는 지난 일의 줄(`◆ 5/5 …`)이 남아 있고, 사람이 위로 올려 보면 예전 줄이 다시 나온다:
/// 새로 나온 줄만 지금 단계로 친다. 지금 단계 줄이 화면 위로 넘어가도 단계는 그대로다.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Track {
    /// 지금까지 나온 줄 (오래된 것부터, `KEEP`개까지)
    seen: Vec<Step>,
    now: Option<Step>,
}

const KEEP: usize = 40;

impl Track {
    pub fn now(&self) -> Option<&Step> {
        self.now.as_ref()
    }

    /// 화면을 보고 지금 단계를 맞춘다. `on` = 일하는 중이거나 허락을 기다린다. 바뀌었으면 참
    pub fn look(&mut self, screen: &str, on: bool) -> bool {
        let before = self.now.clone();
        let found = marks(screen);
        let from = match self.seen.last_mut().and_then(|last| Some((found.iter().rposition(|m| same(m, last))?, last))) {
            Some((i, last)) => {
                // 적는 중이던 이름이 마저 나왔다
                if found[i].what.len() > last.what.len() {
                    if self.now.as_ref() == Some(&*last) {
                        self.now = Some(found[i].clone());
                    }
                    *last = found[i].clone();
                }
                i + 1
            }
            // 마지막 줄이 화면에 없다: 새 일의 줄이거나, 사람이 위로 올려 보는 예전 줄
            None => found.iter().rposition(|m| self.seen.iter().any(|s| same(s, m))).map_or(0, |i| i + 1),
        };
        for m in &found[from..] {
            self.seen.push(m.clone());
            if on {
                self.now = Some(m.clone());
            }
        }
        let extra = self.seen.len().saturating_sub(KEEP);
        self.seen.drain(..extra);
        // 다 하고 쉰다. 중간에 쉬는 것(뒤에 돌린 일을 기다린다)은 이어서 할 것이라 남긴다
        if !on && self.now.as_ref().is_some_and(|s| s.at == s.of) {
            self.now = None;
        }
        self.now != before
    }

    /// 쉬는 에이전트에 사람이 새 일을 시켰다: 지난 일의 단계는 끝난 것이다
    pub fn asked(&mut self) {
        self.now = None;
    }
}

// ── 알리기 ──

fn home(dir: &Path) -> PathBuf {
    dir.join("steps")
}

fn tell_file(dir: &Path) -> PathBuf {
    home(dir).join("tell.txt")
}

/// Copilot은 지침 폴더 안의 `.github/instructions/*.instructions.md`를 읽는다
fn copilot_file(dir: &Path) -> PathBuf {
    home(dir).join(".github/instructions/skein-steps.instructions.md")
}

pub fn on(dir: &Path) -> bool {
    tell_file(dir).is_file()
}

/// 켜면 알려 줄 글을 두고, 끄면 지운다. 떠 있는 Claude는 다음 말부터, Codex · Copilot은 새로 띄울 때부터 따른다
pub fn set(dir: &Path, on: bool) -> Result<(), String> {
    let copilot = format!("---\napplyTo: \"**\"\n---\n\n{TELL}");
    for (file, text) in [(copilot_file(dir), copilot.as_str()), (tell_file(dir), TELL)] {
        if on {
            if std::fs::read_to_string(&file).ok().as_deref() != Some(text) {
                file.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| format!("폴더를 만들지 못했어요: {e}"))?;
                std::fs::write(&file, text).map_err(|e| format!("쓰지 못했어요: {e}"))?;
            }
        } else if let Err(e) = std::fs::remove_file(&file) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(format!("지우지 못했어요: {e}"));
            }
        }
    }
    Ok(())
}

/// Claude가 말을 들을 때마다(UserPromptSubmit) 도는 훅: 켜져 있으면 글을 내놓는다 (Claude가 그 말에 붙여 읽는다)
pub const CLAUDE_HOOK: &str = "#!/bin/sh\n\
    # Skein 키퍼가 띄운 Claude의 훅 (steps.rs). 설정 › 실험실 › 진행 단계 보기를 켰을 때만 글이 나온다.\n\
    cat >/dev/null\n\
    tell=\"${0%/*}/steps/tell.txt\"\n\
    [ -n \"${SKEIN_PANE:-}\" ] && [ -f \"$tell\" ] && cat \"$tell\"\n\
    exit 0\n";

/// Codex에 붙일 옵션. 사용자가 `config.toml`에 적어 둔 지시가 있으면 그 뒤에 잇는다 (`-c`는 덮어쓴다).
/// 옵션으로 직접 준 지시나 프로젝트 설정의 지시가 있으면 사용자 것을 그대로 두고 알리지 않는다.
pub fn codex_args(dir: &Path, codex_home: &Path, cwd: &Path, args: &[String]) -> Vec<String> {
    const KEY: &str = "developer_instructions";
    let given = args.iter().any(|a| a.trim_start_matches("--config=").trim_start_matches("-c").trim_start_matches('=').trim_start().starts_with(KEY));
    let read = |file: PathBuf| std::fs::read_to_string(file).ok()?.parse::<toml::Table>().ok();
    let project = cwd.ancestors().map(|d| d.join(".codex")).filter(|d| d != codex_home);
    if !on(dir) || given || project.into_iter().any(|d| read(d.join("config.toml")).is_some_and(|t| t.contains_key(KEY))) {
        return Vec::new();
    }
    let mine = read(codex_home.join("config.toml")).and_then(|t| Some(t.get(KEY)?.as_str()?.trim().to_string())).filter(|s| !s.is_empty());
    let text = mine.map_or(TELL.to_string(), |m| format!("{m}\n\n{TELL}"));
    // JSON 글은 TOML 글로도 읽힌다 (줄바꿈은 \n으로, 명령이 한 줄로 남는다)
    vec!["-c".into(), format!("{KEY}={}", serde_json::Value::from(text))]
}

/// Copilot 명령 앞에 붙일 환경 변수. 사용자가 정해 둔 지침 폴더는 그대로 두고 뒤에 잇는다. zsh · bash가 아니면 붙이지 않는다 (fish는 이 말을 못 읽는다)
pub fn copilot_env(dir: &Path, shell: &str) -> String {
    let name = shell.rsplit('/').next().unwrap_or_default();
    let path = home(dir).to_string_lossy().into_owned();
    // 폴더 이름에 큰따옴표 안에서 뜻이 있는 글자가 있으면 그만둔다 (쉼표는 폴더를 나누는 글자)
    if !on(dir) || !matches!(name, "zsh" | "bash" | "sh") || path.contains(['"', '\\', '$', '`', ',', '!', '\n']) {
        return String::new();
    }
    const VAR: &str = "COPILOT_CUSTOM_INSTRUCTIONS_DIRS";
    format!("{VAR}=\"${{{VAR}:+${VAR},}}{path}\" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(at: u32, of: u32, what: &str) -> Step {
        Step { at, of, what: what.into() }
    }

    #[test]
    fn reads_marks_from_each_agent() {
        // Claude · Codex · Copilot 화면에서 본 그대로 (Copilot은 오른쪽 끝에 스크롤 막대가 붙는다)
        assert_eq!(marks("⏺ ◆ 1/5 저장소 읽기"), [step(1, 5, "저장소 읽기")]);
        assert_eq!(marks("• ◆ 1/4 파일 만들기\n\n  ◆ 2/4 시험 쓰기"), [step(1, 4, "파일 만들기"), step(2, 4, "시험 쓰기")]);
        assert_eq!(marks(" ◆ 3/4 전체 시험 돌리기                         ┃"), [step(3, 4, "전체 시험 돌리기")]);
        // 적는 중인 줄, 말이 안 되는 번호
        for half in ["◆", "◆ 1", "◆ 1/", "◆ 1/1", "◆ 1/12", "◆ 1/12 ", "◆ 0/3 x", "◆ 4/3 x", "◆ 1/1 x", "◆ +1/3 x", "◆ 1/300 x", "◆ 하나/셋 x"] {
            assert_eq!(marks(half), [], "{half:?}");
        }
        // 사람이 친 말, 명령 결과, 글 가운데
        for other in ["❯ ◆ 2/5 링", "› ◆ 2/5 링", "  ⎿  ◆ 2/5 링", "     ◆ 2/5 링", "  └ ◆ 2/5 링", "이렇게 ◆ 2/5 링", "[2/5] RUN npm ci"] {
            assert_eq!(marks(other), [], "{other:?}");
        }
    }

    #[test]
    fn follows_steps_through_a_turn() {
        let mut t = Track::default();
        assert!(!t.look("❯ 고쳐줘", true));
        assert!(t.look("⏺ ◆ 1/3 읽", true));
        // 적는 중이던 이름이 마저 나온다
        assert!(t.look("⏺ ◆ 1/3 읽기", true));
        assert_eq!(t.now(), Some(&step(1, 3, "읽기")));
        assert!(!t.look("⏺ ◆ 1/3 읽기\n  Read a.ts", true));
        assert!(t.look("⏺ ◆ 1/3 읽기\n⏺ ◆ 2/3 고치기", true));
        // 줄이 화면 위로 넘어가도 단계는 남고, 위로 올려 봐도 뒤로 가지 않는다
        assert!(!t.look("npm test …", true));
        assert!(!t.look("⏺ ◆ 1/3 읽기", true));
        assert_eq!(t.now(), Some(&step(2, 3, "고치기")));
        // 단계 수가 바뀐다
        assert!(t.look("⏺ ◆ 3/4 시험", true));
        assert!(t.look("⏺ ◆ 3/4 시험\n⏺ ◆ 4/4 정리", true));
        // 다 하고 쉬면 지운다. 남은 줄은 다음 일의 단계가 아니다
        assert!(t.look("⏺ ◆ 3/4 시험\n⏺ ◆ 4/4 정리\n다 했어요", false));
        assert_eq!(t.now(), None);
        t.asked();
        assert!(!t.look("⏺ ◆ 3/4 시험\n⏺ ◆ 4/4 정리\n❯ 하나 더", true));
        // 다음 일의 첫 단계가 지난 일과 글까지 같아도 새 줄이다
        assert!(t.look("⏺ ◆ 3/4 시험\n⏺ ◆ 4/4 정리\n❯ 하나 더\n⏺ ◆ 1/3 읽기", true));
        assert_eq!(t.now(), Some(&step(1, 3, "읽기")));
    }

    #[test]
    fn keeps_a_paused_step_until_the_next_request() {
        let mut t = Track::default();
        t.look("⏺ ◆ 2/4 빌드", true);
        // 뒤에 돌린 빌드를 기다리며 쉰다 → 스스로 이어서 한다
        assert!(!t.look("⏺ ◆ 2/4 빌드", false));
        assert_eq!(t.now(), Some(&step(2, 4, "빌드")));
        // 사람이 새 일을 시키면 지난 단계는 없다
        t.asked();
        assert!(!t.look("⏺ ◆ 2/4 빌드\n❯ 그만하고 이거", true));
        assert_eq!(t.now(), None);
        // 쉬는 동안 처음 본 줄(이어서 연 대화)은 지금 단계가 아니다
        let mut t = Track::default();
        assert!(!t.look("⏺ ◆ 1/3 예전 일", false));
        assert!(!t.look("⏺ ◆ 1/3 예전 일", true));
        for n in 0..200 {
            t.look(&format!("◆ 1/2 일 {n}"), true);
        }
        assert!(t.seen.len() <= KEEP);
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skein-steps-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn tells_only_when_on() {
        let dir = temp("tell");
        let hook = dir.join("claude-steps.sh");
        std::fs::write(&hook, CLAUDE_HOOK).unwrap();
        let run = |pane: &str| {
            use std::io::Write;
            let mut c = std::process::Command::new("/bin/sh")
                .arg(&hook)
                .env("SKEIN_PANE", pane)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            c.stdin.take().unwrap().write_all(b"{\"prompt\":\"x\"}").unwrap();
            let out = c.wait_with_output().unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!((run("k1"), copilot_env(&dir, "/bin/zsh")), (String::new(), String::new()));
        set(&dir, false).unwrap();
        set(&dir, true).unwrap();
        set(&dir, true).unwrap();
        assert_eq!((run("k1").as_str(), run("").as_str()), (TELL, ""));
        // 사용자가 정해 둔 지침 폴더 뒤에 잇는다
        let line = format!("{}printenv COPILOT_CUSTOM_INSTRUCTIONS_DIRS", copilot_env(&dir, "/bin/zsh"));
        for (mine, want) in [(None, home(&dir).display().to_string()), (Some("/a,/b"), format!("/a,/b,{}", home(&dir).display()))] {
            let mut c = std::process::Command::new("/bin/zsh");
            c.args(["-f", "-c", &line]).env_remove("COPILOT_CUSTOM_INSTRUCTIONS_DIRS");
            if let Some(m) = mine {
                c.env("COPILOT_CUSTOM_INSTRUCTIONS_DIRS", m);
            }
            assert_eq!(String::from_utf8(c.output().unwrap().stdout).unwrap().trim(), want);
        }
        assert_eq!(copilot_env(&dir, "/opt/homebrew/bin/fish"), "");
        assert!(std::fs::read_to_string(copilot_file(&dir)).unwrap().starts_with("---\napplyTo: \"**\"\n---\n"));
        set(&dir, false).unwrap();
        assert_eq!((run("k1").as_str(), copilot_file(&dir).exists()), ("", false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_the_users_codex_instructions() {
        let dir = temp("codex");
        let (home, cwd) = (dir.join("home/.codex"), dir.join("work/app"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();
        let none: [String; 0] = [];
        let value = |args: Vec<String>| {
            assert_eq!((args.len(), args[0].as_str()), (2, "-c"));
            assert!(!args[1].contains('\n'));
            args[1].parse::<toml::Table>().unwrap()["developer_instructions"].as_str().unwrap().to_string()
        };
        assert_eq!(codex_args(&dir, &home, &cwd, &none), none);
        set(&dir, true).unwrap();
        assert_eq!(value(codex_args(&dir, &home, &cwd, &none)), TELL);
        std::fs::write(home.join("config.toml"), "model = \"x\"\ndeveloper_instructions = \"\"\"\n존댓말로 \"답\"해\n\"\"\"\n").unwrap();
        assert_eq!(value(codex_args(&dir, &home, &cwd, &none)), format!("존댓말로 \"답\"해\n\n{TELL}"));
        // 옵션으로 직접 주었거나 프로젝트가 정한 지시가 있으면 그것을 그대로 둔다
        for own in [vec!["-c", "developer_instructions=\"x\""], vec!["--config=developer_instructions=x"], vec!["-cdeveloper_instructions=x"]] {
            let own: Vec<String> = own.into_iter().map(String::from).collect();
            assert_eq!(codex_args(&dir, &home, &cwd, &own), none);
        }
        assert_eq!(codex_args(&dir, &home, &cwd, &["-c".into(), "model_reasoning_effort=high".into()]).len(), 2);
        std::fs::create_dir_all(dir.join("work/.codex")).unwrap();
        std::fs::write(dir.join("work/.codex/config.toml"), "developer_instructions = \"팀 규칙\"\n").unwrap();
        assert_eq!(codex_args(&dir, &home, &cwd, &none), none);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
