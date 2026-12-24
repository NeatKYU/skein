// 할 일 · 노션 미리보기용 가짜 데이터 (mock.ts가 쓴다, 개발 빌드에만).
// 주소 값 `todo=1` 목록, `todo=wait` 처음 읽는 중, `todo=login` 로그인이 풀림, `todo=empty` 없음
// `settings=todo` 설정, `src=notion|github|jira` 도구 (목록에서는 `src=all`이면 셋 다 이은 모습)
// `notion=new|off|none|ext|login|table|ready|name|on|two|checking|reading`, `gh=off|none|new|on`, `jira=new|bad|on|linking`
import type { Pick, Todo, TodoList } from "./todos";

const HOME = "/Users/sun/dev/client";
const D = 86_400_000;
const q = new URLSearchParams(location.search);
const mode = q.get("todo") ?? (q.get("settings") === "todo" ? "1" : null);
const day = (n: number) => {
  const d = new Date(Date.now() + n * D);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};
const options = [
  { name: "시작 전", phase: "todo" as const },
  { name: "작업 중", phase: "doing" as const },
  { name: "개발계 확인", phase: "doing" as const },
  { name: "완료", phase: "done" as const },
];
const state = { name: "상태", kind: "status", options };
const pick: Pick = { id: "db", name: "개발 업무", on: true, url: "https://app.notion.com/p/x", who: "나", state, due: "마감일", doing: "작업 중", dev: "개발계 확인", done: "완료", only: false };
const all = q.get("src") === "all";
const jiraPick: Pick = { ...pick, id: "jira:acme.atlassian.net", name: "acme.atlassian.net", who: "나" };
const issues: Pick = { ...pick, id: "github:issues", name: "GitHub 이슈", state: { name: "상태", kind: "github", options: [{ name: "열림", phase: "todo" }, { name: "닫힘", phase: "done" }] }, doing: null, dev: null, done: "닫힘" };
const reviews: Pick = { ...issues, id: "github:reviews", name: "GitHub 리뷰", state: null, done: null };

let n = 1788;
const todo = (title: string, o: Partial<Todo>): Todo => ({
  id: `notion:${n}`,
  source: "notion",
  list: "db",
  key: `TASK-${n++}`,
  title,
  url: "https://www.notion.so/x",
  state: "시작 전",
  phase: "todo",
  due: null,
  created: new Date(Date.now() - 2 * D).toISOString(),
  rank: 3,
  rankName: "Medium",
  talks: 0,
  isNew: false,
  project: `${HOME}/freezz-web-client`,
  rawState: "ready",
  raw: { body: "", comments: [], files: [], unseen: [] },
  rawProblem: null,
  briefState: "none",
  brief: null,
  briefProblem: null,
  run: null,
  checkedAt: null,
  ...o,
});

