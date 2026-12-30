// 화면 뼈대 (편집기 바탕): 왼쪽 끝 아이콘 줄, 옆 패널(에이전트 목록 | 파일), 가운데 탭(파일 · 에이전트 대화창 · 깃 그래프),
// 아래 상태 줄. 편집기(CodeMirror)는 파일을 처음 열 때만 불러온다.
import { Fragment, lazy, Suspense, useEffect, useLayoutEffect, useRef, useState } from "react";
import AgentTab, { goneNote } from "./AgentTab";
import logoUrl from "./assets/logo-128.png";
import logoDarkUrl from "./assets/logo-dark-128.png";
import wordmarkUrl from "./assets/wordmark.svg";
import wordmarkDarkUrl from "./assets/wordmark-dark.svg";
import { KindMark } from "./agentNode";
import { AccountButton } from "./accounts";
import { AgentDots, AgentsPanel, agentsOf, allDesks, EndAsk, isKeep, Loading, mb, resetAgentOrder, RestartItem, RowMark, shellName, useMenuBox, useShowBusy, type Asking } from "./agents";
import { call, listenTo } from "./bridge";
import type { WorkspaceHandle } from "./editor/Workspace";
import { FileTypeIcon } from "./fileIcons";
import { base, FilesPanel, QuickOpen } from "./files";
import { SearchPanel } from "./search";
import GitGraph from "./GitGraph";
import { AddProjectDialog } from "./github";
import { getSettings, launchArgs, setSettings, useSettings } from "./settings";
import { runAgent, useTodos, type Todo, type TodoList } from "./todos";
import SettingsView, { showSettingsSection } from "./SettingsView";
import { showTodoSource } from "./todoSettings";
import { hint, isRecording, which, type ShortcutId } from "./shortcuts";
import { Start } from "./Start";
import { dropFolder, onDrop, overTerminal } from "./drops";
import { allowText, lastLine, listOrder, needQueue, type Need } from "./need";
import { agentName, commandWord, menuAgents, useCatalog } from "./agentKinds";
import { AgentSetup } from "./AgentSetup";
import { Splitter, useStoredSize } from "./split";
import { CarryLayer, grab, gripOf, outOfStrip, Tiles, type Carried, type Tile } from "./tiles";
import { gather, groupId, groupOf, isLeaf, keysOf, landed, nextOf, put, rejoin, seat, tidy, unitsOf, type Group, type Target, type Tree } from "./tileTree";
import { alwaysMove, reducedMotion, setFps, setMotion, stopMotion } from "./ticker";
import { Tips } from "./tips";
import { Slide } from "./slide";
import { Chatter } from "./chatter";
import {
  Bot,
  Branch,
  ChevronDown,
  Chip,
  Close,
  CloseAll,
  CloseLeft,
  CloseOthers,
  CloseRight,
  Copy,
  Files,
  Gear,
  GitGraph as GitIcon,
  TodoIcon,
  PanelLeft,
  Pin,
  FolderPlus,
  Plus,
  Power,
  Reopen,
  Terminal,
  TextSearch,
  Tiled,
} from "./icons";
import { DiskItem } from "./disk";
import { drafts } from "./chatDraft";
import { toward, UpdateCard, UpdateDot, useUpdates, type Hold } from "./update";
import type { Activity, Agent, FileFlags, FileRef, Office, OpenRequest, Project, Tab } from "./types";
/** 할 일 (노션을 이었을 때만): 열 때 불러온다 */
const TodoView = lazy(() => import("./Todo").then((m) => ({ default: m.TodoView })));

type Theme = "light" | "dark";
type View = "agents" | "files" | "search";

const Workspace = lazy(() => import("./editor/Workspace"));
const AgentTerminal = lazy(() => import("./AgentTerminal"));

const query = new URLSearchParams(location.search);

/** 허락·끝남이 몰려오면 이만큼 모았다가 알림 하나로 */
const ALERT_GATHER_MS = 1200;

function saved<T extends string>(key: string, allowed: readonly T[], fallback: T): T {
  const asked = query.get(key.replace("ggl.", ""));
  if (asked && (allowed as readonly string[]).includes(asked)) return asked as T;
  try {
    const v = localStorage.getItem(key);
    if (v && (allowed as readonly string[]).includes(v)) return v as T;
  } catch {
    // 저장소를 못 쓰는 창이면 기본값
  }
  return fallback;
}

function remember(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // 다음에 열 때 기본값일 뿐
  }
}

