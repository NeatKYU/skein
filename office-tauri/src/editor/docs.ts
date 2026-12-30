// 편집기가 연 파일들: 글 · 저장 · 디스크에서 바뀐 것 · 언어 서버 · 편집기 모양.
// 화면(Workspace.tsx)은 칸마다 하나씩 뜨고 가려지기도 하므로, 파일마다 하나만 있어야 하는 것은 여기에 둔다 (2026-12-30 칸 나누기.
// 그 전에는 화면이 하나뿐이라 Workspace가 다 쥐고 있었다).
// 에이전트가 같은 파일을 고칠 수 있다: 디스크가 바뀌면 수정이 없을 때는 조용히 다시 읽고, 있으면 고르게 한다.
import { useSyncExternalStore } from "react";
import { StateEffect, Text, type EditorState, type TransactionSpec } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { setDiagnostics, type Diagnostic } from "@codemirror/lint";
import { call, listenTo } from "../bridge";
import { getSettings } from "../settings";
import type { Diagnostics, FileFlags, FileRef, LspStatus, Opened, Problem } from "../types";
import { actions, createState, diffExtension, diffSlot, headOf, serverFiles, setHead } from "./extensions";
import { differsFromHead, pictureAt, type Side } from "./ImageDiff";
import { languageFor, mayHaveServer } from "./languages";
import { forgetPicture, imageType, picture, previewKind } from "./Preview";
import { PALETTES, savedThemeId, saveThemeId } from "./themes";
import type { Zoom } from "./ZoomImage";

export type ViewMode = "code" | "preview" | "split";

export type TabData = {
  key: string;
  root: string;
  path: string;
  abs: string;
  /** 커밋을 보는 탭이면 그 커밋 */
  rev?: string;
  /** 글 · 고른 곳 · 되돌리기 기록. 편집기에 떠 있는 동안의 것은 편집기에 있다 (`stateOf`) */
  state: EditorState;
  /** 화면을 떠날 때 보던 자리. 보이는 동안에는 없다 (편집기가 안다) */
  scroll?: StateEffect<unknown>;
  /** 화면에 뜨면 갈 곳 (찾은 줄, 대화창의 `파일:줄`) */
  jump?: FileRef;
  /** 마지막으로 저장하거나 디스크에서 읽은 글 */
  saved: Text;
  mtime: number;
  readonly: boolean;
  diff: boolean;
  problems: Problem[];
  lang: string;
  /** 그림 파일이면 Blob 주소와 크기 (편집기 대신 그림을 보여 준다) */
  image?: { url: string; bytes: number; size?: [number, number] };
  /** 그림을 비교할 수 있으면 두 쪽 (HEAD ↔ 지금 파일, 커밋 보기는 그 커밋 전 ↔ 후). `diff`가 켜지면 나란히 보여 준다 */
  picDiff?: { before: Side; after: Side; labels: [string, string] };
  /** 디스크에서 그림을 다시 읽은 횟수 (비교 화면도 다시 읽게) */
  picVer?: number;
  /** 그림 배율 (없으면 맞춤). 탭마다 기억하고 그림 하나·나란히 비교가 같이 쓴다 */
  zoom?: Zoom;
  /** 마크다운·SVG: 글만, 미리보기만, 나란히 */
  mode: ViewMode;
  /** 미리보기에 넘긴 글 (나란히 볼 때 칠 때마다 조금 모아서 바꾼다) */
  text: string;
  /** 모으는 중인 것: 미리보기 글, 언어 서버에 보낼 글 */
  drawing?: number;
  syncing?: number;
};

/** 앱에 알릴 것 (App.tsx) */
export type Host = {
  onFlags: (key: string, flags: FileFlags) => void;
  onFailed: (key: string, message: string) => void;
  onClosed: (key: string) => void;
  /** 이 탭을 보여 달라 (저장 안 한 수정을 물을 때) */
  onShow: (key: string) => void;
  onSaved: (root: string) => void;
  /** 화면 아래에 잠깐 알리기 */
  onNotice: (text: string) => void;
};
let host: Host;
export const setHost = (h: Host) => void (host = h);