const list: TodoList = {
  on: mode !== null,
  autoRead: true,
  syncing: mode === "wait",
  syncedAt: mode === "wait" ? null : Date.now() - 2 * 60_000,
  problems: mode === "login" ? [{ source: "notion", say: "크롬에서 노션에 로그인해 주세요" }] : [],
  lists: all ? [pick, issues, reviews, jiraPick] : [pick],
  todos:
    mode === "wait" || mode === "empty" || mode === null
      ? []
      : [
          todo("예약 후 이용 안내 문구 다듬기", {
            due: day(2),
            rank: 4,
            rankName: "High",
            talks: 5,
            isNew: true,
            rawState: q.get("shots") === "wait" ? "shots" : "ready",
            briefState: q.get("brief") === "0" ? "none" : "ready",
            brief: q.get("brief") === "0" ? null : {
              summary: "예약을 마친 고객이 이용 방법을 못 찾는다는 문의가 많아서, 완료 화면의 안내를 짧게 줄이고 눈에 띄게 한다.",
              requirements: [
                { text: "예약 완료 화면의 문구를 세 줄 이하로 줄인다", from: "body" },
                { text: "이용 안내 링크를 화면 맨 위에 둔다", from: "body" },
                { text: "링크는 새 창이 아니라 앱 안에서 연다", from: "comment" },
                { text: "작은 폰에서 단추가 화면 아래로 잘리지 않게 한다", from: "image" },
                { text: "「안내 보기」를 누른 뒤 1초쯤 멈추는 것을 고친다", from: "video" },
              ],
              questions: ["웹에도 같은 문구를 쓰나요?"],
            },
            raw: {
              body: `예약을 마친 고객이 이용 방법을 못 찾는다는 문의가 많아요. 완료 화면의 안내를 짧게 줄이고 눈에 띄게 해 주세요.
# 바꿀 것
1. 예약 완료 화면의 문구를 세 줄 이하로 줄이기
1. 이용 안내 링크를 화면 맨 위에 두기
  - 지금은 맨 아래에 있어서 스크롤해야 보여요
  - 참고: https://example.com/guide/after-booking
1. 작은 폰에서 단추가 잘리는 것 고치기
[첨부 1]
[첨부 2]
# 확인할 것
- [x] 문구는 운영팀과 맞춤
- [ ] 다국어 문구
> 「안내 보기」를 누르면 1초쯤 멈추는 것도 같이 봐 주세요
[첨부 3]
| 화면 | 지금 | 바꾼 뒤
| 완료 | 여섯 줄 | 세 줄
| 상세 | 링크 없음 | 맨 위에 링크
\`\`\`
GET /reservations/{id}
  → guideUrl
\`\`\`
`,
              comments: [
                { who: "가람", at: "12월 20일", text: "링크는 새 창 말고 앱 안에서 열리면 좋겠어요" },
                { who: "나래", at: "12월 21일", text: "네, 앱 안에서 여는 걸로 할게요.\n작은 폰에서는 이렇게 보여요\n[첨부 4]", reply: true },
                { who: "가람", at: "12월 22일", text: "@나래 확인했어요", reply: true },
                { who: "나래", at: "12월 22일", text: "@나 문구는 이걸로 할게요 https://example.com/copy" },
                { who: "나", at: "12월 23일", text: "네", reply: true },
              ],
              files: ["/m/1.jpg", "/m/2.jpg", "/m/3-01.jpg", "/m/3-02.jpg", "/m/3-03.jpg", "/m/4.jpg"],
              unseen: ["https://www.loom.com/share/x"],
            },
          }),
          todo("쿠폰 만료 전날 푸시 보내기", { due: day(2), rank: 5, rankName: "Urgent", state: "작업 중", phase: "doing", project: `${HOME}/mobility-core-service`, run: { pane: "w1:p1", session: null, cwd: HOME, at: 1, sent: true } }),
          todo("환불 규정 바뀐 문구 넣기", { due: day(-2), state: "개발계 확인", phase: "doing", run: { pane: "w9:p9", session: "s", cwd: HOME, at: 1, sent: true } }),
          todo("출석 화면 7일째 칸이 비어 보이는 문제", { due: day(2), rank: 2, rankName: "Low", isNew: true, rawState: "reading", raw: null, project: null }),
          todo("관리자 목록에서 취소한 예약도 함께 볼 수 있도록 거르는 조건 더하기", { due: day(2), rawState: "failed", raw: null, rawProblem: "크롬에서 읽다가 멈췄어요. 다시 해 주세요" }),
          todo("약관 화면 줄 간격 맞추기", { due: day(2), rank: 1, rankName: "Minor" }),
          todo("앱 아이콘 배지 숫자 지우기", { due: day(2), rank: 0, rankName: null }),
          ...(all
            ? [
                todo("목록을 끌어 옮길 때 줄이 두 번 그려진다", { id: "github:a/skein#12", source: "github", list: issues.id, key: "skein#12", rank: 0, rankName: null, state: "열림", due: day(5) }),
                todo("로그인 다시 시도할 때 토큰 갱신하기", { id: "github:a/web#31", source: "github", list: reviews.id, key: "freezz-web-client#31", rank: 0, rankName: null, state: null, isNew: true }),
                todo("쿠폰 화면 접근성 점검", { id: "jira:APP-41", source: "jira", list: jiraPick.id, key: "APP-41", rank: 4, rankName: "High", due: day(2) }),
              ]
            : []),
          todo("로그인 화면 자동 완성 켜기", { state: "완료", phase: "done", checkedAt: Date.now() - 3000 }),
        ],
};

// `shots=wait` 글은 왔고 첨부를 가져오는 중
// 화면 찍기용: `fill=<글>`을 노션 링크 칸에 넣고, `press=<CSS 선택자>`를 하나씩 누른다
const fill = q.get("fill");
if (fill)
  setTimeout(() => {
    const e = document.querySelector<HTMLInputElement>(".nt-link input");
    if (!e) return;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(e, fill);
    e.dispatchEvent(new Event("input", { bubbles: true }));
    e.focus();
  }, 900);
q.getAll("press").forEach((sel, i) => setTimeout(() => document.querySelector<HTMLElement>(sel)?.click(), 1200 + i * 700));

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const edit = (id: unknown, o: Partial<Todo>) => {
  list.todos = list.todos.map((t) => (t.id === id ? { ...t, ...o } : t));
  return { ...list };
};
const phase = (name: unknown) => options.find((o) => o.name === name)?.phase ?? "todo";