/** 사용자가 + 로 더한 프로젝트 (깃 그래프·파일 목록에서 고를 수 있다). 에이전트가 일하는 곳은 따로 저절로 들어간다. */
function savedProjects(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem("ggl.projects") ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function savedRoot(): string | null {
  if (query.get("root")) return query.get("root");
  try {
    return localStorage.getItem("ggl.root");
  } catch {
    return null;
  }
}

/** 마지막으로 연 깃 그래프 저장소 (파일 목록이 노트 폴더일 때 깃 그래프는 이 저장소로 연다) */
function savedLastGit(): string | null {
  try {
    return localStorage.getItem("ggl.lastGit");
  } catch {
    return null;
  }
}

/** 새 판으로 바꾸고 다시 켤 때 넘기는 것 (`update.rs`가 `update-resume.json`에 적어 둔다): 앱을 끄면 잊던 탭과 나눈 칸, 채팅에 쓰던 글.
 * `groups`는 칸 나누기(2026-12-30) 전의 판이 적은 것에는 없다 */
type Kept = { tabs: Tab[]; groups?: Group[]; active: string | null; pinned: string[]; drafts: [string, string][] };

/** 닫은 탭: 그 탭(여러 칸 탭을 닫으면 그 칸들)과 파일이면 커서 줄, 있던 자리, 고정이었나. 나눈 칸이었으면 닫기 전에 놓였던 모양과 보던 칸 */
type Closed = { tabs: { tab: Tab; line?: number }[]; at: number; pinned: boolean; tree?: Tree; on: string };

const fileKey = (f: FileRef) => `${f.root}/${f.path}${f.rev ? `@${f.rev}` : ""}`;
/** 닫았거나 새 판으로 다시 켠 뒤 그 파일을 다시 열 때: 보던 줄로 (찾은 글자를 골라 두고 포커스를 주는 것은 처음 열 때 한 번이다) */
const again = ({ root, path, rev, diff, line }: FileRef, at?: number | null): FileRef => ({ root, path, rev, diff, line: at ?? line });

function tabTitle(t: Tab): string {
  if (t.kind === "file") return base(t.file.path) + (t.file.rev ? ` @${t.file.rev.slice(0, 7)}` : "");
  if (t.kind === "agent") return t.title;
  if (t.kind === "term") return t.title;
  if (t.kind === "settings") return "설정";
  if (t.kind === "todo") return "할 일";
  return `깃 그래프 · ${base(t.root)}`;
}

function tabIcon(t: Tab) {
  if (t.kind === "file") return <FileTypeIcon path={t.file.path} size={15} />;
  if (t.kind === "agent") return <Bot size={13} />;
  if (t.kind === "term") return <Terminal size={13} />;
  if (t.kind === "settings") return <Gear size={13} />;
  if (t.kind === "todo") return <TodoIcon size={13} />;
  return <GitIcon size={13} />;
}

/** 활동이 자주 바뀌는 에이전트: 일하거나 나를 기다리거나 팀원이 일한다 */
const lively = (a: Agent) =>
  a.lead.status === "working" || a.lead.status === "blocked" || a.lead.status === "quiet" || a.helpers.some((h) => h.status === "working");
const stateOf = (a: Agent) => `${a.lead.status}:${a.helpers.map((h) => h.status).join()}`;

/**
 * 보고 있는 에이전트의 활동을 읽는다 (Rust가 새로 붙은 줄만 읽는다). 보는 에이전트가 바뀌면 모두, 상태가 바뀌면 그 에이전트만,
 * 일하는 동안은 2초마다, 쉬는데 뒤에서 도는 일(하청)이 있으면 그 일이 끝났는지 10초마다.
 */
function useActivities(watch: string[], agents: Agent[]): Record<string, Activity> {
  const [found, setFound] = useState<Record<string, Activity>>({});
  const mounted = useRef(true);
  useEffect(() => {
    // 개발 빌드의 StrictMode는 효과를 껐다 다시 켠다
    mounted.current = true;
    return () => void (mounted.current = false);
  }, []);
  /** 에이전트마다 마지막으로 읽을 때의 상태, 그때 본 에이전트들, 마지막으로 받은 활동(글) */
  const read = useRef(new Map<string, string>());
  const ids = useRef("");
  const last = useRef(new Map<string, string>());
  const watched = watch.map((id) => agents.find((a) => a.lead.id === id)).filter((a): a is Agent => !!a);
  const hired = (a: Agent) => (found[a.lead.id]?.background?.length ?? 0) > 0;
  const key = watched.map((a) => `${a.lead.id}:${stateOf(a)}:${hired(a) ? "b" : ""}`).join("|");
  useEffect(() => {
    const load = (list: Agent[]) => {
      for (const a of list) {
        read.current.set(a.lead.id, stateOf(a));
        call<Activity>("agent_activity", { pane: a.lead.id })
          .then((act) => {
            // 그대로면 다시 그리지 않는다 (쉬는 에이전트를 10초마다 다시 읽을 때)
            if (!mounted.current) return;
            const text = JSON.stringify(act);
            if (text !== last.current.get(a.lead.id)) {
              last.current.set(a.lead.id, text);
              setFound((f) => ({ ...f, [a.lead.id]: act }));
            }
          })
          .catch(() => {});
      }
    };
    const now = watched.map((a) => a.lead.id).join();
    load(now === ids.current ? watched.filter((a) => read.current.get(a.lead.id) !== stateOf(a)) : watched);
    ids.current = now;
    const busy = watched.filter(lively);
    const hiring = watched.filter((a) => !lively(a) && hired(a));
    // 창이 가려져 있으면 건너뛴다
    const timers = [
      busy.length ? window.setInterval(() => document.hidden || load(busy), 2000) : undefined,
      hiring.length ? window.setInterval(() => document.hidden || load(hiring), 10_000) : undefined,
    ];
    return () => timers.forEach((t) => window.clearInterval(t));
  }, [key]);
  return found;
}

/** + 메뉴가 띄울 폴더가 홈이라는 표시 (`addFolder`) */
const HOME = "~";

export default function App() {
  const [office, setOffice] = useState<Office | null>(null);
  const [theme, setTheme] = useState<Theme>(() => saved("ggl.theme", ["light", "dark"] as const, "light"));
  const [view, setView] = useState<View | null>(() => saved("ggl.view", ["agents", "files", "search"] as const, "agents"));
  /** 접은 도크 옆에 잠깐 뜬 카드 (2026-12-30 캔버스 「접은 메뉴 전환」 시안 3). 파일을 열거나 바깥을 누르거나 Esc면 닫힌다. 펼치면 없다 */
  const [peek, setPeek] = useState<"files" | "search" | null>(null);
  const [selected, setSelected] = useState<string | null>(query.get("pick"));
  const [tabs, setTabs] = useState<Tab[]>([]);
  /** 여러 칸 탭들 (칸 나누기, 셈은 tileTree.ts). 칸마다의 탭은 `tabs`에 그대로 있고, 여기에는 어느 탭들이 한 탭으로 묶여 어떻게 놓였는지만 있다 */
  const [groups, setGroups] = useState<Group[]>([]);
  /** 보고 있는 탭. 여러 칸 탭이면 그 가운데 포커스가 있는 칸 */
  const [active, setActive] = useState<string | null>(null);
  /**
   * 대화창에 포커스를 보내 달라는 부탁 수. 사람이 에이전트·터미널 탭을 열 때(옆 패널 · 접은 도크 · 탭 줄을 누르거나 + 로 새로 띄울 때)
   * 하나 늘리면 그 대화창이 입력칸에 포커스를 준다 (2026-12-10 「탭 클릭하고 터미널 또 클릭해야함」, `AgentTerminal`의 `focusKey`)
   */
  const [termFocus, setTermFocus] = useState(0);
  const focusTerm = () => {
    // 옆 카드가 떠 있으면 닫는다 (⇧⌘U · ⌥1–9): 떠 있는데 포커스만 대화창에 가면 Esc가 카드 대신 에이전트를 멈춘다
    setPeek(null);
    setTermFocus((n) => n + 1);
  };
  const [flags, setFlags] = useState<Record<string, FileFlags>>({});
  const [request, setRequest] = useState<OpenRequest | null>(null);
  const [root, setRootState] = useState<string | null>(savedRoot);
  const [roots, setRoots] = useState<string[]>([]);
  const [projects, setProjects] = useState<string[]>(savedProjects);
  /** git 저장소가 아닌 프로젝트 (노트 폴더, 2026-12-17): 깃 그래프 대신 파일 목록을 열고 새 파일은 .md로.
   * 늦게 부르는 곳(프로젝트 추가 뒤 `openGit`)에서도 읽게 ref로도 쥔다 */
  const [noteRoots, setNoteRoots] = useState<Set<string>>(() => new Set());
  const noteRootsRef = useRef(noteRoots);
  const markNote = (r: string, yes: boolean) => {
    if (noteRootsRef.current.has(r) === yes) return;
    const next = new Set(noteRootsRef.current);
    if (yes) next.add(r);
    else next.delete(r);
    noteRootsRef.current = next;
    setNoteRoots(next);
  };
  /** 늦게 부르는 곳(rootOf)에서 지금 프로젝트 목록을 읽게 */
  const projectsRef = useRef(projects);
  projectsRef.current = projects;
  /** 고를 수 있는 저장소: 에이전트가 일하는 곳 + 더한 프로젝트 */
  const allRoots = [...new Set([...roots, ...projects])];
  const [files, setFiles] = useState<string[] | null>(null);
  const [project, setProject] = useState<Project | null>(null);
  /** ⌘P 창: null이면 닫힘, 글이면 처음 검색어 (보통 "") */
  const [quick, setQuick] = useState<string | null>(null);
  /** 파일 내용 찾기 패널에 보내는 부탁: `n`이 늘면 찾을 글 칸에 포커스, `seed`가 있으면 그 글로 (편집기에서 고른 글) */
  const [searchAsk, setSearchAsk] = useState<{ n: number; seed: string | null }>({ n: 0, seed: null });
  const [recent, setRecent] = useState<string[]>([]);
  /** 바뀌면 파일 표시와 깃 그래프를 다시 읽는다 */
  const [stamp, setStamp] = useState(0);
  /** 옆 패널 너비 (끌어서 바꾼다) */
  const side = useStoredSize("ggl.sideWidth", 300, 220, () => Math.max(260, Math.min(720, window.innerWidth - 520)));
  /** 종료하는 중인 자리들 */
  const [ending, setEnding] = useState<string[]>([]);
  /** 다시 켜는 중인 자리들 */
  const [restarting, setRestarting] = useState<string[]>([]);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [toast, setToast] = useState<string | null>(null);
  /** 탭 줄 + 메뉴가 열렸다 (단추 자리) */
  const [addMenu, setAddMenu] = useState<DOMRect | null>(null);
  /** 로고를 누르면 펴는 메뉴 (할 일 · 깃 그래프 · 설정)의 자리 */
  const [dockMenu, setDockMenu] = useState<DOMRect | null>(null);
  /** 탭 오른쪽 클릭 메뉴를 연 탭과 누른 자리 */
  const [tabMenu, setTabMenu] = useState<{ key: string; at: DOMRect } | null>(null);
  /** 고정한 탭 (탭 메뉴 「탭 고정」, 2026-12-17): 탭 줄 맨 앞에 모이고 여러 탭 닫기(다른 · 왼쪽 · 오른쪽 · 전부)에서 빠진다.
   *  닫기 · ⌘W로 하나씩은 닫힌다. 탭처럼 앱을 끄면 잊는다 */
  const [pinned, setPinned] = useState<Set<string>>(() => new Set());
  const pinnedRef = useRef(pinned);
  pinnedRef.current = pinned;
  /** 닫은 탭 (⇧⌘T · 탭 메뉴 「닫은 탭 다시 열기」, 새것이 끝, 20개까지) */
  const closedTabs = useRef<Closed[]>([]);
  /** 여러 칸 탭을 닫는 중: 그 칸들은 하나로 적는다 */
  const closing = useRef<Closed | null>(null);
  /** 닫기 직전에 읽어 둔 파일 탭의 커서 줄 (편집기가 탭을 지운 뒤에 `removeTab`이 불려서 미리 읽는다) */
  const closingLine = useRef(new Map<string, number>());
  /** 프로젝트 추가 창 (도크의 프로젝트 추가 단추: 폴더 / GitHub 고르기, 설정의 「GitHub에서…」는 목록부터).
   * `then` = 더한 저장소를 열 곳 (파일 패널을 보고 있었으면 그 저장소로) */
  const [adding, setAdding] = useState<{ step: "choose" | "github"; then?: (r: string) => void; initial?: string } | null>(null);
  /** 깃 그래프 비교 칸의 AI 단추: 그 에이전트 대화창 입력칸에 붙일 글 */
  const [paste, setPaste] = useState<{ id: string; text: string; n: number } | null>(null);
  /** + 메뉴가 띄울 폴더: 에이전트 목록의 프로젝트 + 면 그 폴더, 탭 줄 + 면 홈(`HOME`), ⌘T는 null = 보고 있는 곳 */
  const [addFolder, setAddFolder] = useState<string | null>(null);
  const [statusSlot, setStatusSlot] = useState<HTMLElement | null>(null);
  const ws = useRef<WorkspaceHandle>(null);
  /** 탭 줄 + 단추 (⌘T가 그 자리에 메뉴를 연다) */
  const addButton = useRef<HTMLButtonElement>(null);
  const tabsRef = useRef<Tab[]>([]);
  tabsRef.current = tabs;
  const groupsRef = useRef(groups);
  groupsRef.current = groups;
  const activeRef = useRef(active);
  activeRef.current = active;
  /** 탭 줄 (칸을 여기에 놓으면 제 탭이 된다) */
  const strip = useRef<HTMLDivElement>(null);
  /** 대화창 포커스 부탁(`termFocus`)이 왔을 때 보던 칸: 여러 칸이면 그 칸만 포커스를 받는다 */
  const ticket = useRef<{ n: number; key: string | null }>({ n: 0, key: null });
  /** 칸마다 담긴 그릇 (tileTree.ts의 `seat`). 편집기 f1은 파일을 한 번 연 뒤로는 다른 탭을 보는 동안에도 `rest`를 띄운 채 남는다 */
  const agentSeats = useRef(new Map<string, string>());
  const fileSeats = useRef(new Map<string, string>());
  const rest = useRef<string | null>(null);
  /** 바로 전에 보이던 칸들 */
  const seen = useRef<string[]>([]);
  /** 에이전트마다 지난번 상태 (어느 에이전트가 바뀌었는지 보려고) */
  const lastStatus = useRef(new Map<string, string>());
  /** 알릴 에이전트 (잠깐 모았다가 한 번에), 모으는 타이머, 알리는 함수 (그때의 목록·설정으로) */
  const alerts = useRef(new Set<string>());
  const alertTimer = useRef<number>();
  const alertNow = useRef<(ids: string[]) => void>(() => {});
  /** 알림을 누르면 그 에이전트를 연다 (알림은 Rust에서 와서 그때의 `select`를 부른다) */
  const selectNow = useRef<(id: string, pin: boolean) => void>(() => {});
  /** 바뀌면 다시 읽어야 하는 저장소들: 파일 목록·상태 줄의 저장소와 열린 깃 그래프 탭들 */
  const watched = useRef<string[]>([]);
  watched.current = [...(root ? [root] : []), ...tabs.flatMap((t) => (t.kind === "git" ? [t.root] : []))];
  const stampTimer = useRef<number>();
  /** 폴더 → 저장소 맨 위 폴더. 에이전트를 누를 때마다 git을 띄우지 않게 기억해 둔다. */
  const roots_ = useRef(new Map<string, string | null>());

  const agents = office ? agentsOf(office) : [];
  const agentsRef = useRef<Agent[]>([]);
  agentsRef.current = agents;
  // 에이전트 탭 제목을 지금 이름으로 (+로 막 띄운 에이전트는 목록에 오기 전이라 자리 번호로 열린다)
  useEffect(() => {
    let changed = false;
    const next = tabsRef.current.map((t) => {
      if (t.kind !== "agent") return t;
      const live = agents.find((a) => a.lead.id === t.id)?.lead.title;
      if (!live || live === t.title) return t;
      changed = true;
      return { ...t, title: live };
    });
    if (changed) setLine(next);
  }, [office]);
  const desks = allDesks(agents);
  const activeTab = tabs.find((t) => t.key === active) ?? null;
  // ── 끝난 에이전트를 Skein에서 보고 있으면 키퍼에 봤다고 알려서 안 읽음을 지운다. Skein 창이 앞에 있을 때만. ──
  const [windowFocused, setWindowFocused] = useState(() => document.hasFocus());
  useEffect(() => {
    const on = () => setWindowFocused(true);
    const off = () => setWindowFocused(false);
    window.addEventListener("focus", on);
    window.addEventListener("blur", off);
    return () => {
      window.removeEventListener("focus", on);
      window.removeEventListener("blur", off);
    };
  }, []);
  const settings = useSettings();
  // 진행 단계 보기: 에이전트에게 단계 줄을 적어 달라고 알릴지 (Rust `steps.rs`). 못 적으면 링만 예전 그대로다
  useEffect(() => {
    call("tell_steps", { on: settings.labSteps }).catch((e) => console.error("진행 단계", e));
  }, [settings.labSteps]);
  // 할 일 (노션): 이은 표가 있으면 도크에 단추가 생기고, 다 끊으면 탭도 닫는다
  const [todos, setTodos] = useTodos(allRoots);
  const todoOn = todos?.on;
  useEffect(() => {
    if (todoOn === false && tabsRef.current.some((t) => t.key === "todo")) closeTab("todo");
  }, [todoOn]);
  useEffect(() => {
    const off = listenTo<{ kind: "landed"; title: string; state: string }>("todo-note", (n) => say(`${n.title} · 개발계에 올라가서 「${n.state}」로 바꿨어요`));
    return () => void off.then((f) => f());
  }, []);
  const [winH, setWinH] = useState(() => window.innerHeight);
  useEffect(() => {
    const f = () => setWinH(window.innerHeight);
    window.addEventListener("resize", f);
    return () => window.removeEventListener("resize", f);
  }, []);
  // 처음 켤 때 한 번: 쓸 에이전트 고르기 (미리보기는 주소에 setup=1일 때만, 자가 시험에서는 묻지 않는다)
  const [setup, setSetup] = useState(() => {
    const q = new URLSearchParams(location.search);
    if (q.get("setup") === "1") return true;
    return !q.has("selftest") && getSettings().agents === null && "__TAURI_INTERNALS__" in window;
  });
  const viewing = activeTab?.kind === "agent" ? agents.find((a) => a.lead.id === activeTab.id)?.lead : undefined;
  useEffect(() => {
    if (!viewing?.pane || viewing.status !== "done" || !windowFocused || document.hidden) return;
    call("seen", { pane: viewing.pane }).catch(() => {});
  }, [viewing?.pane, viewing?.status, windowFocused]);
  // ── 부르기 (2026-12-15 페르소나 평가: 「창을 내리면 Skein이 나를 부르지 않는다」): 창이 뒤에 있을 때 허락을 기다리거나 일을 끝낸
  // 에이전트를 맥 알림으로 (`alert.rs`), 누르면 그 에이전트를 연다. 여러 명이 몰리면 한 알림으로. 설정에서 끄고 소리를 고르고,
  // 에이전트 목록의 프로젝트 메뉴에서 그 프로젝트만 끈다. Dock 아이콘에는 나를 기다리는 수(허락 + 안 읽음)
  alertNow.current = (ids) => {
    const s = getSettings();
    if (!s.notify || (document.hasFocus() && !document.hidden)) return;
    const list = ids
      .map((id) => agents.find((a) => a.lead.id === id))
      .filter((a): a is Agent => !!a && (a.lead.status === "blocked" || a.lead.status === "done") && !s.notifyMuted.includes(a.lead.project));
    if (!list.length) return;
    const acts = activitiesNow.current;
    const one = list[0];
    const ask = (a: Agent) => a.lead.status === "blocked";
    const detail = (a: Agent) => {
      const act = acts[a.lead.id];
      if (ask(a)) return allowText(a.lead, act);
      return act?.reply ? lastLine(act.reply.text, 120) : "일을 끝냈어요";
    };
    const title =
      list.length === 1
        ? `${ask(one) ? "허락 기다림" : "끝냈어요"} · ${one.lead.title}`
        : `에이전트 ${list.length}명이 기다려요`;
    const body =
      list.length === 1
        ? `${one.lead.project} · ${detail(one)}`
        : list.map((a) => `${a.lead.title} (${ask(a) ? "허락" : "끝남"})`).join(", ");
    call("notify", { title, body, pane: one.lead.id, sound: s.notifySound || null }).catch(() => {});
  };
  selectNow.current = (id, pin) => void select(id, pin);
  useEffect(() => {
    const off = listenTo<string>("notify-open", (id) => selectNow.current(id, false));
    return () => {
      off.then((f) => f());
    };
  }, []);
  const callers = agents.filter((a) => a.lead.status === "blocked" || a.lead.status === "done").length;
  useEffect(() => {
    call("dock_badge", { count: callers }).catch(() => {});
  }, [callers]);

  // 움직임 설정 (주소 값 fps=, motion=은 그 뒤에 덮어쓴다)
  useEffect(() => {
    setFps(settings.fps);
    setMotion(settings.motion);
    // CSS로 도는 것(읽는 중 고리)도 같이 멈춘다
    document.documentElement.classList.toggle("still", !settings.motion || reducedMotion());
  }, [settings.fps, settings.motion]);

  // 에이전트의 활동은 허락 · 안 읽음인 에이전트만 읽는다: 맥 알림에 무엇을 허락해 달라는지 · 마지막 말
  // (일하지 않으니 상태가 바뀔 때 한 번 읽는다). 말풍선(chatter.tsx)은 말할 때 그 에이전트 것만 따로 읽는다
  const viewingId = activeTab?.kind === "agent" ? activeTab.id : null;
  const activities = useActivities(
    agents.filter((a) => a.lead.status === "blocked" || a.lead.status === "done").map((a) => a.lead.id),
    agents,
  );
  const activitiesNow = useRef(activities);
  activitiesNow.current = activities;

  const say = (text: string) => {
    setToast(text);
    window.setTimeout(() => setToast((t) => (t === text ? null : t)), 5000);
  };

  const setRoot = (r: string) => {
    setRootState(r);
    // 미리보기·자가 시험 주소로 연 저장소는 남기지 않는다 (시험용 임시 저장소가 다음에 켤 때 열리지 않게)
    if (!query.has("root") && !query.has("selftest")) remember("ggl.root", r);
  };
  /** 에이전트가 일하는 폴더 → 저장소 맨 위 폴더 */
  const rootOf = async (cwd: string) => {
    if (roots_.current.has(cwd)) return roots_.current.get(cwd)!;
    const found = (await call<string[]>("project_roots", { cwds: [cwd], folders: projectsRef.current }).catch(() => []))[0] ?? null;
    roots_.current.set(cwd, found);
    return found;
  };

  // ── 탭과 칸 ──
  // 탭 하나는 여러 칸으로 나눌 수 있다 (2026-12-30 「창 하나에 다른 여러창을 켜고 싶은데 tmux처럼 드래그해서 옮기기도 하고」 →
  // 캔버스 「칸 나누기」 시안 1). 칸마다 탭 하나이고, 한 탭으로 묶인 것들은 `tabs`에서 늘 붙어 있다. 화면은 tiles.tsx, 셈은 tileTree.ts
  /** 탭의 차례와 묶음을 바꾼다. 없어진 탭의 칸은 옆 칸이 채우고, 칸이 하나만 남으면 보통 탭이 된다 */
  const setLine = (ts: Tab[], gs = groupsRef.current) => {
    tabsRef.current = ts;
    setTabs(ts);
    const next = tidy(gs, (k) => ts.some((t) => t.key === k));
    if (next === groupsRef.current) return;
    groupsRef.current = next;
    setGroups(next);
  };
  const lineNow = () => ({ keys: tabsRef.current.map((t) => t.key), groups: groupsRef.current });
  /** 탭 줄의 그 탭 (보통 탭이면 그 열쇠, 여러 칸 탭이면 묶음 번호) */
  const unitAt = (id: string) => unitsOf(lineNow()).find((u) => u.id === id);
  /** 이 탭(칸)을 본다. 다른 칸을 크게 보던 중이면 되돌린다 */
  const show = (key: string | null) => {
    activeRef.current = key;
    setActive(key);
    const g = key === null ? undefined : groupOf(groupsRef.current, key);
    if (key !== null && g && g.on !== key) setLine(tabsRef.current, groupsRef.current.map((x) => (x === g ? { id: g.id, tree: g.tree, on: key } : x)));
  };
  /** 칸을 누르지 않고 다른 탭으로 간다 (탭 줄 · ⌃Tab). 대화창은 돌려쓰므로(`seat`) 여러 칸 탭이 끼면 포커스가 다른 칸에 남는다: 볼 칸으로 보낸다 */
  const goTab = (key: string | null) => {
    const split = [activeRef.current, key].some((k) => k !== null && groupOf(groupsRef.current, k));
    show(key);
    if (split) focusTerm();
  };
  const addTab = (tab: Tab) => {
    const ts = tabsRef.current;
    if (!ts.some((t) => t.key === tab.key)) {
      // 지금 탭 바로 뒤에 연다 (여러 칸 탭이면 그 칸들 뒤, 지금 탭이 고정 탭이면 고정 탭들 뒤에)
      const now = activeRef.current;
      const home = now === null ? undefined : groupOf(groupsRef.current, now);
      const here = home ? keysOf(home.tree) : [now];
      const cur = Math.max(-1, ...ts.flatMap((t, i) => (here.includes(t.key) ? [i] : [])));
      const at = cur < 0 ? ts.length : Math.max(cur + 1, ts.filter((t) => pinnedRef.current.has(t.key)).length);
      setLine([...ts.slice(0, at), tab, ...ts.slice(at)]);
    }
    show(tab.key);
  };
  const openFile = (f: FileRef) => {
    const key = fileKey(f);
    addTab({ key, kind: "file", file: f });
    setPeek(null);
    setRequest((r) => ({ ...f, key, n: (r?.n ?? 0) + 1 }));
    if (!f.rev) setRecent((r) => [f.path, ...r.filter((p) => p !== f.path)].slice(0, 8));
  };
  /** 에이전트 탭. 한 번 누르면 미리보기 탭 하나를 바꿔 가며 쓰고, `pin`이면 남는 탭으로 연다. 칸에 넣은 것은 미리보기가 아니다 */
  const openAgent = (id: string, pin = false) => {
    const key = `agent:${id}`;
    const title = agents.find((x) => x.lead.id === id)?.lead.title ?? id;
    const ts = tabsRef.current;
    if (ts.some((t) => t.key === key)) {
      if (pin) setLine(ts.map((t) => (t.key === key && t.kind === "agent" ? { ...t, preview: false } : t)));
    } else {
      const tab: Tab = { key, kind: "agent", id, title, preview: !pin };
      const at = ts.findIndex((t) => t.kind === "agent" && t.preview);
      if (at >= 0) setLine(ts.map((t, i) => (i === at ? tab : t)));
      else return addTab(tab);
    }
    show(key);
  };
  const lastGit = useRef<string | null>(savedLastGit());
  /** git 저장소가 아닌 곳(노트 폴더)을 보다가 깃 그래프를 열 때 대신 열 저장소:
   * 열어 둔 깃 그래프 탭 → 마지막에 연 저장소 → 에이전트가 일하는 곳 · 더한 프로젝트 가운데 첫 저장소 */
  const someGit = () => {
    const open = tabsRef.current.flatMap((t) => (t.kind === "git" ? [t.root] : []));
    if (open.length) return open[open.length - 1];
    const git = allRoots.filter((r) => !noteRootsRef.current.has(r));
    const last = lastGit.current;
    return (last && git.includes(last) ? last : git[0]) ?? null;
  };
  /** 깃 그래프 탭. 노트 폴더(git 저장소가 아닌 프로젝트)면 깃 그래프 대신 그 폴더의 파일 목록을 연다
   * (2026-12-17 「옵시디언 파일 추가했는데 .git이 없다면서 안 열리는데」: 깃 그래프의 저장소 고르기에서 볼트를 고르면 git 오류만 떴다) */
  const openGit = (r: string) => {
    if (!noteRootsRef.current.has(r)) {
      lastGit.current = r;
      if (!query.has("root") && !query.has("selftest")) remember("ggl.lastGit", r);
      return addTab({ key: `git:${r}`, kind: "git", root: r });
    }
    setRoot(r);
    setView("files");
    remember("ggl.view", "files");
    say(`${base(r)}는 노트 폴더라 파일 목록으로 열었어요`);
  };
  // 켤 때 열 탭 (설정). 미리보기 주소 값으로 연 때는 그 값을 따른다
  // 새 판으로 바꾸고 켜졌으면 켤 때 열 탭 대신 끄기 전의 탭을 그대로
  useEffect(() => {
    void (async () => {
      const got = await call<{ version: string; keep: Kept } | null>("update_resume").catch(() => null);
      if (got) return resume(got.version, got.keep);
      if ([...query.keys()].length) return;
      if (getSettings().startTab === "git" && root) openGit(root);
    })();
  }, []);
  const resume = (version: string, k: Kept) => {
    for (const [pane, text] of k.drafts) drafts.set(pane, text);
    // 파일은 그 탭을 볼 때 편집기가 스스로 읽는다 (나눈 칸이면 보이는 것 모두)
    setLine(k.tabs, k.groups ?? []);
    pinnedRef.current = new Set(k.pinned);
    setPinned(pinnedRef.current);
    show(k.active);
    const now = k.tabs.find((t) => t.key === k.active);
    if (now?.kind === "agent" || now?.kind === "term") focusTerm();
    say(`Skein ${version}${toward(version)} 업데이트했어요`);
  };
  /** 새 판으로 다시 켜기 전에 기다릴 것: 저장 안 한 글, 키퍼가 쥐지 않아 앱과 같이 꺼지는 터미널 */
  const holdRestart = (): Hold => {
    const dirty = tabs.find((t) => flags[t.key]?.dirty);
    if (dirty) return { tab: dirty.key, text: "파일을 저장하면 다시 켜져요" };
    const shell = tabs.find((t) => t.kind === "term" && !isKeep(t.pane));
    return shell ? { tab: shell.key, text: "터미널을 닫으면 다시 켜져요" } : null;
  };
  const keepTabs = (): Kept => ({
    tabs: tabs.map((t) => (t.kind === "file" ? { ...t, file: again(t.file, ws.current?.line(t.key)) } : t)),
    groups,
    active,
    pinned: [...pinned],
    drafts: [...drafts],
  });
  const updating = useUpdates({ hold: holdRestart, keep: keepTabs });
  const openSettings = () => addTab({ key: "settings", kind: "settings" });
  const openTodo = () => addTab({ key: "todo", kind: "todo" });
  /** 할 일 단축키: 깃 그래프처럼 보고 있으면 닫는다. 아직 아무것도 안 이었으면 잇는 곳으로 */
  const toggleTodo = () => {
    if (activeTab?.kind === "todo") return closeTab(activeTab.key);
    // 켠 직후라 이었는지 아직 모르면(null) 연다 (안 이었으면 위의 effect가 닫는다)
    if (todos?.on !== false) return openTodo();
    showSettingsSection("todo");
    openSettings();
  };
  const saveProjects = (ps: string[]) => {
    setProjects(ps);
    remember("ggl.projects", JSON.stringify(ps));
  };
  /** 폴더 고르기 창(⌘·⇧로 여러 개)으로 프로젝트를 더하고 고른 첫 저장소를 `then`으로 연다.
   * 프로젝트는 한 목록(`ggl.projects`)이라 어디서 더해도 에이전트 목록·파일·깃 그래프에 같이 보인다.
   * 고른 저장소가 있으면 true (그만뒀거나 못 더했으면 false: 프로젝트 추가 창이 그대로 남는다) */
  const addProject = async (then?: (r: string) => void): Promise<boolean> => {
    try {
      const { roots: picked, skipped } = await call<{ roots: string[]; skipped: string[] }>("pick_projects", {
        start: root ?? undefined,
      });
      if (!picked.length && !skipped.length) return false;
      const fresh = picked.filter((r) => !projects.includes(r));
      if (fresh.length) saveProjects([...projects, ...fresh]);
      // 고른 첫 폴더가 노트 폴더인지 먼저 알아 둔다 (`then`이 깃 그래프여도 파일 목록으로 열게)
      if (picked.length) {
        const git = await call<string[]>("project_roots", { cwds: [picked[0]] }).catch(() => [picked[0]]);
        markNote(picked[0], git.length === 0);
        then?.(picked[0]);
      }
      const names = (rs: string[]) => rs.map(base).join(", ");
      say(
        [
          fresh.length && `${names(fresh)} 프로젝트를 더했어요`,
          picked.length > fresh.length && `${names(picked.filter((r) => !fresh.includes(r)))}는 이미 있어요`,
          skipped.length && `너무 큰 폴더라 못 더했어요: ${names(skipped)}`,
        ]
          .filter(Boolean)
          .join(" · "),
      );
      return picked.length > 0;
    } catch (e) {
      say(String(e));
      return false;
    }
  };
  /** GitHub에서 받은 저장소를 프로젝트로 더한다 (받기는 github.tsx 창이 한다) */
  const cloned = (r: string, existed: boolean) => {
    const fresh = !projects.includes(r);
    if (fresh) saveProjects([...projects, r]);
    adding?.then?.(r);
    setAdding(null);
    say(
      existed
        ? `${base(r)} 저장소는 이미 받아 둔 것이라 받지 않고 ${fresh ? "프로젝트로 더했어요" : "그대로 열었어요"}`
        : `${base(r)} 저장소를 받아서 ${fresh ? "프로젝트로 더했어요" : "열었어요"}`,
    );
  };
  /** GitHub 목록에서 이 맥에 이미 있는 저장소 열기: 프로젝트로 더하고 파일 목록으로 (열 곳이 따로 있으면 그곳으로) */
  const openHere = (r: string) => {
    if (!projects.includes(r)) saveProjects([...projects, r]);
    if (adding?.then) adding.then(r);
    else {
      setRoot(r);
      setView("files");
    }
    setAdding(null);
  };
  const toggleGit = async () => {
    if (activeTab?.kind === "git") return closeTab(activeTab.key);
    // 에이전트 탭을 보고 있으면 그 에이전트의 저장소 (에이전트 머리의 깃 단추를 뺀 대신, 2026-12-16)
    const here = activeAgent ? await rootOf(activeAgent.lead.cwd) : root;
    // 노트 폴더처럼 git 저장소가 아니면 있는 저장소로 연다 (2026-12-17 「깃 저장소가 아닌 파일에서 작업하면 깃 그래프가
    // 안 열리는데 그냥 열리게」: 「git 저장소가 아니에요」만 떠서 파일 목록을 다른 저장소로 바꿔야 열렸다). 파일 목록은 그대로 둔다
    const r = here && !noteRootsRef.current.has(here) ? here : someGit();
    if (r) openGit(r);
    else addProject(openGit);
  };
  /** 탭을 뺀다. `remember`면 ⇧⌘T로 다시 열 수 있게 적어 둔다 (못 연 파일 · 종료한 에이전트처럼 다시 열 수 없는 것은 false) */
  const removeTab = (key: string, remember = true) => {
    const ts = tabsRef.current;
    const i = ts.findIndex((t) => t.key === key);
    if (i < 0) return;
    const line = lineNow();
    const home = groupOf(line.groups, key);
    if (remember) {
      const gone = { tab: ts[i], line: closingLine.current.get(key) };
      closedTabs.current = closedTabs.current.flatMap((c) => {
        const others = c.tabs.filter((x) => x.tab.key !== key);
        return others.length ? [{ ...c, tabs: others }] : [];
      });
      if (closing.current) closing.current.tabs.push(gone);
      else closedTabs.current = [...closedTabs.current, { tabs: [gone], at: i, pinned: pinnedRef.current.has(key), tree: home?.tree, on: key }].slice(-20);
    }
    closingLine.current.delete(key);
    if (pinnedRef.current.has(key)) {
      const next = new Set(pinnedRef.current);
      next.delete(key);
      pinnedRef.current = next;
      setPinned(next);
    }
    const next = activeRef.current === key ? nextOf(line, key) : activeRef.current;
    // 이어서 다른 탭을 닫을 때(끈 자리의 터미널 탭 + 에이전트 탭) 다음 닫기가 이 결과에서 시작하게 여기서 바로 바뀐다
    setLine(ts.filter((t) => t.key !== key));
    if (next !== activeRef.current) {
      show(next);
      if (next !== null && (home || groupOf(groupsRef.current, next))) focusTerm();
    }
    setFlags(({ [key]: _, ...others }) => others);
  };
  const closeTab = (key: string) => {
    const tab = tabsRef.current.find((t) => t.key === key);
    if (tab?.kind === "file" && ws.current) {
      const line = ws.current.line(key);
      if (line) closingLine.current.set(key, line);
      ws.current.close(key);
    } else removeTab(key);
  };
  /** 탭 고정 · 고정 풀기: 고정하면 고정 탭들 맨 뒤로, 풀면 고정 탭들 바로 뒤로 옮긴다. 에이전트 미리보기 탭은 남는 탭이 된다 */
  const togglePin = (id: string) => {
    const mine = unitAt(id)?.keys;
    if (!mine) return;
    const next = new Set(pinnedRef.current);
    const pin = !next.has(mine[0]);
    for (const k of mine) pin ? next.add(k) : next.delete(k);
    const ts = tabsRef.current;
    const others = ts.filter((t) => !mine.includes(t.key));
    const at = others.filter((t) => next.has(t.key)).length;
    const moved = ts.filter((t) => mine.includes(t.key)).map((t) => (t.kind === "agent" ? { ...t, preview: false } : t));
    setLine([...others.slice(0, at), ...moved, ...others.slice(at)]);
    pinnedRef.current = next;
    setPinned(next);
  };
  /** 다시 열 수 있나: 끝난 에이전트 · 꺼진 터미널 · 다 끊은 할 일은 아니다 */
  const canReopen = (t: Tab) => {
    if (t.kind === "agent") return agents.some((a) => a.lead.id === t.id.split("/")[0]) || !!office?.shells.some((x) => x.pane === t.id);
    if (t.kind === "term") return !!office?.shells.some((x) => x.pane === t.pane);
    return t.kind !== "todo" || !!todos?.on;
  };
  /** ⇧⌘T · 탭 메뉴: 마지막에 닫은 탭을 있던 자리에 다시 연다 (파일은 그 커서 줄로, 고정이었으면 고정으로, 나눈 칸이었으면 그 모양으로).
   *  다시 열 수 없는 것은 건너뛰고 그 앞 것을 연다 */
  const reopenTab = () => {
    while (closedTabs.current.length) {
      const c = closedTabs.current.pop()!;
      const ts = tabsRef.current;
      const there = c.tabs.find((x) => ts.some((t) => t.key === x.tab.key));
      const back = c.tabs.filter((x) => !ts.some((t) => t.key === x.tab.key) && canReopen(x.tab));
      if (!back.length) {
        if (there) return goTab(there.tab.key);
        continue;
      }
      const fresh = back.map(({ tab: t, line }): Tab =>
        t.kind === "agent" ? { ...t, preview: false } : t.kind === "file" ? { ...t, file: again(t.file, line) } : t,
      );
      const keys = fresh.map((t) => t.key);
      const line = lineNow();
      const { tree, home } = c.tree ? rejoin(c.tree, keys, line) : { tree: { key: keys[0] }, home: undefined };
      const all = keysOf(tree);
      // 같이 있던 칸이 아직 열려 있으면 그 옆으로, 아니면 있던 자리로 (여러 칸 탭의 칸들 사이로는 끼지 않게 그 뒤로)
      const stay = all.filter((k) => !keys.includes(k));
      const pins = ts.filter((t) => pinnedRef.current.has(t.key)).length;
      let at = c.pinned ? Math.min(c.at, pins) : Math.min(Math.max(c.at, pins), ts.length);
      const homeAt = (i: number) => ts[i] && groupOf(line.groups, ts[i].key);
      while (homeAt(at) && homeAt(at) === homeAt(at - 1)) at++;
      const order = stay.length ? gather(line.keys, all, stay) : gather([...line.keys.slice(0, at), all[0], ...line.keys.slice(at)], all, [all[0]]);
      const on = keys.includes(c.on) ? c.on : keys[0];
      const pool = [...ts, ...fresh];
      setLine(
        order.map((k) => pool.find((t) => t.key === k)!),
        isLeaf(tree) ? line.groups : [...tidy(line.groups, (k) => !all.includes(k)), { id: home?.id ?? groupId(line.groups), tree, on }],
      );
      if (stay.length ? pinnedRef.current.has(stay[0]) : c.pinned) {
        pinnedRef.current = new Set([...pinnedRef.current, ...keys]);
        setPinned(pinnedRef.current);
      }
      show(on);
      if (!isLeaf(tree) || fresh[0].kind === "agent" || fresh[0].kind === "term") focusTerm();
      return;
    }
    say("다시 열 탭이 없어요");
  };
  /** 탭 메뉴 「경로 복사」: 저장소 안이면 저장소에서부터, 밖이면 전체 경로. 편집기 탭이면 커서 줄을 붙인다 (`src/App.tsx:285`) */
  const copyPath = (t: Extract<Tab, { kind: "file" }>) => {
    const f = t.file;
    const path = allRoots.includes(f.root) ? f.path : `${f.root}/${f.path}`;
    const line = ws.current?.line(t.key);
    const text = line ? `${path}:${line}` : path;
    navigator.clipboard.writeText(text).then(
      () => say(`경로를 복사했어요 · ${text}`),
      (e) => say(`복사하지 못했어요: ${e}`),
    );
  };
  /** 탭들을 한 번에 닫는다 (탭 오른쪽 클릭 메뉴, 2026-12-17). 저장 안 한 파일은 글을 잃지 않게 남긴다 (휴지통 삭제와 같은 규칙).
   *  지금 탭이 닫히면 `keep`(오른쪽 클릭한 탭)으로 옮긴다. 여러 칸 탭은 다시 열 때도(⇧⌘T) 나눠 놓은 모양 그대로 한꺼번에 열린다 */
  const closeTabs = (ids: string[], keep: string | null) => {
    const us = ids.flatMap((id) => unitAt(id) ?? []);
    const dirty = (k: string) => !!flags[k]?.dirty;
    for (const u of us) {
      const c: Closed | null = u.group
        ? { tabs: [], at: tabsRef.current.findIndex((t) => u.keys.includes(t.key)), pinned: pinnedRef.current.has(u.keys[0]), tree: u.group.tree, on: u.group.on }
        : null;
      closing.current = c;
      u.keys.filter((k) => !dirty(k)).forEach(closeTab);
      closing.current = null;
      if (c?.tabs.length) closedTabs.current = [...closedTabs.current, c].slice(-20);
    }
    const to = keep !== null && active !== null && !tabsRef.current.some((t) => t.key === active) ? unitAt(keep) : undefined;
    if (to) goTab(to.group?.on ?? to.id);
    const kept = us.flatMap((u) => u.keys).filter(dirty).length;
    if (kept) say(`저장 안 한 탭 ${kept}개는 남겨 뒀어요`);
  };
  /** 탭 줄의 탭을 닫는다. 파일 하나면 저장 안 했을 때 편집기가 묻는다 */
  const closeUnit = (id: string) => (unitAt(id)?.group ? closeTabs([id], null) : closeTab(id));
  const cycleTab = (step: number) => {
    const us = unitsOf(lineNow());
    const i = us.findIndex((u) => active !== null && u.keys.includes(active));
    const to = us[(i + step + us.length) % us.length];
    if (to) goTab(to.group?.on ?? to.id);
  };
  /** 끌던 것(칸 머리 · 탭 · 왼쪽 목록의 에이전트와 터미널)을 놓았다 */
  const land = (c: Carried, to: Target) => {
    const ts = tabsRef.current;
    const pool = ts.some((t) => t.key === c.tab.key) ? ts : [...ts, c.tab];
    const next = landed(lineNow(), c.tab.key, c.from === "tab", to);
    // 칸으로 들어가면 고정도 그 탭을 따른다
    const pins = new Set(pinnedRef.current);
    const home = groupOf(next.groups, next.on);
    if (home && to.at === "tile" && (to.side !== "center" || groupOf(groupsRef.current, to.key)))
      for (const k of keysOf(home.tree)) pinnedRef.current.has(to.key) ? pins.add(k) : pins.delete(k);
    const moved = next.keys.map((k) => {
      const t = pool.find((x) => x.key === k)!;
      return t.kind === "agent" && t.preview && groupOf(next.groups, k) ? { ...t, preview: false } : t;
    });
    setLine([...moved.filter((t) => pins.has(t.key)), ...moved.filter((t) => !pins.has(t.key))], next.groups);
    pinnedRef.current = pins;
    setPinned(pins);
    show(next.on);
    focusTerm();
  };
  /** 칸 머리를 두 번 눌렀다: 그 칸을 크게 보고, 다시 두 번 누르면 되돌린다 */
  const zoomTile = (key: string) =>
    setLine(tabsRef.current, groupsRef.current.map((g) => (keysOf(g.tree).includes(key) ? { ...g, on: key, zoom: !g.zoom } : g)));
  /** 깃 그래프에서 다른 저장소를 골랐다: 그 탭이 그 저장소의 깃 그래프가 된다 (칸이면 그 자리 그대로) */
  const changeGit = (key: string, r: string) => {
    const next = `git:${r}`;
    if (!groupOf(groupsRef.current, key)) closeTab(key);
    else if (!noteRootsRef.current.has(r) && !tabsRef.current.some((t) => t.key === next)) {
      if (pinnedRef.current.has(key)) {
        pinnedRef.current = new Set([...pinnedRef.current].map((k) => (k === key ? next : k)));
        setPinned(pinnedRef.current);
      }
      setLine(
        tabsRef.current.map((t) => (t.key === key ? { key: next, kind: "git", root: r } : t)),
        groupsRef.current.map((g) => (keysOf(g.tree).includes(key) ? { ...g, tree: put(g.tree, key, { key: next }), on: next } : g)),
      );
    }
    openGit(r);
  };

  const showView = (v: View) => {
    // 접어 뒀으면 파일은 펴지 않고 옆 카드로 (누를 때마다 열고 닫는다)
    if (!view && v !== "agents") return setPeek((cur) => (cur === v ? null : v));
    setView((cur) => (cur === v ? null : v));
    remember("ggl.view", v);
  };
  // 탭을 고르면 옆 패널이 따라간다 (2026-12-09 「탭에서 파일을 고르면 사이드에서 파일이 골라지도록」·「에이전트를 고르면 에이전트 사이드가
  // 열리도록」): 파일 탭 = 파일 패널(그 파일의 저장소로 바꾸고, 폴더를 펼쳐 그 줄을 칠하고 보이게), 에이전트 탭 = 에이전트 패널(그 줄),
  // 터미널 탭 = 에이전트 패널의 터미널 줄. 지금 탭이 바뀔 때와 이미 고른 탭을 다시 누를 때.
  // 옆 패널을 접어 뒀으면(⌘B) 펴지 않는다. 미리보기 주소에 view=를 주면 그 패널을 지킨다
  const followTab = (t: Tab | undefined, inside = false) => {
    if (!t || query.has("view")) return;
    // 한 탭의 칸 사이를 오갈 때는 목록에서 고른 줄만: 칸을 누를 때마다 옆 패널이 파일과 에이전트로 바뀌면 정신없다
    if (inside) return setSelected((s) => (t.kind !== "agent" ? null : s?.split("/")[0] === t.id ? s : t.id));
    if (t.kind === "file") {
      if (t.file.rev) return;
      // 프로젝트 밖 파일(끌어 놓은 바탕화면 사진, ⌘+클릭한 ~/Desktop 스크린숏)은 파일 목록에 없으니 패널을 그대로 둔다
      // (2026-12-11 「사이드에 파일목록으로 바뀌는데 파일에 없으면 바뀌지않게」)
      if (!allRoots.includes(t.file.root)) return;
      if (t.file.root !== root) setRoot(t.file.root);
      // 파일 내용 찾기 패널이면 그대로 (찾은 곳을 눌러 연 파일 탭이 패널을 파일 목록으로 바꾸지 않게)
      setView((v) => (v && v !== "search" ? "files" : v));
    } else if (t.kind === "agent" || t.kind === "term") {
      setView((v) => (v ? "agents" : v));
      // 팀원 줄을 골라 둔 것이면 그대로 (같은 팀장의 탭)
      setSelected((s) => (t.kind === "term" ? null : s?.split("/")[0] === t.id ? s : t.id));
    }
  };
  useEffect(() => followTab(tabs.find((x) => x.key === active), active !== null && seen.current.includes(active)), [active]);
  useEffect(() => {
    const home = active === null ? undefined : groupOf(groups, active);
    seen.current = home ? keysOf(home.tree) : [];
  });
  // 도크를 펴면 카드는 접는다 (다시 접었을 때 떠 있지 않게)
  useEffect(() => {
    if (view) setPeek(null);
  }, [view]);
  /** 파일 내용 찾기 (⇧⌘F, VS Code처럼): 옆 패널을 찾기로 바꾸고 (접어 뒀으면 옆 카드로) 찾을 글 칸에 포커스.
   *  편집기에서 한 줄 안의 글을 골라 두었으면 그 글로 찾는다 */
  const openSearch = () => {
    const inEditor = !!document.activeElement?.closest(".cm-editor");
    const sel = inEditor ? (window.getSelection()?.toString() ?? "") : "";
    if (view) {
      setView("search");
      remember("ggl.view", "search");
    } else setPeek("search");
    setSearchAsk((a) => ({ n: a.n + 1, seed: sel.trim() && !sel.includes("\n") ? sel : null }));
  };
  const openQuick = () => {
    if (!root) return say("저장소를 먼저 골라 주세요");
    setQuick("");
  };

  // 켠 뒤 잠깐 쉬었다가 대화창 코드(xterm.js)를 미리 읽어 둔다. 처음 에이전트를 누를 때 멈칫하지 않게.
  useEffect(() => {
    const timer = window.setTimeout(() => void import("./AgentTerminal"), 3000);
    return () => window.clearTimeout(timer);
  }, []);

  // ── 테마 ──
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    remember("ggl.theme", theme);
  }, [theme]);

  // ── 에이전트 (키퍼) ──
  useEffect(() => {
    const apply = (next: Office) => {
      setOffice(next);
      // 지금 보는 저장소에서 일하는 에이전트의 상태가 바뀌면 파일을 고쳤을 수 있다: 바뀐 파일 표시와 깃 그래프를 다시 읽는다.
      // 다른 저장소의 에이전트까지 따라가면 큰 저장소에서 git을 쓸데없이 자주 돌렸다 (Sun-Onboarding 한 번에 70~130ms).
      // 몰려오면 1.5초에 한 번으로 모은다.
      let here = false;
      for (const a of agentsOf(next)) {
        const before = lastStatus.current.get(a.lead.id);
        lastStatus.current.set(a.lead.id, a.lead.status);
        const mine = watched.current.some((r) => a.lead.cwd.startsWith(r));
        if (before !== undefined && before !== a.lead.status && mine) here = true;
        // 허락을 기다리거나 일을 끝냈다: 창이 뒤에 있으면 알린다 (몰리면 묶어서 한 번)
        if (before !== undefined && before !== a.lead.status && (a.lead.status === "blocked" || a.lead.status === "done")) {
          alerts.current.add(a.lead.id);
          window.clearTimeout(alertTimer.current);
          alertTimer.current = window.setTimeout(() => {
            const ids = [...alerts.current];
            alerts.current.clear();
            alertNow.current(ids);
          }, ALERT_GATHER_MS);
        }
      }
      if (here && stampTimer.current === undefined) {
        stampTimer.current = window.setTimeout(() => {
          stampTimer.current = undefined;
          setStamp((n) => n + 1);
        }, 1500);
      }
    };
    call<Office>("office").then(apply);
    const off = listenTo<Office>("office-changed", apply);
    return () => {
      off.then((f) => f());
    };
  }, []);

  // 저장소 고르기: 에이전트들이 일하는 곳
  const cwdKey = [...new Set(desks.map((d) => d.cwd))].sort().join("|");
  useEffect(() => {
    if (!office) return;
    const cwds = cwdKey ? cwdKey.split("|") : [];
    call<string[]>("project_roots", { cwds, folders: projects })
      .then((rs) => {
        setRoots(rs);
        if (!root && rs.length) setRoot(rs[0]);
      })
      .catch(() => {});
  }, [cwdKey, office !== null, root === null, projects.join("|")]);
  // 지난번에 고른 저장소가 지워졌거나 git 저장소가 아니면 버리고 에이전트가 일하는 곳으로 (더해 둔 노트 폴더는 git이 아니어도 둔다)
  useEffect(() => {
    if (!root) return;
    call<string[]>("project_roots", { cwds: [root], folders: projects })
      .then((rs) => {
        if (rs.length === 0) setRootState(null);
      })
      .catch(() => {});
  }, [root]);

  // 그 저장소의 파일 목록 (파일 패널이나 ⌘P를 쓸 때만)과 바뀐 파일
  const needFiles = view === "files" || peek === "files" || quick !== null;
  /** 파일 패널의 새로 읽기를 눌렀다: 다 읽을 때까지 그 단추에 도는 고리 (뒤에서 다시 읽을 때는 조용히) */
  const [filesLoading, setFilesLoading] = useState(0);
  const refreshAsked = useRef(false);
  const filesSpin = useShowBusy(filesLoading > 0 && refreshAsked.current);
  useEffect(() => {
    if (filesLoading === 0) refreshAsked.current = false;
  }, [filesLoading]);
  const reading = <T,>(p: Promise<T>) => {
    setFilesLoading((n) => n + 1);
    return p.finally(() => setFilesLoading((n) => n - 1));
  };
  useEffect(() => {
    setFiles(null);
  }, [root]);
  useEffect(() => {
    if (!root || !needFiles) return;
    reading(call<string[]>("list_files", { root }))
      .then(setFiles)
      .catch((e) => say(String(e)));
  }, [root, needFiles, stamp]);
  useEffect(() => {
    if (!root) return;
    const at = root;
    reading(call<Project>("project", { cwd: at }))
      .then((p) => (setProject(p), markNote(at, false)))
      .catch((e) => (setProject(null), /git 저장소가 아니/.test(String(e)) && markNote(at, true)));
  }, [root, stamp]);
  // 더해 둔 프로젝트마다 git 저장소인지 (깃 그래프의 저장소 고르기에서 노트 폴더를 빼고, 골라도 파일 목록으로)
  useEffect(() => {
    for (const p of projects)
      call<string[]>("project_roots", { cwds: [p] })
        .then((git) => markNote(p, git.length === 0))
        .catch(() => {});
  }, [projects.join("|")]);

  // ── 화면 확인용: 주소 뒤 ?pick=&git=1&root=&edit=&diff=1&quick=1|<검색어>&add=1&github=1|<검색어>&split=<칸>,<칸>… (앱은 GGL_OFFICE_OPEN) ──
  /** 칸 = 에이전트 id · `git` · `todo` · `settings` · `root=` 저장소의 파일 경로. 둘이면 좌우, 셋이면 왼쪽 하나에 오른쪽 둘, 넷이면 둘씩 */
  const openSplit = (items: string[], r: string | null) => {
    const made = items.map((it): Tab => {
      const a = agents.find((x) => x.lead.id === it);
      if (a) return { key: `agent:${it}`, kind: "agent", id: it, title: a.lead.title, preview: false };
      if (it === "todo" || it === "settings") return { key: it, kind: it };
      if (it === "git") return { key: `git:${r}`, kind: "git", root: r ?? "" };
      const file = { root: r ?? "", path: it };
      return { key: fileKey(file), kind: "file", file };
    });
    const cut = (keys: string[], dir: "x" | "y"): Tree => {
      if (keys.length === 1) return { key: keys[0] };
      const [mid, other] = [keys.length >> 1, dir === "x" ? "y" : "x"] as const;
      return { dir, at: 0.5, a: cut(keys.slice(0, mid), other), b: cut(keys.slice(mid), other) };
    };
    const keys = made.map((t) => t.key);
    setLine(made, made.length > 1 ? [{ id: "split:1", tree: cut(keys, "x"), on: keys[0] }] : []);
    show(keys[0]);
    focusTerm();
  };
  useEffect(() => {
    if (!office) return;
    (async () => {
      const q = [...query.keys()].length ? query : new URLSearchParams(await call<string>("dev_query").catch(() => ""));
      const r = q.get("root");
      if (r) setRoot(r);
      const path = q.get("edit");
      if (r && path) openFile({ root: r, path, diff: q.get("diff") === "1" });
      if (r && q.get("git") === "1") openGit(r);
      // 설정 탭 (settings=1, 묶음을 바로 보려면 settings=<묶음 id> 예: lab)
      const st = q.get("settings");
      if (st && st !== "1") showSettingsSection(st as Parameters<typeof showSettingsSection>[0]);
      if (st) openSettings();
      if (q.get("todo")) openTodo();
      if (q.get("pick")) select(q.get("pick")!, false);
      if (q.get("split")) openSplit(q.get("split")!.split(","), r);
      const qo = q.get("quick");
      if (qo) setQuick(qo === "1" ? "" : qo);
      // 프로젝트 추가 창 (add=1), 그 창의 GitHub 목록 (github=1 또는 찾을 글)
      if (q.get("add") === "1") setAdding({ step: "choose" });
      const gh = q.get("github");
      if (gh) setAdding({ step: "github", initial: gh === "1" ? "" : gh });
      const v = q.get("view");
      if (v === "agents" || v === "files" || v === "search") setView(v);
      // 옆 패널을 접은 모양 (아이콘 줄이 동그라미 도크가 된다)
      if (v === "none") setView(null);
      // 파일 내용 찾기 패널을 그 글로 (search=<글>)
      const sq = q.get("search");
      if (sq) {
        setView("search");
        setSearchAsk((a) => ({ n: a.n + 1, seed: sq }));
      }
      // 실험실 › 채팅 보기를 이번 실행에만 켠다 (chat=1, 설정에 남기지 않는다)
      if (q.get("chat") === "1") setSettings({ labChat: true }, { save: false });
      // 실험실 › 진행 단계 보기 (steps=1, 이번 실행에만)
      if (q.get("steps") === "1") setSettings({ labSteps: true }, { save: false });
      if (q.get("motion") === "off") stopMotion();
      if (q.get("motion") === "always") alwaysMove();
      if (q.get("fps")) setFps(Number(q.get("fps")));
      const test = q.get("selftest");
      if (test) import("./selftest").then((m) => m.run(test, q.get("log") ?? "/tmp/ggl-selftest.log", q));
    })();
  }, [office !== null]);

  // ── 단축키 (키는 shortcuts.ts의 표, 설정 → 단축키에서 바꾼다) ──
  // 창에서 가장 먼저(capture) 잡아서 편집기·대화창보다 앞선다: 사람이 정한 키가 편집기 키(⌘D 같은)와 겹쳐도 어디서나 같게.
  // 잡은 키는 편집기·대화창(xterm)에 가지 않는다 (예전엔 ⌃Tab을 xterm이 Tab으로 바꿔 에이전트에 보냈다). 설정에서 키를 받는 중이면 건드리지 않는다
  useEffect(() => {
    const run: Record<string, () => boolean | void> = {
      quickOpen: () => openQuick(),
      findFiles: () => openSearch(),
      git: () => void toggleGit(),
      todo: () => toggleTodo(),
      settings: () => openSettings(),
      agents: () => showView("agents"),
      files: () => showView("files"),
      side: () => setView((v) => (v ? null : "agents")),
      closeTab: () => (active ? closeTab(active) : false),
      reopenTab: () => reopenTab(),
      nextTab: () => cycleTab(1),
      prevTab: () => cycleTab(-1),
      nextNeed: () => goNeed(),
      newTab: () => {
        setAddFolder(null);
        setAddMenu(addMenu && !addFolder ? null : (addButton.current?.getBoundingClientRect() ?? null));
      },
    } satisfies Partial<Record<ShortcutId, () => boolean | void>>;
    const onKey = (e: KeyboardEvent) => {
      if (isRecording()) return;
      // ⌥1–9: 목록 차례의 N번째 에이전트 (바꿀 수 없다, 설정 → 단축키에 적어 둔다). 그 에이전트가 없으면 키는 그대로 간다
      if (e.altKey && !e.metaKey && !e.ctrlKey && !e.shiftKey && /^Digit[1-9]$/.test(e.code)) {
        const a = listOrder(agents)[Number(e.code.slice(5)) - 1];
        if (!a) return;
        e.preventDefault();
        e.stopPropagation();
        return void select(a.lead.id, false);
      }
      const id = which(e, true);
      if (!id || run[id]?.() === false) return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  // ── 끌어 놓은 파일 (drops.ts): 대화창 위가 아니면 새 탭으로 연다 (2026-12-11 「사진을 끌어오면 새로운 탭에서 사진이 열리게」).
  // 저장소 안 파일은 그 저장소의 파일로, 밖이면 그 파일이 든 폴더를 root로 (`shown_files`). 대화창 위는 AgentTerminal이 대화에 붙인다
  /** 대화창 밖에서 끄는 중인 파일들 (탭 줄에 새 탭이 생길 자리를 보여 준다) */
  const [dropTab, setDropTab] = useState<string[] | null>(null);
  const openDropped = async (paths: string[]) => {
    const found: (FileRef | null)[] = await call<(FileRef | null)[]>("shown_files", { pane: "", cwd: null, paths, roots: allRoots }).catch(() => []);
    const files = found.filter((f): f is FileRef => !!f);
    for (const f of files) openFile({ root: f.root, path: f.path });
    if (files.length < paths.length) say(files.length ? "폴더는 빼고 열었어요" : "폴더는 탭으로 열 수 없어요");
  };
  const openDroppedNow = useRef(openDropped);
  openDroppedNow.current = openDropped;
  useEffect(
    () =>
      onDrop((d) => {
        if (d.type === "leave") return setDropTab(null);
        // 파일 패널 위는 그 폴더에 넣는다 (FilesPanel → dropIn)
        const here = !overTerminal(d.x, d.y) && dropFolder(d.x, d.y) === null;
        // over 알림은 같은 경로 배열을 다시 주므로 끄는 동안 다시 그리지 않는다
        if (d.type !== "drop") return setDropTab(here ? d.paths : null);
        setDropTab(null);
        if (here && d.paths.length) void openDroppedNow.current(d.paths);
      }),
    [],
  );

  // ── 파일 패널에 끌어 놓은 파일·폴더를 그 폴더에 복사 (2026-12-11 「바탕화면에서 파일을 왼쪽 파일트리에 끌어다 놓으면 파일이 생기도록
  // vscode 처럼」, `files.rs`의 `copy_in`). 같은 이름이 있으면 먼저 묻고(덮어쓰기 · 둘 다 두기 · 그만두기), 파일 하나면 VS Code처럼 연다
  const [clash, setClash] = useState<{ root: string; dir: string; paths: string[]; taken: string[] } | null>(null);
  const dropIn = async (paths: string[], dir: string, mode: "ask" | "replace" | "keep") => {
    const at = root;
    if (!at) return;
    setClash(null);
    let got: { copied: string[]; taken: string[] };
    try {
      got = await call("copy_in", { root: at, dir, paths, clash: mode });
    } catch (e) {
      return say(String(e));
    }
    if (got.taken.length) return setClash({ root: at, dir, paths, taken: got.taken });
    setStamp((n) => n + 1);
    const list = await call<string[]>("list_files", { root: at }).catch(() => null);
    const { copied } = got;
    // 「둘 다 두기」로 이름이 바뀐 것, .gitignore에 걸리거나 빈 폴더라 목록에 안 나오는 것
    const renamed = copied.filter((p, i) => base(p) !== base(paths[i] ?? p)).map(base);
    const hidden = list ? copied.filter((p) => !list.some((f) => f === p || f.startsWith(`${p}/`))).length : 0;
    const where = `${dir || base(at)}/`;
    say(
      (copied.length === 1 ? `${where}에 넣었어요 · ${base(copied[0])}` : `${where}에 ${copied.length}개 넣었어요`) +
        (renamed.length && copied.length > 1 ? ` · 이름 바꿈 ${renamed.join(", ")}` : "") +
        (hidden ? ` · ${hidden === copied.length ? "" : `${hidden}개는 `}.gitignore에 걸리거나 빈 폴더라 목록엔 안 보여요` : ""),
    );
    if (copied.length === 1 && list?.includes(copied[0])) openFile({ root: at, path: copied[0] });
  };

  // ── 파일 트리 오른쪽 클릭 → 휴지통으로 (2026-12-11 「삭제하는 기능도 만들어줘야지」, `files.rs`의 `trash`).
  // 그 파일(폴더면 안의 파일)을 보던 탭은 닫는다. 고치고 저장 안 한 탭은 글을 잃지 않게 남긴다 (저장하면 다시 생긴다)
  /** 파일 트리의 새 파일 · 새 폴더 (2026-12-17 노트 폴더): 만들고 파일이면 바로 탭으로 연다 */
  const createIn = async (path: string, folder: boolean) => {
    const at = root;
    if (!at) return;
    try {
      await call("create_file", { root: at, path, folder });
    } catch (e) {
      return say(String(e));
    }
    setStamp((n) => n + 1);
    if (!folder) openFile({ root: at, path });
    say(`만들었어요 · ${base(path)}${folder ? "/" : ""}`);
  };
  const trashIn = async (path: string, dir: boolean) => {
    const at = root;
    if (!at) return;
    try {
      await call("trash_files", { root: at, paths: [path] });
    } catch (e) {
      return say(String(e));
    }
    const gone = (p: string) => p === path || (dir && p.startsWith(`${path}/`));
    const hit = tabsRef.current.filter((t) => t.kind === "file" && t.file.root === at && !t.file.rev && gone(t.file.path));
    const kept = hit.filter((t) => flags[t.key]?.dirty);
    hit.filter((t) => !flags[t.key]?.dirty).forEach((t) => closeTab(t.key));
    setStamp((n) => n + 1);
    say(`삭제했어요 · ${base(path)}${dir ? "/" : ""}${kept.length ? ` · 저장 안 한 탭 ${kept.length}개는 남겨 뒀어요` : ""}`);
  };

  /** 목록에서 에이전트(또는 팀원)를 눌렀다: 그 팀장의 탭을 오른쪽에 연다 */
  const select = async (id: string, pin: boolean) => {
    setSelected(id);
    openAgent(id.split("/")[0], pin);
    focusTerm();
    const d = desks.find((x) => x.id === id);
    const r = d && (await rootOf(d.cwd));
    if (r) setRoot(r);
  };
  const end = async (pane: string) => {
    setEnding((e) => [...e, pane]);
    setErrors(({ [pane]: _, ...rest }) => rest);
    const shell = office?.shells.find((s) => s.pane === pane);
    const title = desks.find((d) => d.pane === pane)?.title ?? (shell ? shellName(shell.cwd) : pane);
    try {
      await call("end_agent", { pane });
      // 끈 자리에 붙은 탭도 닫는다: 터미널 탭, 에이전트 탭 (끝난 에이전트의 셸을 터미널로도 열었으면 둘 다).
      // 2026-12-10 「사이드에서 종료시켰는데 탭에 여전히 남아 있어」
      removeTab(`term:${pane}`, false);
      removeTab(`agent:${pane}`, false);
      say(shell ? `터미널을 껐어요 · ${title}` : `종료했어요 · ${title}`);
    } catch (e) {
      setErrors((x) => ({ ...x, [pane]: String(e) }));
    } finally {
      setEnding((e) => e.filter((p) => p !== pane));
    }
  };
  /** 다시 켜기 (2026-12-29): 같은 자리 번호 · 같은 대화로 에이전트만 껐다 켠다. 열려 있던 탭은 그대로고 대화창이 새 자리에 다시 붙는다 */
  const restart = async (pane: string) => {
    if (restarting.includes(pane)) return;
    setRestarting((r) => [...r, pane]);
    setErrors(({ [pane]: _, ...rest }) => rest);
    const title = desks.find((d) => d.pane === pane)?.title ?? pane;
    try {
      await call("restart_agent", { pane });
      say(`다시 켰어요 · ${title}`);
    } catch (e) {
      setErrors((x) => ({ ...x, [pane]: String(e) }));
    } finally {
      setRestarting((r) => r.filter((p) => p !== pane));
    }
  };
  /** 비교 칸의 AI 단추: 고른 줄을 그 에이전트 탭 입력칸에 `경로:줄` + 인용으로 붙인다 (보내기는 사람이 Enter) */
  const askAgent = (id: string, text: string) => {
    openAgent(id, true);
    setPaste((p) => ({ id, text, n: (p?.n ?? 0) + 1 }));
  };

  /** 막 띄운 에이전트가 목록에 뜨고 쉬게 될 때까지 (입력칸이 준비되기 전에 붙이면 글이 사라질 수 있다) */
  const whenReady = async (id: string) => {
    for (let t = 0; t < 60; t++) {
      const a = agentsRef.current.find((x) => x.lead.id === id);
      if (a && a.lead.status !== "working") return;
      await new Promise((r) => setTimeout(r, 300));
    }
  };
  // ── 할 일의 단추 (Todo.tsx) ──
  /** 업무 하나를 새 Claude에게: 그 저장소에서 띄우고 정리한 요구사항을 입력칸에 붙인다. 보내는 것(Enter)은 사용자가 */
  const todoRun = async (t: Todo, root: string) => {
    say("Claude 켜는 중…");
    try {
      const text = await call<string>("todo_prompt", { id: t.id });
      const id = await call<string>("new_tab", { cwd: root, agent: "claude", args: launchArgs("claude"), command: null, name: null, rules: null });
      // 쉬게 된 다음에 맡긴 것으로 적는다: 막 뜨는 동안 「일하는 중」으로 보이면 보내기도 전에 노션 상태가 바뀐다
      await whenReady(id);
      setTodos(await call<TodoList>("todo_started", { id: t.id, pane: id, cwd: root, resumed: false }));
      askAgent(id, text);
    } catch (e) {
      say(`열지 못했어요: ${e}`);
    }
  };
  /** 맡긴 대화로: 떠 있으면 그 탭, 닫혔으면 같은 대화로 다시 띄워서 */
  const todoTalk = async (t: Todo) => {
    if (!t.run) return;
    const { session, cwd } = t.run;
    const alive = runAgent(t, agentsRef.current);
    if (alive) {
      openAgent(alive.lead.id, true);
      return focusTerm();
    }
    if (!session) return say("그 대화는 남아 있지 않아요");
    say("대화를 이어서 띄우는 중…");
    try {
      const id = await call<string>("talk_resume", { cwd, session, args: launchArgs("claude") });
      setTodos(await call<TodoList>("todo_started", { id: t.id, pane: id, cwd, resumed: true }));
      await whenReady(id);
      openAgent(id, true);
      focusTerm();
    } catch (e) {
      say(`대화를 열지 못했어요: ${e}`);
    }
  };
  /** 「다음 나 필요」(⇧⌘U): 허락 → 안 읽음, 목록 차례로 지금 보는 것 다음 에이전트. `only`면 그 가운데 하나만 */
  const goNeed = (only?: Need) => {
    const q = needQueue(agents, only);
    if (!q.length) return say(only === "done" ? "안 읽은 보고가 없어요" : "나를 기다리는 에이전트가 없어요");
    const i = q.findIndex((a) => a.lead.id === viewingId);
    void select(q[(i + 1) % q.length].lead.id, false);
  };

  if (!office)
    return (
      <div className="loading">
        <Loading text="에이전트를 불러오는 중…" />
      </div>
    );

  /** 에이전트 메모리가 맥 메모리의 4분의 1을 넘으면 상태 줄에서 칠한다 (16GB 맥이면 4GB) */
  const heavy = office.ram_mb > 0 && office.payroll_mb * 4 >= office.ram_mb;
  const waiting = agents.filter((a) => a.lead.status === "blocked");
  const activeFile = activeTab?.kind === "file" ? activeTab.key : null;
  const activeAgent = activeTab?.kind === "agent" ? (agents.find((a) => a.lead.id === activeTab.id) ?? null) : null;
  const pane = activeAgent?.lead.pane;

  // ── 탭 줄의 + 는 늘 홈 폴더 (2026-12-29), ⌘T는 보고 있는 에이전트의 폴더, 없으면 고른 저장소, 없으면 홈.
  //    새 터미널과 새 에이전트는 Skein의 키퍼(keep.rs)에 띄운다 (Skein을 꺼도 계속 돈다). 에이전트는 그 탭을 연다. ──
  const newTabCwd = activeAgent?.lead.cwd ?? root ?? null;
  /** + 메뉴에서 고르면 띄울 폴더 (null = 홈: Rust의 `new_tab`이 홈으로 바꾼다) */
  const addCwd = addFolder === HOME ? null : (addFolder ?? newTabCwd);
  /** 탭 줄 + 자리에 메뉴가 열렸다 (+ 를 누르거나 ⌘T. 아니면 목록의 프로젝트 묶음 +) */
  const tabAddOn = !!addMenu && (addFolder === HOME || !addFolder);
  /** 키퍼의 셸 자리를 탭으로 연다 (이미 열려 있으면 그 탭으로) */
  const shellTab = (pane: string, cwd: string): Tab => ({ key: `term:${pane}`, kind: "term", pane, cwd, title: `${cwd ? shellName(cwd) : "~"} · 터미널` });
  const openShell = (pane: string, cwd: string) => addTab(shellTab(pane, cwd));
  /** `at`: 이 폴더에서 (빈 화면 시작 화면의 폴더 줄) */
  const newTab = async (agent: string | null, at?: string) => {
    setAddMenu(null);
    const cwd = at ?? addCwd;
    if (!agent) {
      // 셸도 키퍼에 띄운다 (Skein을 꺼도 남는다). 키퍼를 못 쓰면 예전처럼 Skein 안에서 연다
      try {
        openShell(await call<string>("new_tab", { cwd }), cwd ?? "");
        focusTerm();
      } catch (e) {
        const key = `term:${Date.now()}`;
        addTab({ key, kind: "term", pane: key, cwd: cwd ?? "", title: `${cwd ? base(cwd) : "~"} · 터미널` });
        focusTerm();
        say(`키퍼에 못 띄워서 Skein 안에서 열었어요 (Skein을 끄면 같이 꺼져요): ${e}`);
      }
      return;
    }
    const custom = getSettings().customAgents.find((a) => a.id === agent);
    say(`${agentName(agent)} 켜는 중…`);
    try {
      const id = await call<string>("new_tab", {
        cwd,
        agent,
        args: launchArgs(agent),
        command: custom?.command ?? null,
        name: custom?.name ?? null,
        rules: custom?.rules ?? null,
      });
      openAgent(id, true);
      focusTerm();
    } catch (e) {
      say(`열지 못했어요: ${e}`);
    }
  };

  // ── 왼쪽 도크의 로고 · 접기 · 아이콘 단추 (펼친 도크와 접은 도크가 같이 쓴다) ──
  const logo = <img className="logo" src={theme === "dark" ? logoDarkUrl : logoUrl} alt="" aria-hidden="true" />;
  const fold = (
    <button type="button" className="ib dock-fold" title={`옆 패널 접기${hint("side")}`} aria-label="옆 패널 접기" onClick={() => setView(null)}>
      <PanelLeft size={17} />
    </button>
  );
  // 프로젝트 추가: 메뉴 없이 바로 프로젝트 추가 창 (2026-12-29 「왼쪽 메뉴의 + 버튼은 프로젝트 추가만, 아이콘도 프로젝트 추가 아이콘으로,
  // 컨텍스트 메뉴 없이 바로」). 새 터미널 · 새 에이전트는 탭 줄의 + 와 ⌘T, 목록의 프로젝트 묶음 +
  const projectBtn = (
    <ActButton label="프로젝트 추가" onClick={() => setAdding({ step: "choose", then: view === "files" ? setRoot : undefined })}>
      <FolderPlus size={18} />
    </ActButton>
  );
  // 가운데에 여는 화면은 모두 메뉴 하나에 (2026-12-23 「메뉴가 많아져서 개편」 → 캔버스 「왼쪽 메뉴 (12-23)」 시안 3 + 「메뉴 아이콘을 하나 추가해줘 접는 아이콘 왼편에」).
  // 화면이 늘면 여기에 한 줄을 더한다. 여는 곳은 로고 하나 (12-24 「로고에만 하고 메뉴아이콘은 없애줘」): 새 업무가 있으면 로고 모서리에 점
  const todoNew = todos?.todos.filter((t) => t.isNew).length ?? 0;
  const places: Place[] = [
    ...(todos?.on ? [{ kind: "todo" as const, name: "할 일", icon: <TodoIcon size={16} />, open: openTodo, news: todoNew ? `NEW ${todoNew}` : null, key: "todo" as const }] : []),
    { kind: "git", name: "깃 그래프", icon: <GitIcon size={16} />, open: () => void (activeTab?.kind !== "git" && toggleGit()), key: "git" },
    { kind: "settings", name: "설정", icon: <Gear size={16} />, open: openSettings, key: "settings" },
  ];
  const menuDot = places.some((p) => p.news) && <i className="act-dot" />;
  const toggleMenu = (where: (r: DOMRect) => DOMRect) => (e: React.MouseEvent) => {
    const r = e.currentTarget.getBoundingClientRect();
    setDockMenu((m) => (m ? null : where(r)));
  };
  const dockTop = (
    <div className="dock-top">
      {/* 첫 줄 = Skein 로고 · 접기, 둘째 줄 = 보기 탭 (2026-12-16 「아이콘 사라졌는데? 내 skein 아이콘도 나오게」: 한 줄에 다 넣으면 좁은 패널에서 로고 · 아이콘을 빼야 했다) */}
      <div className="dock-brand">
        <button
          type="button"
          className="dock-home"
          data-dock-menu=""
          title="메뉴"
          aria-label="Skein 메뉴"
          aria-expanded={!!dockMenu}
          onClick={toggleMenu((r) => new DOMRect(r.left, r.top, 0, r.height))}
        >
          <span className="dock-mark">
            {logo}
            {menuDot}
          </span>
          {/* Skein 글자 로고 (설정 화면 맨 위와 같은 그림, 「위쪽에 skein 아이콘과 글자까지」) */}
          <img className="dock-word" src={theme === "dark" ? wordmarkDarkUrl : wordmarkUrl} alt="" />
          <ChevronDown size={14} />
        </button>
        <span className="grow" />
        {fold}
      </div>
      <div className="dock-tabrow">
        <Slide
          className="dock-tabs"
          label="도크 보기"
          value={view ?? "agents"}
          onChange={(v) => (v === "search" && view !== "search" ? openSearch() : showView(v))}
          items={[
            {
              id: "agents",
              title: `에이전트${hint("agents")}`,
              label: (
                <>
                  <Bot size={14} />
                  <span className="sl-txt">에이전트</span>
                  {view !== "agents" && waiting.length > 0 && <i className="dock-ask" aria-label={`허락 기다림 ${waiting.length}`} />}
                </>
              ),
            },
            { id: "files", title: `파일${hint("files")}`, label: (<><Files size={14} /><span className="sl-txt">파일</span></>) },
            { id: "search", title: `파일 내용 찾기${hint("findFiles")}`, label: (<><TextSearch size={14} /><span className="sl-txt">찾기</span></>) },
          ]}
        />
        {/* 프로젝트 추가. 탭 칸 오른쪽에 따로 떨어진 단추로 (2026-12-16 「+ 버튼도 찾기 버튼 오른쪽에, 따로 동떨어져 있도록」) */}
        {projectBtn}
      </div>
    </div>
  );
  // 접은 도크의 동그라미: 처음엔 한 줄, 창 높이에 다 안 들어가면 두 줄 (2026-12-16 「엄청 많아지면 두 줄로, 처음부터 두 줄로 나오지 말고」).
  // 한 칸 = 동그라미 + 그 0.4배 사이(맥박의 빛과 고름 고리가 옆 동그라미에 닿지 않게) · 묶음 선 15px, 로고 · 파일 · 찾기 · + · 여백 · 상태 줄을 뺀 높이와 견준다
  // 2026-12-16 다시 「접으면 메뉴도 한 줄, 가로 길이를 줄이고, 에이전트가 너무 많아지면 두 줄로 유동적으로」:
  // 처음엔 동그라미 한 줄(도크 60px). 22px부터 16px까지 줄여 보고 그래도 넘치면 두 줄(도크 80px, 20 또는 18px)
  // (2026-12-30 「접었을때 에이전트 아이콘 전체적으로 조금 작게」: 전에는 26 ~ 18px, 두 줄이면 24 또는 20px.
  // 16px까지 내려야 사이가 넓어진 만큼을 메워 전보다 일찍 두 줄이 되지 않는다)
  const dotGroups = new Map<string, number>();
  for (const g of [...agents.map((a) => a.lead.project), ...office.shells.map((s) => s.cwd)]) dotGroups.set(g, (dotGroups.get(g) ?? 0) + 1);
  // 로고 · 파일 · 찾기 · + · 여백 · 상태 줄(약 248px), 새 판 아이콘이 떠 있으면 그 칸도
  const dotRoom = winH - 248 - (updating ? 42 : 0);
  const dotsHigh = (size: number, cols: number) => {
    const rows = [...dotGroups.values()].reduce((sum, n) => sum + Math.ceil(n / cols), 0);
    return rows * size + (rows - dotGroups.size) * Math.round(size * 0.4) + Math.max(0, dotGroups.size - 1) * 15;
  };
  let dotSize = 22;
  while (dotSize > 16 && dotsHigh(dotSize, 1) > dotRoom) dotSize -= 2;
  const dotsTwo = dotsHigh(dotSize, 1) > dotRoom;
  // 두 줄이면 위 아이콘 셋도 두 칸이라(`.dock-acts`) 46px를 덜 쓴다
  if (dotsTwo) dotSize = dotsHigh(20, 2) <= dotRoom + 46 ? 20 : 18;

  /** 옆 패널 에이전트 목록과 접은 도크의 동그라미가 같이 받는 것 */
  const panelProps: React.ComponentProps<typeof AgentsPanel> = {
    office: office,
    agents: agents,
    selected: selected,
    onSelect: select,
    onEnd: end,
    onOpenShell: (s) => {
      openShell(s.pane, s.cwd);
      focusTerm();
    },
    ending: ending,
    onRestart: restart,
    restarting: restarting,
    errors: errors,
    shellOn: activeTab?.kind === "term" ? activeTab.pane : null,
    projects: projects,
    onRemoveProject: (r) => saveProjects(projects.filter((p) => p !== r)),
    // 가운데로 끌면 칸이 된다. 이미 열려 있으면 그 탭이 온다 (`land`)
    carry: (what, el) =>
      carried("list", "id" in what ? { key: `agent:${what.id}`, kind: "agent", id: what.id, title: what.title, preview: false } : shellTab(what.pane, what.cwd), el),
    onNewIn: (folder, at) => {
      const same = !!addMenu && addFolder === folder;
      setAddFolder(folder);
      setAddMenu(same ? null : at);
    },
  };

  /** 파일 · 찾기 패널: 펼친 도크의 탭과 접은 도크의 옆 카드가 같이 쓴다 */
  const rootPanel = (which: "files" | "search") =>
    !root ? (
      <p className="notice">에이전트가 일하는 저장소가 아직 없어요. 왼쪽 위 「프로젝트 추가」로 더해요</p>
    ) : which === "search" ? (
      <SearchPanel root={root} roots={allRoots} onRoot={setRoot} onOpen={openFile} focusKey={searchAsk.n} seed={searchAsk.seed} />
    ) : (
      <FilesPanel
        root={root}
        roots={allRoots}
        onRoot={setRoot}
        files={files}
        project={project}
        active={activeTab?.kind === "file" && activeTab.file.root === root && !activeTab.file.rev ? activeTab.file.path : null}
        onOpen={(path) => openFile({ root, path })}
        carry={(path, el) => carried("list", { key: fileKey({ root, path }), kind: "file", file: { root, path } }, el)}
        onQuick={openQuick}
        onRefresh={() => {
          refreshAsked.current = true;
          setStamp((n) => n + 1);
        }}
        refreshing={filesSpin}
        onDropIn={(paths, dir) => void dropIn(paths, dir, "ask")}
        clash={clash?.root === root ? clash : null}
        onClash={(choice) => (choice && clash ? void dropIn(clash.paths, clash.dir, choice) : setClash(null))}
        onTrash={(path, dir) => void trashIn(path, dir)}
        onCreate={(path, folder) => void createIn(path, folder)}
        notes={noteRoots.has(root)}
      />
    );

  // ── 가운데 칸들 (tiles.tsx) ──
  const units = unitsOf({ keys: tabs.map((t) => t.key), groups });
  const unit = units.find((u) => active !== null && u.keys.includes(active));
  const split = !!unit?.group;
  const shown = tabs.filter((t) => unit?.keys.includes(t.key));
  const keysIn = (kind: Tab["kind"]) => shown.filter((t) => t.kind === kind).map((t) => t.key);
  if (ticket.current.n !== termFocus) ticket.current = { n: termFocus, key: active };
  const focusFor = (key: string) => (!split ? termFocus : ticket.current.key === key ? ticket.current.n : 0);
  /** 칸 머리와 끄는 동안의 이름표에 붙는 그림: 에이전트는 왼쪽 목록과 같은 상태 링 */
  const markOf = (t: Tab) => {
    if (t.kind !== "agent") return tabIcon(t);
    const lead = agents.find((a) => a.lead.id === t.id)?.lead;
    return lead ? <RowMark of={lead} /> : <Terminal size={13} />;
  };
  const carried = (from: Carried["from"], t: Tab, el: Element | null): Carried => ({ from, tab: t, mark: markOf(t), name: tabTitle(t), el });
  const gripFor = (t: Tab) =>
    gripOf({
      grab: (e) => {
        const el = e.currentTarget.closest("[data-tile]");
        grab(e, () => carried("tile", t, el));
      },
      big: () => zoomTile(t.key),
      close: () => closeTab(t.key),
    });
  const headFor = (t: Tab, title?: string): Tile["head"] => (split ? { mark: markOf(t), name: tabTitle(t), title, grip: gripFor(t) } : undefined);

  const tiles: Tile[] = [];
  agentSeats.current = seat(agentSeats.current, keysIn("agent"), "a");
  for (const [hold, key] of agentSeats.current) {
    const t = shown.find((x) => x.key === key);
    if (t?.kind !== "agent") continue;
    const agent = agents.find((a) => a.lead.id === t.id) ?? null;
    const pane = agent?.lead.pane;
    const tabPane = t.id.includes("/") ? null : t.id;
    tiles.push({
      hold,
      key,
      head: headFor(t, agent ? undefined : goneNote(tabPane)),
      body: (
        <AgentTab
          agent={agent}
          title={t.title}
          tabPane={tabPane}
          dark={theme === "dark"}
          error={pane ? errors[pane] : undefined}
          restarting={!!pane && restarting.includes(pane)}
          focusKey={focusFor(key)}
          onOpenFile={openFile}
          roots={allRoots}
          paste={paste?.id === t.id ? paste : null}
        />
      ),
    });
  }
  // 편집기 f1은 파일을 한 번 연 뒤로는 다른 탭을 보는 동안에도 그 파일을 띄운 채 둔다: 돌아올 때 새로 만들지 않는다
  fileSeats.current = seat(new Map([["f1", rest.current ?? ""], ...fileSeats.current]), keysIn("file"), "f");
  const editors = new Map<string, string | null>(fileSeats.current);
  if (editors.size || rest.current !== null) {
    const left = tabs.some((t) => t.key === rest.current) && ![...editors.values()].includes(rest.current);
    if (!editors.has("f1")) editors.set("f1", left ? rest.current : null);
    rest.current = editors.get("f1") ?? "";
  }
  for (const [hold, key] of editors) {
    const t = tabs.find((x) => x.key === key);
    const file = t?.kind === "file" ? t : null;
    const seen = !!file && shown.includes(file);
    tiles.push({
      hold,
      key: seen ? key : null,
      off: seen ? undefined : "gone",
      body: (
        <Suspense fallback={<div className="stage-empty">편집기 여는 중…</div>}>
          <Workspace
            ref={hold === "f1" ? ws : undefined}
            file={file && { ...file.file, key: file.key }}
            request={request}
            visible={seen}
            focused={seen && key === active}
            focusKey={split && seen ? focusFor(file.key) : 0}
            grip={split && seen ? gripFor(file) : undefined}
            appDark={theme === "dark"}
            statusSlot={statusSlot}
            onFlags={(key, f) => setFlags((x) => ({ ...x, [key]: f }))}
            onFailed={(key, message) => {
              removeTab(key, false);
              say(message);
            }}
            onClosed={removeTab}
            onShow={show}
            onSaved={() => setStamp((n) => n + 1)}
            onNotice={say}
            onOpenFile={(root, path) => openFile({ root, path })}
          />
        </Suspense>
      ),
    });
  }
  for (const t of tabs) {
    const seen = shown.includes(t);
    if (t.kind === "git")
      // 깃 그래프 탭은 다른 탭을 보는 동안에도 그대로 두어서 돌아오면 고른 커밋·스크롤·비교 칸이 그대로다
      tiles.push({
        hold: t.key,
        key: seen ? t.key : null,
        off: seen ? undefined : "veil",
        head: headFor(t, t.root),
        body: (
          <div className={`gg-wrap${seen ? "" : " off"}`}>
            <GitGraph
              root={t.root}
              roots={allRoots.filter((r) => !noteRoots.has(r))}
              active={seen}
              focused={t.key === active}
              onRoot={(r) => changeGit(t.key, r)}
              onOpenFile={openFile}
              stamp={stamp}
              agentsHere={desks.filter((d) => d.cwd === t.root || d.cwd.startsWith(`${t.root}/`)).length}
              agentsIn={agents
                .filter((a) => a.lead.cwd === t.root || a.lead.cwd.startsWith(`${t.root}/`))
                .map((a) => ({ id: a.lead.id, title: a.lead.title, cwd: a.lead.cwd, status: a.lead.status }))}
              onAsk={askAgent}
              onChanged={() => setStamp((n) => n + 1)}
              appDark={theme === "dark"}
            />
          </div>
        ),
      });
    else if (!seen) continue;
    else if (t.kind === "term")
      tiles.push({
        hold: t.key,
        key: t.key,
        head: headFor(t, t.cwd || undefined),
        body: (
          <div className="term-tab">
            <Suspense fallback={<div className="stage-empty">터미널 여는 중…</div>}>
              <AgentTerminal
                pane={t.pane}
                cwd={isKeep(t.pane) ? undefined : t.cwd}
                shell={isKeep(t.pane)}
                dark={theme === "dark"}
                focusKey={focusFor(t.key)}
                onOpenFile={openFile}
                roots={allRoots}
              />
            </Suspense>
          </div>
        ),
      });
    else if (t.kind === "todo")
      tiles.push({
        hold: t.key,
        key: t.key,
        head: headFor(t),
        body: todos?.on && (
          <Suspense fallback={null}>
            <TodoView
              list={todos}
              onList={setTodos}
              agents={agents}
              roots={allRoots.filter((r) => !noteRootsRef.current.has(r))}
              onRun={todoRun}
              onTalk={(t) => void todoTalk(t)}
              onFile={(abs) => openFile({ root: abs.slice(0, abs.lastIndexOf("/")), path: base(abs) })}
              onSettings={(source) => {
                if (source) showTodoSource(source);
                showSettingsSection("todo");
                openSettings();
              }}
              say={say}
            />
          </Suspense>
        ),
      });
    else if (t.kind === "settings")
      tiles.push({
        hold: t.key,
        key: t.key,
        head: headFor(t),
        body: (
          <SettingsView
            theme={theme}
            onTheme={setTheme}
            onEditor={(p) => ws.current?.setEditor(p)}
            onResetOrder={resetAgentOrder}
            projects={projects}
            agentRoots={roots}
            onAddProject={() => void addProject()}
            onAddGithub={() => setAdding({ step: "github" })}
            onRemoveProject={(r) => saveProjects(projects.filter((p) => p !== r))}
            onTodo={openTodo}
            todoLists={todos?.lists ?? []}
          />
        ),
      });
  }

  return (
    <div
      className={`frame${view ? "" : " no-side"}`}
      style={{ gridTemplateColumns: `${view ? (side.size ?? 300) + 12 : dotsTwo ? 92 : 72}px minmax(0, 1fr)` }}
    >
      {/* 왼쪽 도크 (2026-12-16 캔버스 「Skein 시안 모음」 › 새 모양 2-e 고침): 아이콘 줄과 목록이 둥근 카드 하나.
          펼치면 로고(누르면 메뉴) · 접기 / 에이전트 | 파일 | 찾기 탭 · + / 목록,
          접으면 60px에 로고(메뉴) · 파일 · 찾기 · + · 동그라미 (동그라미가 많아지면 80px에 두 줄) */}
      {view ? (
        <nav className="dock wide" aria-label="에이전트와 화면 고르기">
          {dockTop}
          <div className="dock-body">
            {view === "agents" ? <AgentsPanel {...panelProps} bare /> : rootPanel(view)}
          </div>
          <UpdateCard onTab={goTab} />
          <Splitter
            dir="x"
            label="옆 패널 너비"
            className="side-split"
            get={() => side.size ?? 300}
            onSize={side.set}
            onDone={side.commit}
            onReset={side.reset}
          />
        </nav>
      ) : (
        <nav className={`dock narrow${dotsTwo ? " two" : ""}`} aria-label="에이전트와 화면 고르기">
          {/* 로고 = 펼친 도크와 같은 메뉴, 맨 윗줄이 「옆 패널 펴기」 (12-24에 메뉴 아이콘을 빼면서. 그 전에는 누르면 바로 펼쳤다).
              그 아래 파일 · 찾기 · + (펼친 도크에서 + 가 탭 옆 위쪽이라 접어도 위쪽에) */}
          <button
            type="button"
            className="dock-logo"
            data-dock-menu=""
            title="메뉴"
            aria-label="Skein 메뉴"
            aria-expanded={!!dockMenu}
            onClick={toggleMenu((r) => new DOMRect(r.left, r.top, 0, r.height))}
          >
            {logo}
            {menuDot}
          </button>
          {/* 파일 · 찾기는 접은 채로 옆에 카드로 잠깐 연다. 에이전트 단추는 없다: 아래 동그라미가 에이전트다 */}
          <div className="dock-acts">
            <div className="dock-peeks" data-peek="">
              <ActButton on={peek === "files"} label={`파일${hint("files")}`} onClick={() => showView("files")}>
                <Files size={18} />
              </ActButton>
              <ActButton on={peek === "search"} label={`파일 내용 찾기${hint("findFiles")}`} onClick={() => (peek === "search" ? setPeek(null) : openSearch())}>
                <TextSearch size={18} />
              </ActButton>
            </div>
            {projectBtn}
          </div>
          <AgentDots {...panelProps} two={dotsTwo} size={dotSize} />
          <UpdateDot onTab={goTab} />
        </nav>
      )}
      {!view && peek && (
        <PeekCard label={peek === "files" ? "파일" : "파일 내용 찾기"} left={dotsTwo ? 88 : 68} width={side.size ?? 300} onClose={() => setPeek(null)}>
          {rootPanel(peek)}
        </PeekCard>
      )}

      <main className="main">
        <div className="tabbar" ref={strip}>
        <div className="tabs" role="tablist" aria-label="열린 탭">
          {units.map((u) => {
            const on = u === unit;
            // 여러 칸 탭은 보던 칸의 이름으로 부르고, 나머지는 수로
            const t = tabs.find((x) => x.key === (on ? active : (u.group?.on ?? u.id)))!;
            const dirty = u.keys.some((k) => flags[k]?.dirty);
            const pin = pinned.has(t.key);
            const name = u.group ? `${tabTitle(t)} 외 ${u.keys.length - 1}` : tabTitle(t);
            const preview = t.kind === "agent" && t.preview;
            return [
              <div
                key={u.id}
                className={`tab ${u.group ? "tiled" : t.kind}${on ? " on" : ""}${preview ? " preview" : ""}${pin ? " pinned" : ""}${tabMenu?.key === u.id ? " menu-on" : ""}`}
                role="tab"
                aria-selected={on}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setTabMenu({ key: u.id, at: new DOMRect(e.clientX, e.clientY, 0, 0) });
                }}
              >
                <button
                  type="button"
                  className="tab-name"
                  onMouseDown={(e) => {
                    const el = e.currentTarget.closest(".tab");
                    grab(e, () => carried("tab", t, el), outOfStrip(e.currentTarget));
                  }}
                  onClick={() => {
                    if (u.group || t.kind === "agent" || t.kind === "term") focusTerm();
                    if (on) followTab(t);
                    else goTab(t.key);
                  }}
                  onDoubleClick={() => !u.group && t.kind === "agent" && openAgent(t.id, true)}
                  onAuxClick={(e) => e.button === 1 && closeUnit(u.id)}
                  title={u.group ? u.keys.map((k) => tabTitle(tabs.find((x) => x.key === k)!)).join(" · ") : t.kind === "file" ? `${t.file.root}/${t.file.path}` : name}
                >
                  {u.group ? <Tiled size={14} /> : tabIcon(t)}
                  <span>{tabTitle(t)}</span>
                  {u.group && <em>외 {u.keys.length - 1}</em>}
                </button>
                {/* 고정한 탭은 × 자리에 압정: 누르면 고정을 푼다 (VS Code처럼). 저장 안 한 점이 먼저 */}
                {pin && !dirty ? (
                  <button type="button" className="tab-x tab-pin" onClick={() => togglePin(u.id)} title="고정 풀기" aria-label={`${name} 고정 풀기`}>
                    <Pin size={12} />
                  </button>
                ) : (
                  <button
                    type="button"
                    className={`tab-x${dirty ? " dirty" : ""}`}
                    onClick={() => closeUnit(u.id)}
                    title={u.group ? "칸 모두 닫기" : `닫기${hint("closeTab")}`}
                    aria-label={`${name} 닫기`}
                  >
                    {dirty ? <i className="dirty-dot" /> : <Close size={12} />}
                  </button>
                )}
              </div>,
              on && dropTab && <DropGhost key="drop-ghost" paths={dropTab} />,
            ];
          })}
          {/* 고른 탭이 없으면 새 탭은 맨 끝에 붙는다 */}
          {dropTab && !unit && <DropGhost paths={dropTab} />}
        </div>
        {/* 마지막 탭 바로 뒤의 + = 홈 폴더(~)에서 새 터미널 · 새 에이전트 (2026-12-29 「상단의 탭 오른쪽에도 + 버튼, 열리는 위치는 ~」).
            탭 줄 밖에 둬서 탭이 많아 밀려도 오른쪽 끝에 남고, 탭이 하나도 없어도 보인다 (도크의 + 가 프로젝트 추가가 되어 여는 곳이 여기뿐이다).
            ⌘T도 여기에 메뉴를 편다 */}
        <button
          type="button"
          ref={addButton}
          className={`tab-add${tabAddOn ? " on" : ""}`}
          title="홈 폴더에서 새 터미널 · 새 에이전트"
          aria-label="홈 폴더에서 새 터미널 · 새 에이전트"
          aria-haspopup="menu"
          aria-expanded={tabAddOn}
          onClick={(e) => {
            setAddFolder(HOME);
            setAddMenu(tabAddOn ? null : e.currentTarget.getBoundingClientRect());
          }}
        >
          <Plus size={16} />
        </button>
        </div>
        {tabMenu && units.some((u) => u.id === tabMenu.key) && (
          <TabMenu
            id={tabMenu.key}
            tab={tabs.find((t) => t.key === tabMenu.key)}
            keys={units.map((u) => u.id)}
            pinned={new Set(units.filter((u) => pinned.has(u.keys[0])).map((u) => u.id))}
            at={tabMenu.at}
            onClose={() => setTabMenu(null)}
            onCloseTab={closeUnit}
            onCloseTabs={closeTabs}
            canReopen={closedTabs.current.length > 0}
            onReopen={reopenTab}
            onPin={togglePin}
            onCopyPath={copyPath}
            agent={(() => {
              const t = tabs.find((x) => x.key === tabMenu.key);
              return t?.kind === "agent" ? agents.find((a) => a.lead.id === t.id) : undefined;
            })()}
            onEnd={end}
            onRestart={restart}
            restarting={restarting}
          />
        )}
        {dockMenu && <DockMenu at={dockMenu} places={places} now={activeTab?.kind ?? null} onUnfold={view ? undefined : () => setView("agents")} onClose={() => setDockMenu(null)} />}
        {addMenu && (
          <AddMenu
            at={addMenu}
            folder={addCwd}
            fromLeft={tabAddOn}
            onPick={newTab}
            onMore={() => {
              setAddMenu(null);
              showSettingsSection("agents");
              openSettings();
            }}
            onClose={() => setAddMenu(null)}
          />
        )}

        <Tiles
          className={!split && (activeTab?.kind === "agent" || activeTab?.kind === "term" || !activeTab) ? "flat" : ""}
          tiles={tiles}
          tree={unit?.group?.tree ?? null}
          on={active}
          zoom={!!unit?.group?.zoom}
          strip={strip}
          onFocus={show}
          onEnter={focusTerm}
          onTree={(tree) => setLine(tabsRef.current, groupsRef.current.map((g) => (g.id === unit?.id ? { ...g, tree } : g)))}
          onLand={land}
        >
          {/* 고른 탭이 없으면 시작 화면: 최근 폴더에서 바로 시작 + 쓴 토큰 통계 (2026-12-17 캔버스 「Skein 시안 모음」 › 빈 화면 통계의
              A-3 「적용해줘」. 그 전에는 「왼쪽에서 에이전트를 골라요」 안내만, 사무실은 2026-12-16에 뺐다) */}
          {!activeTab && (
            <Start
              onStart={(cwd, agent) => void newTab(agent, cwd)}
              onPickFolder={(agent) => void addProject((r) => void newTab(agent, r))}
              onGithub={(agent) => setAdding({ step: "github", then: (r) => void newTab(agent, r) })}
            />
          )}
          {toast && <div className="toast">{toast}</div>}
        </Tiles>
      </main>

      <footer className="statusbar">
        <span className="sb-editor" ref={setStatusSlot} />
        <span className="grow" />
        {/* 나를 기다리는 것(허락·보고)은 아이콘 줄의 에이전트 배지 한 곳에만. 여기는 맥 사정만 (메모리 · 저장공간) */}
        <span
          className={`sb-item${heavy ? " heavy" : ""}`}
          title={
            heavy
              ? `떠 있는 에이전트가 이 맥 메모리(${mb(office.ram_mb)})의 4분의 1을 넘게 써요. 오래 켜 둔 에이전트는 메뉴의 「다시 켜기」로, 안 쓰는 에이전트는 종료하면 줄어요`
              : "떠 있는 에이전트가 쓰는 메모리 (Activity Monitor와 같은 값)"
          }
        >
          <Chip size={12} /> {mb(office.payroll_mb)}
        </span>
        {/* 저장공간은 설정 › 모양에서 켠 사람만 (끄면 묻지도 않는다) */}
        {settings.showDisk && <DiskItem />}
        {project && (
          <button type="button" className="sb-item" onClick={toggleGit} title={`${base(project.root)} · 깃 그래프${hint("git")}`}>
            <Branch size={12} /> {project.branch}
            {project.ahead ? ` ↑${project.ahead}` : ""}
            {project.behind ? ` ↓${project.behind}` : ""}
          </button>
        )}
        <AccountButton say={say} />
      </footer>

      <Tips />
      <CarryLayer />
      <Chatter agents={agents} activities={activities} on={settings.chatter} />
      {setup && <AgentSetup onDone={() => setSetup(false)} />}
      {adding && (
        <AddProjectDialog
          step={adding.step}
          initial={adding.initial}
          repos={allRoots.filter((r) => !noteRootsRef.current.has(r))}
          // 폴더를 고른 뒤에만 닫는다 (2026-12-29 「탐색기 취소하면 선택 모달까지 전부 꺼지는데 탐색기만 꺼지게」)
          onFolder={async () => {
            if (await addProject(adding.then)) setAdding(null);
          }}
          onCloned={cloned}
          onOpen={openHere}
          onClose={() => setAdding(null)}
        />
      )}

      {quick !== null && root && (
        <QuickOpen
          initial={quick}
          files={files ?? []}
          recent={recent}
          onClose={() => setQuick(null)}
          onPick={(p) => {
            setQuick(null);
            openFile({ root, path: p });
          }}
        />
      )}
    </div>
  );
}