const files = new Map<string, TabData>();
const flags = new Map<string, FileFlags>();
/** 읽는 중인 파일과 다 읽으면 갈 곳: 빠르게 두 번 눌러도 한 번만 읽고 나중 것으로 간다 */
const opening = new Map<string, FileRef>();
/** 그 파일이 떠 있는 편집기 */
const views = new Map<string, EditorView>();
/** 상태 줄의 커서 자리 (Workspace.tsx의 `Cursor`) */
const cursors = new Map<string, (s: EditorState) => void>();
const noServer = new Set<string>();
let servers: LspStatus[] = [];
/** 저장 안 한 수정을 어떻게 할지 묻는 중인 파일 */
let asking: string | null = null;

// ── 바뀌면 떠 있는 편집기들을 다시 그린다 ──

let version = 0;
const watching = new Set<() => void>();
const subscribe = (f: () => void) => {
  watching.add(f);
  return () => void watching.delete(f);
};
export const useFiles = () => useSyncExternalStore(subscribe, () => version);
export function bump() {
  version++;
  for (const f of [...watching]) f();
}

// ── 편집기 모양: 모든 칸이 같다 ──

export function load<T>(key: string, fallback: T): T {
  try {
    const v = localStorage.getItem(key);
    return v === null ? fallback : (JSON.parse(v) as T);
  } catch {
    return fallback;
  }
}
function store(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // 다음에 열 때 기본값일 뿐
  }
}

const ed = new URLSearchParams(location.search).get("ed");
export const look = {
  /** 밝게·어둡게마다 고른 편집기 테마. 앱 테마를 바꾸면 그 쪽 것으로 바뀐다 (주소의 ed=는 미리보기용이라 남기지 않는다) */
  light: ed ?? savedThemeId(false),
  dark: ed ?? savedThemeId(true),
  font: load("ggl.fontSize", 13),
  wrap: load("ggl.wrap", false),
};
export function setLook(p: { font?: number; wrap?: boolean }) {
  if (p.font !== undefined) store("ggl.fontSize", (look.font = Math.min(24, Math.max(10, p.font))));
  if (p.wrap !== undefined) store("ggl.wrap", (look.wrap = p.wrap));
  bump();
}
/** 고른 편집기 테마를 그 테마의 밝기 쪽에 둔다. save: 상태 줄에서 고른 것 (설정 탭은 스스로 남긴다) */
export function chooseTheme(id: string, save: boolean) {
  const p = PALETTES.find((x) => x.id === id);
  if (!p) return;
  look[p.dark ? "dark" : "light"] = id;
  if (save) saveThemeId(p.dark, id);
  bump();
}

// ── 연 파일 ──

export const fileAt = (key: string) => files.get(key);
export const isOpening = (key: string) => opening.has(key);
export const askingFor = () => asking;
export const conflictOf = (key: string) => !!flags.get(key)?.conflict;
export const serverOf = (t: TabData) => ({
  on: serverFiles.has(t.abs) && !t.rev,
  none: noServer.has(t.abs),
  status: servers.find((s) => s.root === t.root && t.path.endsWith(s.lang === "dart" ? ".dart" : ".rs")),
});
export const base = (p: string) => p.slice(p.lastIndexOf("/") + 1);

/** 지금 글과 고른 곳 */
export const stateOf = (t: TabData) => views.get(t.key)?.state ?? t.state;

/** 파일을 편집기에 앉힌다. 돌려준 것을 부르면 글을 남기고 떠난다 */
export function seat(t: TabData, v: EditorView) {
  views.set(t.key, v);
  cursors.get(t.key)?.(v.state);
  return () => {
    if (views.get(t.key) !== v) return;
    t.state = v.state;
    views.delete(t.key);
  };
}
export function watchCursor(t: TabData, show: (s: EditorState) => void) {
  cursors.set(t.key, show);
  show(stateOf(t));
  return () => void (cursors.get(t.key) === show && cursors.delete(t.key));
}