/** 설정 → 노션 (notion.tsx) */
function link(m: string) {
  const at = { off: 1, none: 2, ext: 2, login: 3, table: 4 }[m];
  const say = ["", "크롬이 꺼져 있어요", m === "none" ? "확장을 설치해 주세요" : "확장에 같은 Claude 계정으로 로그인해 주세요", "크롬에서 노션에 로그인해 주세요", "업무 표가 열리지 않아요"];
  const known = m === "ready" || m === "reading" ? 4 : m === "new" || m === "checking" ? 2 : 5;
  const checks = ["claude", "chrome", "extension", "login", "table"].map((key, i) => (at !== undefined ? { key, ok: i < at ? true : i === at ? false : null, say: i === at ? say[at] : null } : { key, ok: i < known ? true : null, say: null }));
  const joined = m === "name" || m === "on" || m === "table" || m === "two";
  const p = { ...pick, who: m === "name" ? "" : "나", on: m !== "name" };
  const t = { id: pick.id, name: pick.name, url: p.url, people: ["나", "가람", "나래", "다온", "라온", "마루", "보라", "새벽"], states: [state], dates: ["마감일"], board: false };
  const two = m === "two";
  return {
    checks,
    at: m === "new" || m === "checking" ? null : Date.now() - 180_000,
    tables: joined ? [t, ...(two ? [{ ...t, id: "db2", name: "디자인 칸반", board: true }] : [])] : [],
    picks: joined ? [p, ...(two ? [{ ...p, id: "db2", name: "디자인 칸반" }] : [])] : [],
  };
}

export async function mockTodo(cmd: string, a: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "notion_get":
    case "notion_forget":
      return link(cmd === "notion_forget" ? "ready" : (q.get("notion") ?? "on"));
    case "notion_check":
      await wait(q.get("notion") === "checking" ? 60_000 : 1500);
      return link((q.get("notion") ?? "on") === "on" ? "on" : "ready");
    case "notion_table":
      await wait(q.get("notion") === "reading" ? 60_000 : 1500);
      return link("name");
    case "todo_pick":
      return a.pick;
    case "todo_github": {
      const g = q.get("gh") ?? "on";
      return a.want ?? { issues: g === "on", reviews: g === "on", only: false, close: true };
    }
    case "jira_get":
    case "jira_forget":
    case "jira_link": {
      const j = q.get("jira") ?? "on";
      if (cmd === "jira_link") await wait(j === "linking" ? 60_000 : 1200);
      if (cmd === "jira_link" && j === "bad") throw "Jira에 로그인하지 못했어요. 이메일과 토큰을 확인해 주세요";
      const on = cmd === "jira_link" || (cmd === "jira_get" && j === "on");
      return on ? { account: { site: "acme.atlassian.net", email: "me@acme.com", name: "나" }, pick: jiraPick } : { account: null, pick: null };
    }
    case "todo_get":
      return { ...list };
    case "todo_auto":
      list.autoRead = a.on as boolean;
      return { ...list };
    case "todo_shot": {
      // 폰 화면처럼 생긴 그림 한 장
      const c = document.createElement("canvas");
      [c.width, c.height] = [540, 1000];
      const x = c.getContext("2d")!;
      const box = (color: string, l: number, t: number, w: number, h: number) => ((x.fillStyle = color), x.fillRect(l, t, w, h));
      box("#f4f2ee", 0, 0, 540, 1000);
      box("#3b3a38", 40, 90, 300, 34);
      for (let i = 0; i < 4; i++) box("#c9c5bd", 40, 170 + i * 46, 460 - i * 60, 18);
      box("#dcd8d0", 40, 400, 460, 300);
      box("#d97757", 40, 860, 460, 80);
      x.font = "bold 44px sans-serif";
      x.fillText(String(a.name), 40, 60);
      return new Promise((done) => c.toBlob((b) => void b!.arrayBuffer().then(done), "image/jpeg"));
    }
    case "todo_open":
      return edit(a.id, { isNew: false });
    case "todo_read":
      return edit(a.id, { rawState: "reading", rawProblem: null });
    case "todo_check":
      await wait(300);
      return edit(a.id, a.on ? { checkedAt: Date.now(), state: "완료", phase: "done" } : { checkedAt: null, state: "작업 중", phase: "doing" });
    case "todo_state":
      return edit(a.id, { state: a.name as string, phase: phase(a.name), checkedAt: phase(a.name) === "done" ? Date.now() : null });
    case "todo_project":
      return edit(a.id, { project: a.root as string | null });
    case "todo_brief_now":
      return edit(a.id, { briefState: "making", briefProblem: null });
    case "todo_prompt":
      return "업무를 하나 맡아 주세요.";
    case "todo_started":
      return edit(a.id, { isNew: false, run: { pane: a.pane as string, session: null, cwd: a.cwd as string, at: Date.now(), sent: false } });
    default:
      return null;
  }
}