/**
 * 접은 도크 옆에 잠깐 뜨는 파일 · 찾기 카드 (2026-12-30 캔버스 「접은 메뉴 전환」 시안 3 「접은 채로 잠깐 열기」).
 * 뜨면 포커스를 가져온다: 대화창에 남아 있으면 Esc가 카드를 닫지 않고 에이전트를 멈춘다. 닫히면 있던 곳으로 돌려준다
 */
function PeekCard(props: { label: string; left: number; width: number; onClose: () => void; children: React.ReactNode }) {
  const box = useRef<HTMLElement>(null);
  const close = useRef(props.onClose);
  close.current = props.onClose;
  /** 뜨기 전에 포커스가 있던 곳. ref인 까닭: 개발 빌드(StrictMode)는 effect를 두 번 돌려 두 번째엔 카드 자신이 잡힌다 */
  const before = useRef<HTMLElement | null>(null);
  useEffect(() => {
    before.current ??= document.activeElement as HTMLElement | null;
    box.current?.focus();
    const away = (e: MouseEvent) => {
      const t = e.target as Element;
      if (!box.current?.contains(t) && !t.closest?.("[data-peek]")) close.current();
    };
    const key = (e: KeyboardEvent) => {
      // 찾을 글 지우기 · 파일 메뉴 · 같은 이름 물음이 Esc를 먼저 쓴다
      if (e.key !== "Escape" || e.isComposing || e.defaultPrevented || box.current?.querySelector(".menu, .confirm")) return;
      close.current();
    };
    window.addEventListener("mousedown", away, true);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("mousedown", away, true);
      window.removeEventListener("keydown", key);
      if (!document.activeElement || document.activeElement === document.body) before.current?.focus?.();
    };
  }, []);
  return (
    <section className="dock dock-peek" ref={box} tabIndex={-1} aria-label={props.label} style={{ left: props.left, width: props.width }}>
      <div className="dock-body">{props.children}</div>
    </section>
  );
}