/** 떠 있으면 편집기에서, 아니면 남겨 둔 상태에서 바꾼다. 남겨 둔 스크롤도 글을 따라간다 */
function change(t: TabData, spec: TransactionSpec) {
  const v = views.get(t.key);
  const tr = stateOf(t).update(spec);
  if (v) v.dispatch(tr);
  else t.state = tr.state;
  if (t.scroll) [t.scroll] = StateEffect.mapEffects([t.scroll], tr.changes);
}

function setFlags(key: string, next: Partial<FileFlags>) {
  const cur = flags.get(key) ?? { dirty: false, conflict: false };
  const merged = { ...cur, ...next };
  if (merged.dirty === cur.dirty && merged.conflict === cur.conflict && flags.has(key)) return;
  flags.set(key, merged);
  host.onFlags(key, merged);
  if (merged.conflict !== cur.conflict) bump();
}

const watch = () => call("watch_files", { paths: [...files.values()].filter((t) => !t.rev).map((t) => t.abs) }).catch(() => {});

/** 미리보기가 있는 파일의 마지막 보기 (종류마다 기억한다) */
const MODE_KEY = { markdown: "ggl.mdView", svg: "ggl.svgView" } as const;
const MODE_DEFAULT = { markdown: "code", svg: "preview" } as const;
/** 미리보기가 있는 파일을 처음 열 때의 보기. 개발 빌드의 미리보기 주소 `md=preview|split`이 먼저다. */
function firstMode(path: string): ViewMode {
  const kind = previewKind(path);
  if (!kind) return "code";
  const want = import.meta.env.DEV ? new URLSearchParams(location.search).get("md") : null;
  if (want === "preview" || want === "split" || want === "code") return want;
  return load<ViewMode>(MODE_KEY[kind], MODE_DEFAULT[kind]);
}
/** 미리보기 켜고 끄기. 같은 단추를 다시 누르면 글로 돌아간다. */
export function setMode(t: TabData, want: ViewMode) {
  const kind = previewKind(t.path);
  if (!kind) return;
  t.mode = t.mode === want ? "code" : want;
  store(MODE_KEY[kind], t.mode);
  if (t.mode !== "code") t.text = stateOf(t).sliceDoc();
  bump();
}

export function toggleDiff(t: TabData) {
  // 그림: 그림 하나 ↔ 두 쪽 나란히
  if (t.image && !t.picDiff) return;
  t.diff = !t.diff;
  if (!t.image) change(t, { effects: diffSlot.reconfigure(diffExtension(headOf(stateOf(t)), t.diff)) });
  bump();
}

/** 작업 폴더 그림의 비교: HEAD ↔ 지금 파일 */
const headDiff = (path: string): TabData["picDiff"] => ({
  before: { rev: "HEAD", path },
  after: { rev: "", path },
  labels: ["HEAD (마지막 커밋)", "지금 파일"],
});

const lines = (text: string) => Text.of(text.split(/\r\n?|\n/));

/** 앞뒤가 같은 부분은 두고 가운데만 바꾼다 (커서와 스크롤이 덜 튄다) */
function smallestChange(old: string, next: string) {
  let a = 0;
  while (a < old.length && a < next.length && old[a] === next[a]) a++;
  let b = 0;
  while (b < old.length - a && b < next.length - a && old[old.length - 1 - b] === next[next.length - 1 - b]) b++;
  return { from: a, to: old.length - b, insert: next.slice(a, next.length - b) };
}

/** 그림 탭: 편집기 대신 그림. 디스크에서 바뀌면 다시 읽는다. HEAD와 다르면 나란히 비교할 수 있고(`diff`면 처음부터),
 *  커밋 보기(`rev`)는 그 커밋 전 ↔ 후를 처음부터 나란히 */
