// 할 일 (2026-12-23): Rust(todo.rs)가 노션 · GitHub · Jira에서 읽어 우리 모양으로 바꾼 목록을 듣는다. 화면은 Todo.tsx, 설정은 todoSettings.tsx.
import { useEffect, useState } from "react";
import { call, listenTo } from "./bridge";
import type { Agent } from "./types";

export type Source = "notion" | "github" | "jira";
export const SOURCE_NAME: Record<Source, string> = { notion: "노션", github: "GitHub", jira: "Jira" };
/** 묶음(`Pick`)이 어느 도구의 것인가. 번호의 앞이 말해 준다 (Rust `Pick::source`) */
export const sourceOf = (list: string): Source => (list.startsWith("github:") ? "github" : list.startsWith("jira:") ? "jira" : "notion");

export type Phase = "todo" | "doing" | "done";
export type Need = { text: string; from: "body" | "comment" | "image" | "video" };
export type Brief = {
  summary: string;
  requirements: Need[];
  questions: string[];
};
/** 댓글 하나. `reply` = 앞 댓글에 단 답글 (노션만) */
export type Said = { who: string; at: string; text: string; reply?: boolean };
/** 업무에 적힌 그대로. `body`는 줄 앞에 `# ` · `- ` · `- [x] ` · `> ` · `| `, 첨부가 있던 자리에 `[첨부 2]` */
export type Raw = {
  body: string;
  comments: Said[];
  files: string[];
  /** 열지 못한 첨부 */
  unseen: string[];
};
export type TodoRun = { pane: string; session: string | null; cwd: string; at: number; sent: boolean };
export type Todo = {
  id: string;
  source: Source;
  list: string;
  key: string | null;
  title: string;
  url: string;
  state: string | null;
  phase: Phase;
  due: string | null;
  created: string;
  /** 우선순위 (5 = 가장 먼저, 3 = 보통, 0 = 안 적힘)와 그 도구의 이름 */
  rank: number;
  rankName: string | null;
  /** 댓글 수 */
  talks: number;
  isNew: boolean;
  project: string | null;
  /** `shots` = 글과 댓글은 왔고 첨부를 가져오는 중 */
  rawState: "none" | "reading" | "shots" | "ready" | "failed";
  raw: Raw | null;
  rawProblem: string | null;
  briefState: "none" | "making" | "ready" | "failed";
  brief: Brief | null;
  briefProblem: string | null;
  run: TodoRun | null;
  checkedAt: number | null;
};
export type StateProp = { name: string; kind: string; options: { name: string; phase: Phase }[] };
export type Table = { id: string; name: string; url: string; people: string[]; states: StateProp[]; dates: string[]; board: boolean };
/** 이은 업무 표와 어느 칸을 읽을지. 내 이름을 고르면 `on` */
export type Pick = {
  id: string;
  name: string;
  on: boolean;
  url: string;
  /** 표에서 내 이름 */
  who: string;
  state: StateProp | null;
  due: string | null;
  doing: string | null;
  dev: string | null;
  done: string | null;
  only: boolean;
};
export type TodoList = {
  on: boolean;
  /** 새 업무의 원문을 미리 읽어 둔다 */
  autoRead: boolean;
  syncing: boolean;
  syncedAt: number | null;
  problems: { source: Source; say: string }[];
  lists: Pick[];
  todos: Todo[];
};

export function useTodos(roots: string[]) {
  const [list, setList] = useState<TodoList | null>(null);
  useEffect(() => {
    const off = listenTo<TodoList>("todo-changed", setList);
    call<TodoList>("todo_get").then(setList, () => {});
    return () => void off.then((f) => f());
  }, []);
  const key = roots.join("\n");
  useEffect(() => void call("todo_roots", { roots }).catch(() => {}), [key]);
  return [list, setList] as const;
}

/** 이 일을 맡긴 에이전트가 떠 있으면. 자리 번호는 다시 쓰일 수 있어서 대화나 폴더가 같은지도 본다 (Rust todo.rs의 `same_run`) */
export function runAgent(t: Todo, agents: Agent[]): Agent | undefined {
  const r = t.run;
  return r ? agents.find((a) => a.lead.pane === r.pane && (!r.session || a.lead.session === r.session || a.lead.cwd === r.cwd)) : undefined;
}

/** 마감까지 남은 날 (오늘 0, 지났으면 음수) */
export function daysLeft(due: string, now = new Date()): number {
  const [y, m, d] = due.split("-").map(Number);
  return Math.round((Date.UTC(y, m - 1, d) - Date.UTC(now.getFullYear(), now.getMonth(), now.getDate())) / 86_400_000);
}
export const dday = (n: number) => (n === 0 ? "D-day" : n > 0 ? `D-${n}` : `D+${-n}`);

const sameDay = (ms: number, now: Date) => new Date(ms).toDateString() === now.toDateString();

/** 남은 일의 절반 넘게 같은 마감일. 줄마다 같은 D-day를 되풀이하지 않고 머리에 한 번만 보인다 */
export function commonDue(todos: Todo[]): string | null {
  const open = todos.filter((t) => !t.checkedAt);
  const n = new Map<string, number>();
  for (const t of open) if (t.due) n.set(t.due, (n.get(t.due) ?? 0) + 1);
  const [due, count] = [...n].sort((a, b) => b[1] - a[1])[0] ?? ["", 0];
  return count > 1 && count * 2 > open.length ? due : null;
}