function ActButton(props: {
  on?: boolean;
  label: string;
  onClick: (e: React.MouseEvent) => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      className={`act${props.on ? " on" : ""}`}
      onClick={props.onClick}
      title={props.label}
      aria-label={props.label}
      aria-pressed={props.on}
    >
      {props.children}
    </button>
  );
}

/** 메뉴의 줄을 ↑↓로 옮긴다 (Enter는 단추가 받는다) */
const menuArrows = (box: React.RefObject<HTMLDivElement | null>) => (e: React.KeyboardEvent) => {
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  e.preventDefault();
  const items = [...(box.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
  const i = items.indexOf(document.activeElement as HTMLButtonElement);
  items[(i + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length]?.focus();
};

/** 로고 메뉴의 한 줄: 가운데에 여는 화면. `news` = 새로 볼 것 (단축키 앞에 진하게) */
type Place = { kind: "todo" | "git" | "settings"; name: string; icon: React.ReactNode; open: () => void; news?: string | null; key?: ShortcutId };

/** 로고를 누르면 펴지는 메뉴. 지금 열린 화면은 브랜드 색. `onUnfold` = 도크를 접었을 때만 있는 맨 윗줄 */
function DockMenu({ at, places, now, onUnfold, onClose }: { at: DOMRect; places: Place[]; now: string | null; onUnfold?: () => void; onClose: () => void }) {
  const { box, pos } = useMenuBox(at, "[data-dock-menu]", onClose, []);
  // 자리가 잡히면 첫 줄에 포커스: ↑↓ · Enter로 바로 고른다 (+ 메뉴처럼)
  useEffect(() => box.current?.querySelector<HTMLButtonElement>("button")?.focus(), [pos]);
  return (
    <div className="menu dock-menu" role="menu" ref={box} style={pos} aria-label="Skein 메뉴" onKeyDown={menuArrows(box)}>
      {onUnfold && (
        <>
          <button type="button" role="menuitem" onClick={() => (onClose(), onUnfold())}>
            <PanelLeft size={16} /> 옆 패널 펴기
            <span className="menu-key">{hint("side").trim().slice(1, -1)}</span>
          </button>
          <hr />
        </>
      )}
      {places.map((p) => (
        <Fragment key={p.kind}>
          {p.kind === "settings" && <hr />}
          <button type="button" role="menuitem" className={p.kind === now ? "on" : ""} onClick={() => (onClose(), p.open())}>
            {p.icon} {p.name}
            {p.news && <b className="td-new">{p.news}</b>}
            {p.key && <span className="menu-key">{hint(p.key).trim().slice(1, -1)}</span>}
          </button>
        </Fragment>
      ))}
    </div>
  );
}

/** + 메뉴 (탭 줄 · 목록의 프로젝트 묶음 +, ⌘T): 새 터미널, 새 에이전트 (모두 키퍼에) */
function AddMenu(props: {
  at: DOMRect;
  /** 띄울 폴더 (null = 홈) */
  folder: string | null;
  /** 단추 왼쪽 끝에 맞춰 오른쪽으로 편다 (탭 줄의 +. 나머지는 단추 오른쪽 끝에 맞춘다) */
  fromLeft?: boolean;
  onPick: (agent: string | null) => void;
  /** 설정 → 에이전트 열기 */
  onMore: () => void;
  onClose: () => void;
}) {
  const s = useSettings();
  const catalog = useCatalog();
  const agents = menuAgents(s, catalog);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const away = (e: MouseEvent) => {
      if ((e.target as Element).closest?.(".tab-add, [data-add-menu]")) return;
      if (!box.current?.contains(e.target as Node)) props.onClose();
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && props.onClose();
    window.addEventListener("mousedown", away);
    window.addEventListener("keydown", key);
    // 첫 줄에 포커스: ⌘T로 열면 ↑↓·Enter로 바로 고른다 (2026-12-15)
    box.current?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    return () => {
      window.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", key);
    };
  }, []);
  const where = props.folder ? base(props.folder) : "홈 폴더";
  // 단추 아래에 펴고, 창 아래로 넘치면 단추 위로 (에이전트 목록 아래쪽 프로젝트의 + 에서 열 때)
  const [top, setTop] = useState(props.at.bottom + 4);
  useLayoutEffect(() => {
    const h = box.current?.offsetHeight ?? 0;
    const below = props.at.bottom + 4;
    setTop(below + h > window.innerHeight - 8 ? Math.max(8, props.at.top - 4 - h) : below);
  }, [props.at]);
  const left = Math.max(8, props.fromLeft ? Math.min(props.at.left, window.innerWidth - 248) : props.at.right - 240);
  return (
    <div className="menu add-menu" role="menu" ref={box} style={{ top, left }} onKeyDown={menuArrows(box)}>
      <span className="menu-note">{where}에서 열어요</span>
      <button
        type="button"
        role="menuitem"
        onClick={() => props.onPick(null)}
        title="키퍼에 셸을 띄워요. 탭이나 Skein을 닫아도 셸과 그 안의 서버·빌드는 계속 돌아요 (에이전트 목록의 터미널 묶음에서 다시 열고 꺼요)"
      >
        <Terminal size={14} /> 새 터미널
      </button>
      {agents.map((a) => (
        <button
          key={a.id}
          type="button"
          role="menuitem"
          onClick={() => props.onPick(a.id)}
          disabled={a.installed === false}
          title={a.installed === false ? `${a.custom ? commandWord(a.custom.command) : a.name} 명령을 이 맥에서 찾지 못했어요` : "키퍼에 띄워요 (Skein을 꺼도 남아요)"}
        >
          <KindMark kind={a.id} size={14} /> 새 {a.name}
          {a.installed === false && <small className="menu-off">없음</small>}
        </button>
      ))}
      <hr />
      <button type="button" role="menuitem" className="menu-more" onClick={props.onMore}>
        에이전트 고르기·더하기…
      </button>
    </div>
  );
}

/**
 * 탭 오른쪽 클릭 메뉴 (2026-12-17 「위에 탭 contextmenu로 현재탭 닫기, 오른쪽 탭 닫기, 전부 닫기 왼쪽탭 닫기」).
 * 닫기는 그 탭 하나라 저장 안 한 파일이면 편집기가 묻고, 여러 개를 닫는 나머지는 저장 안 한 파일 탭을 남긴다 (`closeTabs`).
 * 에이전트·터미널 탭은 탭만 닫혀서 에이전트는 계속 돈다
 */
function TabMenu(props: {
  /** 탭 줄에서의 열쇠 (여러 칸 탭이면 묶음 번호)와 그 탭 (여러 칸 탭이면 없다: 경로 복사 · 에이전트 종료는 칸 하나의 일이다) */
  id: string;
  tab?: Tab;
  keys: string[];
  /** 고정한 탭: 여러 탭 닫기에서 빠진다 */
  pinned: Set<string>;
  at: DOMRect;
  onClose: () => void;
  onCloseTab: (key: string) => void;
  onCloseTabs: (keys: string[], keep: string | null) => void;
  canReopen: boolean;
  onReopen: () => void;
  onPin: (key: string) => void;
  onCopyPath: (tab: Extract<Tab, { kind: "file" }>) => void;
  /** 에이전트 탭이면 그 에이전트 (종료, 왼쪽 목록 줄의 … 메뉴와 같다) */
  agent?: Agent;
  onEnd: (pane: string) => void;
  onRestart: (pane: string) => void;
  restarting: string[];
}) {
  const { tab, keys, pinned, at, onClose, onCloseTab, onCloseTabs } = props;
  const agent = props.agent?.lead;
  const tabKey = props.id;
  /** 「에이전트 종료」(일하는 중이면 「다시 켜기」도)를 누르고 한 번 더 묻는 중 */
  const [asking, setAsking] = useState<Asking>(null);
  // 다시 누를 단추가 없다 (":not(*)"는 아무것도 안 맞는다): 탭을 누르면 메뉴가 닫히고, 다른 탭을 오른쪽 클릭하면 그 탭에서 다시 열린다
  const { box, pos } = useMenuBox(at, ":not(*)", onClose, [asking]);
  const free = (ks: string[]) => ks.filter((k) => !pinned.has(k));
  const i = keys.indexOf(tabKey);
  const left = free(keys.slice(0, i));
  const right = free(keys.slice(i + 1));
  const all = free(keys);
  const isPinned = pinned.has(tabKey);
  const run = (f: () => void) => () => {
    onClose();
    f();
  };
  const key = (id: ShortcutId) => hint(id).trim().slice(1, -1);
  const pane = agent?.pane;
  const restart = run(() => pane && props.onRestart(pane));
  if (asking && props.agent && pane)
    return <EndAsk of={props.agent} restart={asking === "restart"} box={box} onYes={asking === "restart" ? restart : run(() => props.onEnd(pane))} onClose={onClose} />;
  return (
    <div className="menu tab-menu" role="menu" ref={box} style={pos} aria-label="탭 메뉴">
      <button type="button" role="menuitem" onClick={run(() => onCloseTab(tabKey))}>
        <Close size={14} /> {tab ? "닫기" : "칸 모두 닫기"}
        {tab && key("closeTab") && <span className="menu-key">{key("closeTab")}</span>}
      </button>
      <button type="button" role="menuitem" disabled={!left.length && !right.length} onClick={run(() => onCloseTabs([...left, ...right], tabKey))}>
        <CloseOthers size={14} /> 다른 탭 닫기
      </button>
      <button type="button" role="menuitem" disabled={!left.length} onClick={run(() => onCloseTabs(left, tabKey))}>
        <CloseLeft size={14} /> 왼쪽 탭 닫기
      </button>
      <button type="button" role="menuitem" disabled={!right.length} onClick={run(() => onCloseTabs(right, tabKey))}>
        <CloseRight size={14} /> 오른쪽 탭 닫기
      </button>
      <hr />
      <button type="button" role="menuitem" disabled={!all.length} onClick={run(() => onCloseTabs(all, isPinned ? tabKey : null))}>
        <CloseAll size={14} /> 전부 닫기
      </button>
      <button type="button" role="menuitem" disabled={!props.canReopen} onClick={run(props.onReopen)}>
        <Reopen size={14} /> 닫은 탭 다시 열기{key("reopenTab") && <span className="menu-key">{key("reopenTab")}</span>}
      </button>
      <hr />
      <button
        type="button"
        role="menuitem"
        onClick={run(() => props.onPin(tabKey))}
        title={isPinned ? undefined : "탭 줄 맨 앞에 두고, 여러 탭을 한 번에 닫을 때 남겨요"}
      >
        <Pin size={14} /> {isPinned ? "고정 풀기" : "탭 고정"}
      </button>
      {tab?.kind === "file" && (
        <button type="button" role="menuitem" onClick={run(() => props.onCopyPath(tab))} title="저장소에서부터의 경로와 커서 줄 (src/App.tsx:285)">
          <Copy size={14} /> 경로 복사
        </button>
      )}
      {props.agent && pane && (
        <>
          <hr />
          <RestartItem of={props.agent} busy={props.restarting.includes(pane)} onRestart={restart} onAsk={() => setAsking("restart")} />
          <button type="button" role="menuitem" className="danger" onClick={() => setAsking("end")}>
            <Power size={14} /> 에이전트 종료
          </button>
        </>
      )}
    </div>
  );
}

/** 끄는 동안 탭 줄에 뜨는 유령 탭: 놓으면 새 탭이 이 자리(지금 탭 바로 뒤, `addTab`)에 생긴다.
 *  2026-12-11 「놓으면 새 탭을 열어요 위치가 제일 상단 탭에」 (처음엔 화면 위쪽 가운데에 떠 있는 안내였다) */
function DropGhost({ paths }: { paths: string[] }) {
  const first = paths[0] ?? "";
  const name = first.slice(first.lastIndexOf("/") + 1);
  return (
    <div
      className="tab ghost"
      aria-hidden="true"
      ref={(el) => {
        // 탭이 많아 넘치면 보이게 탭 줄만 민다 (scrollIntoView는 바깥 화면까지 민다)
        const bar = el?.parentElement;
        if (!el || !bar) return;
        if (el.offsetLeft + el.offsetWidth > bar.scrollLeft + bar.clientWidth) bar.scrollLeft = el.offsetLeft + el.offsetWidth - bar.clientWidth;
        else if (el.offsetLeft < bar.scrollLeft) bar.scrollLeft = el.offsetLeft;
      }}
    >
      <span className="tab-name">
        <FileTypeIcon path={first} size={15} />
        {name}
        {paths.length > 1 && <em>외 {paths.length - 1}개</em>}
      </span>
      <span className="tab-ghost-note">놓으면 새 탭에서 열어요</span>
    </div>
  );
}