async function readImage(key: string, { root, path, rev }: FileRef): Promise<TabData> {
  let pic: { url: string; bytes: number };
  let picDiff: TabData["picDiff"];
  if (rev) {
    // 그 커밋에서 지운 그림이면 지우기 전 것을 보여 준다
    const at = (await pictureAt(root, rev, path)) ?? (await pictureAt(root, `${rev}^`, path));
    if (!at) throw new Error("그 커밋에 이 그림이 없어요");
    pic = at;
    picDiff = { before: { rev: `${rev}^`, path }, after: { rev, path }, labels: ["이 커밋 전", "이 커밋 후"] };
  } else {
    pic = await picture(root, path);
    picDiff = (await differsFromHead(root, path, pic.url).catch(() => false)) ? headDiff(path) : undefined;
  }
  const abs = `${root}/${path}`;
  const state = createState({
    doc: "",
    file: { key, root, path, abs },
    language: [],
    theme: [],
    font: look.font,
    wrap: look.wrap,
    pastEnd: false,
    readOnly: true,
    server: false,
    head: null,
    diff: false,
  });
  return {
    key,
    root,
    path,
    abs,
    rev,
    state,
    saved: state.doc,
    mtime: 0,
    readonly: true,
    problems: [],
    lang: `그림 ${path.slice(path.lastIndexOf(".") + 1).toUpperCase()}`,
    image: pic,
    picDiff,
    diff: !!picDiff && (!!rev || !!opening.get(key)?.diff),
    mode: "code",
    text: "",
  };
}

async function readText(key: string, { root, path, rev }: FileRef): Promise<TabData> {
  const abs = `${root}/${path}`;
  let opened: Opened;
  let headText: string | null;
  if (rev) {
    // 커밋에서 지운 파일은 글이 없고, 새로 넣은 파일은 부모에 없다
    const [now, before] = await Promise.all([
      call<string | null>("file_at", { root, rev, path }),
      call<string | null>("file_at", { root, rev: `${rev}^`, path }).catch(() => null),
    ]);
    opened = { text: now ?? "", mtime: 0, readonly: true };
    headText = before ?? "";
  } else {
    [opened, headText] = await Promise.all([
      call<Opened>("read_file", { root, path }),
      call<string | null>("head_text", { root, path }).catch(() => null),
    ]);
  }
  const lang = languageFor(path, opened.text);
  const language = lang ? await lang.load().catch(() => []) : [];
  const head = headText === null ? null : lines(headText);
  const diff = !!opening.get(key)?.diff && head !== null;
  const state = createState({
    doc: opened.text,
    file: { key, root, path, abs: rev ? `${abs}@${rev}` : abs },
    language,
    // 테마는 편집기에 앉힐 때 앱의 밝기에 맞춰 입힌다 (Workspace.tsx의 `dress`)
    theme: [],
    font: look.font,
    wrap: look.wrap,
    pastEnd: getSettings().scrollPastEnd,
    readOnly: opened.readonly,
    server: !rev && mayHaveServer(path),
    head,
    diff,
  });
  const mode = firstMode(path);
  return {
    key,
    root,
    path,
    abs,
    rev,
    state,
    saved: state.doc,
    mtime: opened.mtime,
    readonly: opened.readonly,
    diff,
    problems: [],
    lang: lang?.name ?? "글자",
    mode,
    text: mode === "code" ? "" : opened.text,
  };
}

/** 파일을 읽어 둔다. 보여 주는 것은 그 파일을 맡은 편집기가 한다 */
export async function open(key: string, ref: FileRef) {
  const reading = opening.has(key);
  opening.set(key, ref);
  if (reading) return;
  listen();
  try {
    const t = await (imageType(ref.path) ? readImage(key, ref) : readText(key, ref));
    const want = opening.get(key);
    // 읽는 사이에 닫았다 (닫았다가 바로 다시 열어 먼저 읽은 것이 있으면 그림을 같이 쓰고 있다)
    if (!want) return files.has(key) ? undefined : letGo(t);
    if (want.line) t.jump = want;
    files.set(key, t);
    setFlags(key, { dirty: false, conflict: false });
    if (t.rev) return;
    watch();
    if (t.image) return;
    if (t.readonly) host.onNotice("UTF-8이 아닌 파일이라 읽기만 할 수 있어요");
    if (mayHaveServer(t.path)) startServer(t);
  } catch (e) {
    if (opening.has(key)) host.onFailed(key, `${base(ref.path)}: ${e}`);
  } finally {
    opening.delete(key);
    bump();
  }
}

/** 다시 안 쓸 그림을 놓는다. 커밋 보기 그림은 그 탭만 쓰는 Blob 주소 */
function letGo(t: TabData) {
  if (t.image) t.rev ? URL.revokeObjectURL(t.image.url) : forgetPicture(t.root, t.path);
}

