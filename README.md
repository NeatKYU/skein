<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="office-tauri/src/assets/logo-dark-128.png">
  <img src="office-tauri/src/assets/logo-128.png" width="80" align="middle" alt="">
</picture>
&nbsp;&nbsp;
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="office-tauri/src/assets/wordmark-dark.svg">
  <img src="office-tauri/src/assets/wordmark.svg" height="56" align="middle" alt="Skein">
</picture>

## 에이전트 열 명을 부려도, 창은 하나

Claude Code · Codex를 비롯한 코딩 에이전트 24종을 프로젝트마다 띄우고,<br>
누가 일하고 누가 나를 기다리는지 한눈에 보고, 맡은 업무를 대화로 바로 시키는 macOS 앱.<br>
**앱을 꺼도, 뒤에서 도는 키퍼를 `kill -9`로 죽여도 에이전트는 하던 일을 계속해요.**

<sub>skein은 실타래예요. 에이전트 · 파일 · 편집기 · 깃을 한데 모으되, 로고의 세 가닥처럼 엉키지 않게.</sub>

[![macOS](https://img.shields.io/badge/macOS-000000?logo=apple&logoColor=white)](#설치) [![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app) [![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)](https://www.rust-lang.org) [![React 18](https://img.shields.io/badge/React-18-61DAFB?logo=react&logoColor=black)](https://react.dev) [![폰 앱 Flutter](https://img.shields.io/badge/%ED%8F%B0%20%EC%95%B1-Flutter-02569B?logo=flutter&logoColor=white)](#폰-앱-설치)

[왜 Skein인가](#왜-skein인가) · [기능](#기능) · [설치](#설치) · [처음 써 보기](#처음-써-보기) · [단축키](#단축키) · [구조](#구조) · [개발](#개발)

</div>

<br>

<div align="center">
<table>
  <tr>
    <td align="center" width="25%"><h3>13MB</h3><sub>설치 크기<br>Orca의 50분의 1</sub></td>
    <td align="center" width="25%"><h3>146MB</h3><sub>메모리<br>Orca의 6분의 1</sub></td>
    <td align="center" width="25%"><h3>0.13%</h3><sub>가만히 둔 CPU<br>Orca보다 24배 적게</sub></td>
    <td align="center" width="25%"><h3>kill -9</h3><sub>앱도 키퍼도 죽여 봐요<br>에이전트는 살아 있어요</sub></td>
  </tr>
</table>
</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/skein/main-dark.webp">
  <img src="assets/skein/main-light.webp" alt="Skein 한 화면: 왼쪽은 프로젝트별 에이전트 목록, 가운데는 고른 에이전트와의 대화, 맨 아래는 일하는 중 말풍선">
</picture>

<p align="center"><sub>왼쪽에서 에이전트를 고르면 가운데에서 바로 대화해요. 링이 빛나면 일하는 중, 빨간 점은 허락을 기다리는 중, 청록 점은 끝내고 보고를 기다리는 중.</sub></p>

## 왜 Skein인가

같은 일을 하는 [Orca](https://github.com/stablyai/orca)(Electron 앱), [herdr](https://github.com/herdrdev/herdr)(터미널 안에서 도는 TUI)와
같은 맥, 같은 조건으로 붙여 봤어요.

| | **Skein** | Orca 1.4.304 | herdr 0.9.5 |
|---|---|---|---|
| 설치 크기 | **12.6MB** | 649MB (52배) | 22MB + 터미널 앱 |
| 메모리, 프로젝트 하나를 연 채 가만히 | **146MB** | 880MB (6.0배) | 16MB + 터미널 앱 |
| 메모리, 터미널 4개를 띄운 채 | **176MB** | 975MB (5.5배) | 17MB + 터미널 앱 |
| CPU, 가만히 둔 60초 평균 | **0.13%** | 3.2% | 0.6% |
| CPU, 터미널 4개 60초 평균 | **0.03%** | 1.8% | 0.6% |
| 앱을 강제로 끄면 | 계속 돎 | 계속 돎 | 계속 돎 |
| 뒤에서 터미널을 쥔 프로세스까지 죽으면 | **계속 돎** | 꺼짐 | 꺼짐 |

- **Electron 없이, Rust와 macOS WebKit으로.** Chromium을 통째로 싣고 다니지 않아요. 키퍼 · 홀더 · 폰 브리지를 다 넣고도 12.6MB, 내려받는 파일은 6MB예요.
- **가만히 있으면 정말 가만히.** 바뀐 게 있을 때만 다시 그리고, 상태 링의 맥박 빛은 macOS Core Animation이 돌려서 CPU를 거의 안 써요.
- **무엇이 죽어도 에이전트는 살아요.** 자리마다 1.2MB짜리 홀더가 터미널을 쥐고 있어서, 앱과 키퍼를 둘 다 `kill -9`로 꺼도 에이전트는 하던 일을 계속해요.
  같은 시험에서 Orca와 herdr의 터미널은 꺼졌어요. Skein을 새 판으로 다시 깔 때도 에이전트는 그대로예요.
- **내 설정은 건드리지 않아요.** Orca는 켜자마자 `~/.claude/settings.json`의 훅 16곳과 Codex · Cursor · Gemini 설정을 고치고 스킬을 깔았어요.
  Skein은 자기 설정을 `--settings`로 따로 붙여서 내 파일은 한 글자도 안 바뀌어요.
- herdr는 터미널 안에서 도는 만큼 더 가볍지만, 띄울 터미널 앱이 따로 있어야 하고 편집기 · 깃 그래프 · 폰 앱은 없어요.

<details>
<summary><b>어떻게 쟀나</b></summary>
<br>

- 2026-12-11, MacBook Air (M2, 16GB), macOS 26.4.1. 셋 다 공식 배포판을 잠깐 깔아 재고 지웠어요.
  모두 이 저장소 하나만 열고, 뒤에서 켜 창을 가려 두고, 켜고 1~2분 뒤에 쟀어요.
- 메모리는 Activity Monitor와 같은 `phys_footprint`를 그 앱 몫의 모든 프로세스(WebKit · Electron 도우미, 데몬, 키퍼 · 홀더)에 더한 값이에요.
  셸과 그 안의 명령은 셋 다 뺐어요. CPU는 60초 동안 쓴 CPU 시간을 60초로 나눈 값이에요.
- 터미널 4개는 Skein 셸 자리 4개, `orca terminal create` 4번, herdr 칸 4개예요.
- 살아남기: 터미널에서 `sleep`을 돌려 두고 앱을 `kill -9`로 끈 뒤, 뒤에서 터미널을 쥔 프로세스(Skein 키퍼, Orca `orca-terminal-host`, herdr 서버)도 `kill -9`로 껐어요.
- 메모리와 CPU는 그때 판으로 잰 값이에요. 설치 크기만 2026-12-30에 [Releases](https://github.com/NeatKYU/skein/releases)의 앱으로 다시 쟀어요.
  Skein과 Orca 모두 Apple Silicon용이에요. Skein의 Intel용은 13.9MB예요.
  재는 스크립트: [`office-tauri/scripts/measure-app.py`](office-tauri/scripts/measure-app.py)

</details>

## 기능

### 상태는 빛으로

목록의 에이전트마다 회사 아이콘 둘레에 상태 링이 있어요. 일하면 노랑, 허락을 기다리면 빨강, 끝내고 보고를 기다리면 청록으로
링 둘레가 개기일식처럼 빛나며 숨을 쉬어요. 쉬는데 뒤에서 명령 · Monitor가 돌고 있으면 점선 링이라 그냥 쉬는 것과 헷갈리지 않아요.

- 나를 기다리는 에이전트 수는 **Dock 배지**에, 창이 뒤에 있으면 **맥 알림**으로 와요. 알림을 누르면 그 에이전트가 열려요.
- **`⇧⌘U`** 한 번이면 나를 기다리는 에이전트로 바로 가요. 누를 때마다 다음 에이전트로.
- 맥을 다시 켜면 떠 있던 에이전트를 다시 띄워요 (Claude · Codex는 같은 대화로).
- 오래 켜 둔 Claude · Codex가 무거워지면 줄 끝 `…`의 **다시 켜기**. 대화와 자리는 그대로 두고 프로세스만 5초 안에 새로 띄워요.
  7일 켜 둔 Claude는 `/clear`를 해도 335MB를 쥐고 있었고, 새로 띄운 Claude는 103MB였어요.

### 몇 번째 단계인지 링에 <sup>실험실</sup>

오래 걸리는 일이 어디쯤 왔는지 궁금하면 진행 단계 보기를 켜 봐요 (`설정 → 실험실`).
에이전트가 일을 다섯 단계로 나누면 링도 다섯 칸이 되고, 지금 단계까지 색이 차요.
마우스를 올리면 무엇을 하는 중인지 보이고, 허락을 기다리면 채운 칸이 빨개져서 어디서 멈췄는지 알 수 있어요.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/skein/steps-dark.webp">
  <img src="assets/skein/steps-light.webp" width="456" alt="에이전트 목록: 허락을 기다리는 줄은 네 칸 가운데 세 칸이 빨강, 일하는 줄은 다섯 칸 가운데 두 칸이 노랑이고 마우스를 올려 「2/5 링 그리기」가 떠 있다">
</picture>

Claude Code · Codex · Copilot에서 돼요. `CLAUDE.md`나 `AGENTS.md`에 따로 적을 것 없이, 켠 뒤 새로 띄운 에이전트부터 보여요.
단계는 에이전트가 스스로 알려 주는 거라 금방 끝나는 단계는 건너뛸 때도 있어요.

### 터미널 대신 대화로 <sup>실험실</sup>

에이전트의 긴 출력을 터미널에서 읽느라 눈이 아팠다면 채팅 보기를 켜 봐요 (`설정 → 실험실`).
Claude · Codex의 대화가 메신저처럼 말풍선으로 와요. 시킨 일마다 마지막 답 하나만 보이고, 그 사이의 도구 수십 번은 「작업 과정」 한 줄로 접혀요.
일하는 동안은 「작업 중 · 명령 실행 중 · npm run build」 말풍선 하나로 지금 뭘 하는지 보여 줘요.

허락을 기다리면 그 창의 보기가 그대로 단추로 떠요. 터미널로 갈 필요 없이 채팅에서 허락하고, 거절하고, 다르게 시켜요.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/skein/ask-dark.webp">
  <img src="assets/skein/ask-light.webp" alt="채팅 보기에서 허락을 기다리는 에이전트: 입력칸 위 빨간 카드에 실행할 명령과 허락 · 이 폴더는 늘 허락 · 거절하고 말하기 단추">
</picture>

### 맡은 일이 목록으로, 목록에서 바로 에이전트에게

노션 · GitHub · Jira에서 나에게 맡겨진 업무가 할 일 한 목록에 모여요. 마감과 우선순위 순서로 서고, 새로 맡은 일에는 `NEW`가 붙어요.
`⌃⇧W`로 어디서나 열어요. 업무를 누르면 본문 · 스크린샷 · 동영상 장면이 원문 그대로 보이고, 원하면 AI가 요구사항과 먼저 물어볼 것으로 정리해요.
댓글은 본문 옆 칸에 펼쳐요. 노션 댓글의 답글은 선으로 이어져서 누가 누구에게 한 말인지 바로 보여요.

- **실행**을 누르면 그 저장소에 새 Claude가 뜨고 업무가 입력칸에 붙어요. 보내는 건 내가 해요.
- 맡긴 일을 시작하고 개발계에 올리면 **상태도 따라 바뀌어요**. 완료는 내가 체크할 때만 바뀌어요.
- `설정 → 할 일`에서 이어요. **노션**은 로그인된 크롬으로 읽어서 게스트 계정으로도 되고, 표나 칸반의 링크만 붙여 넣으면 돼요
  (Claude Code와 크롬 확장 Claude in Chrome이 있어야 해요). **GitHub**는 맡겨진 이슈와 리뷰를 부탁받은 PR, **Jira**는 API 토큰으로 이어요 (토큰은 맥 키체인에만 둬요).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/skein/todo-dark.webp">
  <img src="assets/skein/todo-light.webp" alt="할 일 화면: 왼쪽은 노션 · GitHub · Jira에서 모은 업무 목록, 가운데는 고른 업무의 AI 정리와 원문 · 스크린샷, 오른쪽은 답글이 선으로 이어진 댓글, 아래는 저장소와 실행 단추">
</picture>

### 빈 화면은 대시보드

탭을 다 닫으면 가운데가 시작 화면이 돼요. 최근에 일한 폴더를 누르면 그 자리에서 새 에이전트가 뜨고,
아래에는 오늘 쓴 토큰이 큼직하게, 그 옆엔 날마다의 잔디가 깔려요. 돌린 에이전트 수, 동시에 몇 명이 일했는지(새 기록이면 알려 줘요),
일한 시간, API로 샀다면 얼마였을지까지 한 화면이에요. 이 맥에서 쓴 것만 세고, Claude Code가 오래된 대화 기록을 지워도 세어 둔 숫자는 남아요.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/skein/start-dark.webp">
  <img src="assets/skein/start-light.webp" alt="시작 화면: 최근 폴더 네 줄, 오늘 쓴 토큰 8.8억과 잔디, 돌린 에이전트 · 동시에 최고 · 일한 시간 · API로 샀다면, 시간마다 막대">
</picture>

### 주머니 속 Skein

폰 앱으로 맥의 에이전트를 어디서나 봐요. 처음 한 번 맥 화면의 QR을 찍으면 끝이에요.
같은 Wi-Fi면 맥에 바로 붙고, 밖에서는 중계 서버를 거쳐요. 어느 길이든 맥과 폰 사이를 끝까지 암호화해서 중계 서버도 내용을 못 읽어요.
밖에서 쓰려면 설정 › 폰 연결 › 내 중계 서버의 「만들기」를 한 번 눌러요. 내 Cloudflare 계정(무료)에 이 맥만 쓰는 중계 서버가 올라가요 (브라우저에서 로그인 한 번, Node.js가 있어야 해요).

목록도 대화도 메신저 그대로예요. 누가 달리고 있고, 누가 끝냈고, 누가 무엇을 허락해 달라는지 한 줄씩 보여요.
글과 사진을 보내고, Claude가 묻는 말에 답하고, 회의 중에도 「허락」 한 번이면 에이전트는 다시 달려요. 어두운 화면과 밝은 화면 가운데 고를 수도 있어요.

<table>
  <tr>
    <td width="33%"><img src="assets/skein/phone-list.webp" alt="폰 앱 목록: 메신저처럼 에이전트마다 상태 링과 이름, 지금 하는 일이나 마지막 답 한 줄"></td>
    <td width="33%"><img src="assets/skein/phone-chat.webp" alt="폰 앱 대화: 오른쪽에 내 말, 왼쪽에 Claude의 답 말풍선, 맨 아래에 지금 돌리는 명령과 입력칸"></td>
    <td width="33%"><img src="assets/skein/phone-ask.webp" alt="폰 앱 허락 칸: 이 명령을 실행해도 될까요? npm run build, 허락 · 이 명령은 다시 묻지 않기 · 거절 단추"></td>
  </tr>
  <tr>
    <td align="center"><sub>메신저 같은 목록</sub></td>
    <td align="center"><sub>말풍선 대화</sub></td>
    <td align="center"><sub>한 번에 허락</sub></td>
  </tr>
</table>

### 편집기 · 깃 그래프 · 노트까지

- VS Code처럼 고치는 **편집기**: `⌘P` 빠른 열기, `⇧⌘F` 모든 파일에서 찾기, 언어 서버(Dart, rust-analyzer), 마크다운 · SVG 미리보기.
- **깃 그래프**: 체크아웃 · 풀 · 푸시 · 머지 · 체리픽 · 태그. 그림은 커밋 전후를 나란히 놓고 비교해요.
  비교 칸 오른쪽 띠에 파일 전체가 작게 보여서 어디를 고쳤는지 스크롤하지 않고 알아요 (누르면 그 자리로).
  비교 칸에서 고른 줄은 별 단추 한 번에 에이전트 입력칸으로 건너가요.
- **옵시디언 볼트**도 프로젝트로 더하면 `[[링크]]` · 콜아웃 · `![[그림]]`을 그대로 읽고 써요. 옵시디언을 따로 켤 필요가 없어요.

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/skein/note-dark.webp">
        <img src="assets/skein/note-light.webp" alt="옵시디언 노트를 글과 미리보기로 나란히 본 화면: 속성 표, 위키 링크, 그림, 콜아웃">
      </picture>
      <p align="center"><sub>옵시디언 노트 · 나란히 보기</sub></p>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/skein/git-dark.webp">
        <img src="assets/skein/git-light.webp" alt="깃 그래프 아래 비교 칸에서 SVG 그림을 커밋 전과 후로 나란히 본 화면">
      </picture>
      <p align="center"><sub>깃 그래프 · 그림 비교</sub></p>
    </td>
  </tr>
</table>

### 그리고

- **한 탭에 여럿을 나란히**: 목록의 에이전트나 파일, 다른 탭을 가운데로 끌어다 놓으면 화면이 나뉘어 나란히 보여요. tmux처럼 칸 머리를 끌어 옮기고,
  두 번 누르면 그 칸만 크게 봐요. 넷이 한 화면에서 동시에 일해도 메모리는 하나만 볼 때보다 50MB쯤만 더 써요.
- **에이전트 24종**: Claude Code, Codex, Copilot, Gemini, Cursor, OpenCode, Amp, Droid, Grok, Qwen, Kimi, Kilo, Cline, Devin, Kiro, Antigravity,
  Hermes, Qoder, Letta, Pi, OMP, MastraCode, Maki, Muse. 목록에 없으면 명령을 적어 직접 더해요.
- **GitHub에서 바로**: 「프로젝트 추가」에서 내 저장소를 누르면 설명과 받을 폴더가 보이고, 「받기」를 눌러야 받아요. 이 맥에 이미 있는 저장소는 「열기」로 바로 열려요. 로그인은 `gh`가 키체인에 맡고 Skein은 토큰을 갖지 않아요.
- **혼잣말**: 에이전트가 가끔 목록에서 혼잣말을 해요. 한 시간 반 넘게 부려 먹으면 「그만 좀 일시켜라…」라고 투덜대요.
- **Claude 계정 전환**: 계정 전환 도구 `ccsw`가 깔려 있으면 상태 줄에 지금 계정과 주간 사용량이 보여요 (30분마다 새로 봐요). 누르면 계정마다 남은 한도가 나오고, 줄을 누르면 바로 그 계정으로 바뀌어요.

## 설치

Apple Silicon과 Intel 맥 모두 돼요. 터미널에 한 줄 붙여 넣으면 이 맥에 맞는 것으로 `/Applications/Skein.app`에 깔리고 바로 켜져요.

```sh
curl -fsSL https://raw.githubusercontent.com/NeatKYU/skein/main/install.sh | sh
```

**업데이트**는 앱이 알려 줘요. 새 판이 나오면 왼쪽 목록 아래에 카드가 뜨고, 「업데이트」를 누르면 뒤에서 받은 뒤 Skein이 저절로 꺼졌다 켜져요.
열어 둔 탭과 쓰던 글은 그대로 이어지고 에이전트는 꺼지지 않아요. 저장하지 않은 파일이 있으면 저장할 때까지 기다려요. 0.14.0까지의 판에는 이 카드가 없으니 위의 한 줄을 한 번 더 붙여 넣어 주세요.

**dmg로 깔려면** [Releases](https://github.com/NeatKYU/skein/releases)에서 내 맥에 맞는 파일을 받아 `Skein`을 `Applications`로 끌어다 놓아요.

| 내 맥 | 받을 파일 |
|---|---|
| Apple Silicon (M1부터) | `Skein-…-macos-apple-silicon.dmg` |
| Intel | `Skein-…-macos-intel.dmg` |

어느 쪽인지 모르면 화면 왼쪽 위 사과 메뉴의 「이 Mac에 관하여」를 봐요. 칩이 `Apple M…`이면 Apple Silicon이에요.

아직 애플 공증을 받지 않아서 처음 열 때 「Apple에서 확인할 수 없음」 창이 떠요. **완료**를 누르고 `시스템 설정 → 개인정보 보호 및 보안` 맨 아래에서 **그래도 열기**를 누르면, 다음부터는 그냥 열려요.

처음 켜면 쓸 에이전트를 고르는 창이 뜨고 (이 맥에 깔린 것은 미리 켜져 있어요), 왼쪽 위 「프로젝트 추가」 단추로 폴더나 GitHub 저장소를 더하면 시작이에요.
에이전트가 바탕화면 · 문서 폴더를 열 때 macOS가 묻는 허락은 한 번만 하면 새 판으로 바꿔도 기억해요.

<details>
<summary><b>소스에서 빌드하기</b></summary>
<br>

준비물은 Xcode 명령줄 도구(`xcode-select --install`), [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 18 이상이에요.

```sh
git clone https://github.com/NeatKYU/skein.git
cd skein/office-tauri
npm install
sh scripts/install-app.sh --release --open
```

처음 빌드는 몇 분 걸려요. 끝나면 `/Applications/Skein.app`에 깔리고 뒤에서 켜져요.
새 판은 `git pull` 뒤에 `npm install && sh scripts/install-app.sh --release --open`을 다시. 나눠 줄 `.dmg`는 `bash scripts/make-dmg.sh`로 만들어요.
판은 `skein-v0.16.1` 같은 태그로 남고, 판마다 바뀐 것은 `git tag -n30 --sort=-v:refname 'skein-v*'`로 봐요.

</details>

<details>
<summary><b>지우기</b></summary>
<br>

에이전트와 터미널을 모두 종료하고 앱을 끈 뒤 (키퍼는 10분 뒤 스스로 끝나요):

```sh
rm -rf /Applications/Skein.app
# 설정 · 기록 · 서명 인증서까지
rm -rf ~/Library/Application\ Support/com.neatkyu.skein ~/Library/Caches/com.neatkyu.skein ~/Library/WebKit/com.neatkyu.skein
```

</details>

### 폰 앱 설치

[Flutter](https://flutter.dev) 3.41 이상이 필요해요. 폰을 USB로 맥에 이어 두고:

```sh
cd office-tauri/mobile
flutter run --release
```

아이폰은 처음 한 번 `open ios/Runner.xcworkspace`로 Xcode를 열어 Signing & Capabilities에서 서명 팀을 골라요.
깐 뒤에는 맥의 `설정 → 폰 연결`에서 QR을 띄워 폰 앱으로 찍어요.

## 처음 써 보기

1. 탭 줄의 `+`로 새 에이전트나 터미널을 띄워요. `+`는 홈 폴더에서, `⌘T`는 지금 보는 프로젝트 폴더에서 떠요.
2. 목록에서 에이전트를 누르면 가운데에서 바로 말을 걸어요. 가운데로 끌어다 놓으면 보던 것 옆에 나란히 열려요. 파일을 대화창에 끌어다 놓으면 대화에 붙어요.
3. 빨간 점이 뜨면 나를 기다리는 거예요. `⇧⌘U`로 차례로 돌며 답해요.
4. 줄 끝 `…`에서 무거워진 에이전트는 다시 켜고, 다 쓴 에이전트는 종료해요. 다시 켜기 옆에 지금 쓰는 메모리가 보여요.
5. 왼쪽 위 **Skein 로고**를 누르면 할 일 · 깃 그래프 · 설정이 나와요. `설정 → 할 일`에서 업무를 잇고, `설정 → 실험실`에서 채팅 보기와 진행 단계 보기를, `설정 → 폰 연결`에서 폰을 켜요.

## 단축키

처음 키예요. `설정 → 단축키`에서 바꿔요.

| 키 | 동작 |
|---|---|
| `⌘P` | 파일 찾기 |
| `⇧⌘F` | 파일 내용 찾기 (모든 파일에서) |
| `⇧⌘U` | 다음 나를 기다리는 에이전트 (허락 → 안 읽음) |
| `⌥1` … `⌥9` | 목록 위에서 N번째 에이전트 |
| `⌘T` | 새 터미널 · 새 에이전트 메뉴 |
| `⌃⇧G` | 깃 그래프 |
| `⌃⇧W` | 할 일 (아직 안 이었으면 설정 → 할 일) |
| `⌘⇧A` · `⌘⇧E` | 에이전트 목록 · 파일 목록 |
| `⌘B` | 도크 접기 · 펴기 (접으면 에이전트가 동그라미로) |
| `⌘W` · `⇧⌘T` | 탭 닫기 (나눠 놓았으면 보던 칸만) · 닫은 탭 다시 열기 |
| `⌃Tab` · `⌃⇧Tab` | 다음 탭 · 이전 탭 |
| `⌘S` | 저장 |
| `⌘F` · `⌥⌘F` | 찾기 · 바꾸기 |
| `⇧⌘V` | 마크다운 미리보기 |
| `⌥↑` · `⌥↓` | 비교 칸에서 바뀐 곳 사이로 |
| `⌘=` · `⌘-` · `⌘0` | 그림 확대 · 축소 · 맞춤 ↔ 실제 크기 |
| `⌘` + 클릭 | 대화창의 링크는 브라우저로, 파일 경로는 Skein 편집기로 |
| `⌘,` | 설정 |

## 구조

```mermaid
flowchart LR
  app["Skein 앱<br/>편집기 · 대화창"] -- "keep.sock" --> keeper["키퍼<br/>skein keep"]
  phone["폰 앱"] -- "같은 Wi-Fi · Noise 암호화" --> bridge["브리지<br/>Skein 앱 안"] --> keeper
  phone -. "밖에서 · 암호화된 채로" .-> relay["중계 서버<br/>Cloudflare"] -.-> bridge
  keeper --> h1["홀더 k1"] --> a1["Claude Code"]
  keeper --> h2["홀더 k2"] --> a2["Codex"]
  keeper --> h3["홀더 k3"] --> a3["셸 · 서버"]
```

- **키퍼**(`skein keep`)는 앱과 따로 떠서 에이전트 · 터미널 자리를 들고, 화면을 읽어 상태를 정해요.
- **홀더**(`skein-hold`)는 자리마다 하나씩 그 자리의 터미널(PTY)을 쥐어요. 키퍼가 새 판으로 바뀌거나 죽어도 에이전트가 사는 이유예요.
- **Skein 앱**과 **폰 앱**은 키퍼에 붙어 화면을 그리는 클라이언트예요. 여럿이 동시에 붙어요.

## 개발

```sh
cd office-tauri
npx vite                        # 가짜 데이터로 브라우저 미리보기 (http://localhost:1420/?pick=w1:p1&chat=1)
npx tauri dev                   # 실제 앱
cd src-tauri && cargo test      # Rust 시험
```

```sh
# 폰 앱: 맥의 브리지와 진짜로 붙어 보는 시험 (먼저 src-tauri에서 cargo build)
cd office-tauri/mobile
SKEIN_BIN=$PWD/../src-tauri/target/debug/skein flutter test

# 중계 서버 (Cloudflare Workers, 무료 요금제로 돼요)
cd ../relay && npm install
npm run dev                     # 이 맥에서 (ws://127.0.0.1:8787)
npx wrangler secret put ALLOWED_MACS  # 받을 맥 (이 맥 토큰의 해시: 만드는 법은 CLAUDE.md 「밖에서도 연결」 줄)
npx wrangler deploy             # 내 계정에 올리고, 나온 주소를 설정 › 폰 연결 › 서버 주소에
```

고칠 곳, 미리보기 주소 값, 시험 방법은 [CLAUDE.md](CLAUDE.md)에 다 있어요.

## 빌려 온 것

- 에이전트 상태 규칙: [herdr](https://github.com/herdrdev/herdr)의 감지 규칙 (Apache-2.0, `office-tauri/src-tauri/agent-rules/`)
- 에이전트 아이콘: [lobe-icons](https://github.com/lobehub/lobe-icons) (MIT)와 각 회사 사이트 (출처는 `office-tauri/scripts/agent-icons/README.md`).
  폰 앱의 Claude · Codex 아이콘(`office-tauri/mobile/assets/brand/`)도 같은 그림이에요
- 파일 아이콘: [Material Icon Theme](https://github.com/material-extensions/vscode-material-icon-theme) (MIT)
- 터미널 화면 해석: [vt100](https://crates.io/crates/vt100) 0.18.1 (MIT), 고친 사본은 `office-tauri/src-tauri/vendor/vt100/`
- 로고 글자: [Lexend](https://github.com/googlefonts/lexend) (SIL OFL 1.1), 글꼴 파일 없이 글자 모양만 `office-tauri/scripts/make-wordmark.py`에
- 폰 앱 터미널 글꼴: [D2Coding](https://github.com/naver/d2-coding-font) 1.4.0 (NAVER, SIL OFL 1.1), `office-tauri/mobile/assets/fonts/`