/** 댓글과 그 답글들 */
export function threads(comments: Said[]): Said[][] {
  const out: Said[][] = [];
  for (const c of comments) {
    if (c.reply && out.length) out[out.length - 1].push(c);
    else out.push([c]);
  }
  return out;
}

/** 얼굴 색 (0~5, 나는 -1). 이름으로 정해서 업무를 옮겨도 같고, 한 업무 안에서는 되도록 겹치지 않게 */
export function faceColors(comments: Said[], me: string): Map<string, number> {
  const out = new Map([[me, -1]]);
  for (const { who } of comments) {
    if (out.has(who)) continue;
    let n = [...who].reduce((h, c) => (h * 31 + c.codePointAt(0)!) % 6, 0);
    for (let i = 0; i < 5 && [...out.values()].includes(n); i++) n = (n + 1) % 6;
    out.set(who, n);
  }
  return out;
}

/** 첨부 묶음: 그림은 한 장씩, 동영상은 장면들(`2-01.jpg` …)을 하나로. `no` = `[첨부 2]`의 2 */
export type ShotGroup = { no: number; video: boolean; names: string[] };
export function shotGroups(files: string[]): ShotGroup[] {
  const out = new Map<string, ShotGroup>();
  for (const f of files) {
    const name = f.split("/").pop()!;
    const m = name.match(/^(\d+)(-\d+)?\.jpg$/);
    if (!m) continue;
    const g = out.get(m[1]) ?? { no: Number(m[1]), video: !!m[2], names: [] };
    g.names.push(name);
    out.set(m[1], g);
  }
  return [...out.values()];
}

/** 원문의 한 덩어리 */
export type Block =
  | { kind: "h" | "p" | "quote" | "code"; text: string; depth: number }
  | { kind: "li"; text: string; depth: number; mark: string | boolean }
  | { kind: "table"; rows: string[][]; depth: number }
  | { kind: "shots"; list: number[]; depth: number };

/** 노션에서 읽은 줄들을 덩어리로 (notion_page.js가 붙인 줄머리) */
export function blocks(text: string): Block[] {
  const out: Block[] = [];
  /** 깊이마다 번호 목록이 어디까지 갔나 (노션은 번호를 글로 주지 않는다) */
  const nums: number[] = [];
  let code: { text: string } | null = null;
  for (const raw of text.split("\n")) {
    if (raw === "```") {
      if (code) code = null;
      else {
        const b: Block = { kind: "code", text: "", depth: 0 };
        out.push(b);
        code = b;
      }
      continue;
    }
    if (code) {
      code.text += (code.text ? "\n" : "") + raw;
      continue;
    }
    const line = raw.trim();
    if (!line) continue;
    const depth = Math.min(6, (raw.length - raw.trimStart().length) >> 1);
    const last = out[out.length - 1];
    const shot = line.match(/^\[첨부 (\d+)\]$/);
    if (shot) {
      if (last?.kind === "shots") last.list.push(Number(shot[1]));
      else out.push({ kind: "shots", list: [Number(shot[1])], depth });
      continue;
    }
    if (line.startsWith("| ")) {
      const row = line.slice(2).split(" | ");
      if (last?.kind === "table") last.rows.push(row);
      else out.push({ kind: "table", rows: [row], depth });
      continue;
    }
    const numbered = line.startsWith("1. ");
    nums.length = Math.min(nums.length, numbered ? depth + 1 : depth);
    if (numbered) nums[depth] = (nums[depth] ?? 0) + 1;
    const m = line.match(/^(#{1,3}|>|1\.|- \[[x ]\]|-) ([\s\S]*)$/);
    const [mark, rest] = m ? [m[1], m[2]] : ["", line];
    if (mark.startsWith("#")) out.push({ kind: "h", text: rest, depth });
    else if (mark === ">") out.push({ kind: "quote", text: rest, depth });
    else if (mark) out.push({ kind: "li", text: rest, depth, mark: numbered ? `${nums[depth]}.` : mark === "-" ? "•" : mark === "- [x]" });
    else out.push({ kind: "p", text: line, depth });
  }
  return out;
}

/** 하는 중 → 할 일 → 오늘 끝낸 일. 안에서는 마감이 가까운 것, 우선순위가 높은 것, 맡겨 둔 것, 새로 생긴 것 순 */
export function groupTodos(todos: Todo[], now = new Date()) {
  const by = (a: Todo, b: Todo) =>
    (a.due ?? "9999").localeCompare(b.due ?? "9999") || b.rank - a.rank || Number(!!b.run) - Number(!!a.run) || Number(b.isNew) - Number(a.isNew) || b.created.localeCompare(a.created);
  const open = todos.filter((t) => !t.checkedAt).sort(by);
  return {
    doing: open.filter((t) => t.phase === "doing"),
    todo: open.filter((t) => t.phase !== "doing"),
    done: todos.filter((t) => t.checkedAt && sameDay(t.checkedAt, now)).sort((a, b) => b.checkedAt! - a.checkedAt!),
  };
}