export async function save(t: TabData, force = false) {
  if (t.readonly) return;
  const state = stateOf(t);
  const doc = state.doc;
  try {
    t.mtime = await call<number>("write_file", {
      root: t.root,
      path: t.path,
      text: state.sliceDoc(),
      expected: force ? null : t.mtime,
    });
    t.saved = doc;
    if (files.get(t.key) === t) setFlags(t.key, { dirty: !stateOf(t).doc.eq(doc), conflict: false });
    host.onSaved(t.root);
  } catch (e) {
    if (String(e) === "changed") setFlags(t.key, { conflict: true });
    else host.onNotice(String(e));
  }
}

/** 디스크에서 다시 읽는다. `force`면 내 수정을 버린다. */
export async function reload(t: TabData, force: boolean) {
  if (t.rev) return;
  if (t.image) {
    forgetPicture(t.root, t.path);
    t.image = await picture(t.root, t.path).catch(() => t.image);
    // HEAD와 같아졌거나(되돌림) 달라졌을 수 있다
    const changed = !!t.image && (await differsFromHead(t.root, t.path, t.image.url).catch(() => false));
    t.picDiff = changed ? headDiff(t.path) : undefined;
    if (!changed) t.diff = false;
    t.picVer = (t.picVer ?? 0) + 1;
    return bump();
  }
  let opened: Opened;
  try {
    opened = await call<Opened>("read_file", { root: t.root, path: t.path });
  } catch {
    return;
  }
  const headText = await call<string | null>("head_text", { root: t.root, path: t.path }).catch(() => null);
  // 읽는 사이에 닫았다
  if (files.get(t.key) !== t) return;
  const head = headText === null ? null : lines(headText);
  const state = stateOf(t);
  const current = state.sliceDoc();
  if (opened.text !== current && !state.doc.eq(t.saved) && !force) return setFlags(t.key, { conflict: true });
  const effects = [setHead.of(head), diffSlot.reconfigure(diffExtension(head, t.diff))];
  change(t, opened.text === current ? { effects } : { changes: smallestChange(current, opened.text), effects });
  t.saved = stateOf(t).doc;
  t.mtime = opened.mtime;
  if (t.mode !== "code") t.text = opened.text;
  setFlags(t.key, { dirty: false, conflict: false });
  bump();
}

export function close(key: string, force = false) {
  // 읽는 중이면 다 읽어도 버린다
  opening.delete(key);
  const t = files.get(key);
  if (!t) return host.onClosed(key);
  if (!force && !stateOf(t).doc.eq(t.saved)) {
    setAsking(key);
    host.onShow(key);
    return;
  }
  if (asking === key) asking = null;
  files.delete(key);
  flags.delete(key);
  window.clearTimeout(t.drawing);
  window.clearTimeout(t.syncing);
  letGo(t);
  if (!t.rev && ![...files.values()].some((x) => x.abs === t.abs && !x.rev)) {
    serverFiles.delete(t.abs);
    call("lsp_close", { root: t.root, path: t.path }).catch(() => {});
  }
  if (!t.rev) watch();
  host.onClosed(key);
}
export function setAsking(key: string | null) {
  asking = key;
  bump();
}

export type WorkspaceHandle = {
  /** 탭을 닫는다. 저장 안 한 수정이 있으면 먼저 묻는다. */
  close: (key: string) => void;
  /** 설정 탭에서 테마·글자 크기·줄 접기를 바꿨다 */
  setEditor: (p: { themeId?: string; font?: number; wrap?: boolean }) => void;
  /** 그 탭의 커서 줄 (탭 메뉴의 경로 복사 `경로:줄`, 닫은 탭을 다시 열 때 그 줄로). 그림 탭이나 아직 못 읽은 탭이면 null */
  line: (key: string) => number | null;
};
export const handle: WorkspaceHandle = {
  close: (key) => close(key),
  setEditor: (p) => {
    if (p.themeId !== undefined) chooseTheme(p.themeId, false);
    setLook(p);
  },
  line: (key) => {
    const t = files.get(key);
    if (!t || t.image) return null;
    const st = stateOf(t);
    return st.doc.lineAt(st.selection.main.head).number;
  },
};

// ── 편집기에서 오는 것 (extensions.ts) ──

actions.save = (f) => {
  const t = files.get(f.key);
  if (t) void save(t);
};
actions.zoom = (step) => setLook({ font: look.font + step });
actions.toggleWrap = () => setLook({ wrap: !look.wrap });
actions.changed = (f, state, docChanged) => {
  const t = files.get(f.key);
  if (!t) return;
  t.state = state;
  cursors.get(t.key)?.(state);
  if (!docChanged) return;
  setFlags(t.key, { dirty: !state.doc.eq(t.saved) });
  if (t.mode !== "code") {
    window.clearTimeout(t.drawing);
    t.drawing = window.setTimeout(() => {
      t.text = stateOf(t).sliceDoc();
      bump();
    }, 150);
  }
  if (serverFiles.has(t.abs) && !t.rev) {
    window.clearTimeout(t.syncing);
    t.syncing = window.setTimeout(() => {
      call("lsp_sync", { root: t.root, path: t.path, text: stateOf(t).doc.toString() }).catch(() => {});
    }, 500);
  }
};

// ── 바깥에서 오는 것: 디스크에서 바뀐 파일, 언어 서버의 문제와 사정 ──

let listening = false;
/** 처음 파일을 열 때 한 번 */
function listen() {
  if (listening) return;
  listening = true;
  // 에이전트가 파일을 고치면 알림이 온다. 한꺼번에 여러 번 오므로 조금 모아서 한 번만 읽는다.
  const timers = new Map<string, number>();
  void listenTo<string>("file-changed", (abs) => {
    window.clearTimeout(timers.get(abs));
    const read = () => {
      timers.delete(abs);
      for (const t of files.values()) if (t.abs === abs && !t.rev) void reload(t, false);
    };
    timers.set(abs, window.setTimeout(read, 200));
  });
  void listenTo<Diagnostics>("diagnostics", (d) => {
    for (const t of files.values()) {
      if (t.abs !== d.path || t.rev) continue;
      t.problems = d.problems;
      const v = views.get(t.key);
      if (v) showProblems(t, v);
    }
    bump();
  });
  window.setInterval(() => serverFiles.size > 0 && refreshServers(), 30_000);
}

function toPos(doc: Text, [line, ch]: [number, number]): number {
  if (line >= doc.lines) return doc.length;
  const l = doc.line(line + 1);
  return Math.min(l.from + ch, l.to);
}
export function showProblems(t: TabData, v: EditorView) {
  const { doc } = v.state;
  const diags: Diagnostic[] = t.problems.map((p) => {
    const from = toPos(doc, p.from);
    return {
      from,
      to: Math.max(from, toPos(doc, p.to)),
      severity: p.severity === 1 ? "error" : p.severity === 2 ? "warning" : "info",
      message: p.message,
    };
  });
  v.dispatch(setDiagnostics(v.state, diags));
}

let again: number | undefined;
function refreshServers() {
  call<LspStatus[]>("lsp_status")
    .then((list) => {
      // 도우미가 프로젝트를 읽는 동안만 2초마다 다시 본다 (끝나면 "켜짐"으로 바뀐다)
      window.clearTimeout(again);
      if (list.some((s) => s.busy)) again = window.setTimeout(refreshServers, 2000);
      if (JSON.stringify(list) === JSON.stringify(servers)) return;
      servers = list;
      bump();
    })
    .catch(() => {});
}
function startServer(t: TabData) {
  call<boolean>("lsp_sync", { root: t.root, path: t.path, text: t.state.sliceDoc() })
    .then((ok) => {
      if (ok) serverFiles.add(t.abs);
      else noServer.add(t.abs);
      bump();
      refreshServers();
      // 분석 시작 알림은 조금 뒤에 온다
      window.setTimeout(refreshServers, 1500);
    })
    .catch((e) => {
      noServer.add(t.abs);
      bump();
      host.onNotice(`자동완성 도우미를 켜지 못했어요: ${e}`);
    });
}
