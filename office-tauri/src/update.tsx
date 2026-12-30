// 새 판 카드 (2026-12-30 캔버스 「업데이트 배너 (12-30)」 시안 1: 왼쪽 도크 맨 아래, 접은 도크면 아이콘 하나).
// 「업데이트」를 누르면 뒤에서 받고, 다 받으면 저절로 껐다 켠다 (「다 다운로드 받으면 알아서 껐다 켜지도록 해줘」). 일은 `update.rs`가 한다.
// 저절로 끄기 전에 기다리는 것: 저장 안 한 파일(`hold`) · 열린 창 · 치는 중(`QUIET_MS`) · 도는 git이나 저장(Rust의 `WORKING`).
// 앱을 끄면 잊던 탭 · 쓰던 글은 `keep`이 넘겨서 새 앱이 이어 연다 (`App.tsx`의 `resume`).
import { useEffect, useRef, useSyncExternalStore } from "react";
import { call, listenTo } from "./bridge";
import { Close } from "./icons";

/** 켜고 이만큼 뒤에 처음 묻는다 (켜는 일과 겹치지 않게) */
const FIRST_MS = 5000;
/** 이만큼 지났을 때만 다시 묻는다. 그 사이 맥이 잤거나 창이 가려져 있었으면 다시 앞으로 올 때 */
const EVERY_MS = 3 * 3600_000;
const TICK_MS = 30 * 60_000;
/** 마지막으로 누르거나 친 뒤 이만큼 조용하면 다시 켠다 */
const QUIET_MS = 2500;
const SKIP = "ggl.skipVersion";

/** 다시 켜기를 미룰 까닭: 사람이 해 줄 일이면 그 탭과 할 말, 곧 끝날 일이면 "soon" */
export type Hold = { tab: string; text: string } | "soon" | null;

type State =
  | { at: "new"; v: string }
  | { at: "get"; v: string; pct: number }
  | { at: "wait"; v: string; hold: Hold }
  | { at: "fail"; v: string; place: boolean; text: string };

let state: State | null = null;
/** 나온 새 판 (건너뛰었어도: 설정에서 다시 받을 수 있게) */
let latest: string | null = null;
const subs = new Set<() => void>();
const subscribe = (f: () => void) => {
  subs.add(f);
  return () => void subs.delete(f);
};
function set(next: State | null) {
  state = next;
  subs.forEach((f) => f());
}

function skipped(): string | null {
  try {
    return localStorage.getItem(SKIP);
  } catch {
    return null;
  }
}

/** 숫자 뒤 조사: 0.15.0이 · 0.15.2가 / 0.15.0으로 · 0.15.1로 (끝 숫자를 읽는 소리의 받침) */
const sub = (v: string) => (/[2459]$/.test(v) ? "가" : "이");
export const toward = (v: string) => (/[036]$/.test(v) ? "으로" : "로");

async function fetchIt(v: string) {
  set({ at: "get", v, pct: 0 });
  const off = await listenTo<number>("update-progress", (pct) => {
    if (state?.at === "get" && pct !== state.pct) set({ ...state, pct });
  });
  try {
    await call("update_fetch", { version: v });
    // 받는 동안 ×를 눌렀으면(카드가 바뀌었으면) 켜지 않는다
    if (state?.at === "get") set({ at: "wait", v, hold: "soon" });
  } catch (e) {
    if (state?.at === "get") broke(v, e);
  } finally {
    off();
  }
}

function broke(v: string, e: unknown) {
  const why = e as { kind?: string; text?: string };
  set({ at: "fail", v, place: why?.kind === "place", text: why?.text ?? String(e) });
}

function close() {
  if (!state) return;
  const { at, v } = state;
  if (at === "new") {
    try {
      localStorage.setItem(SKIP, v);
    } catch {
      // 다음에 켤 때 한 번 더 뜰 뿐
    }
    set(null);
  } else {
    if (at === "get") void call("update_cancel").catch(() => {});
    set({ at: "new", v });
  }
}

/** App이 한 번 부른다: 새 판을 묻고, 다 받았으면 때를 봐서 다시 켠다. 돌려주는 것 = 카드가 떠 있나 */
export function useUpdates(ask: { hold: () => Hold; keep: () => unknown }): boolean {
  const now = useRef(ask);
  now.current = ask;
  const at = useSyncExternalStore(subscribe, () => state?.at ?? null);
  useEffect(() => {
    let last = 0;
    const look = () => {
      if (document.hidden || (state && state.at !== "new") || Date.now() - last < EVERY_MS) return;
      last = Date.now();
      call<string | null>("update_check")
        .then((v) => {
          if (state && state.at !== "new") return;
          latest = v;
          set(v && v !== skipped() ? { at: "new", v } : null);
        })
        // 인터넷이 없었으면 다음 차례에 다시
        .catch(() => void (last = 0));
    };
    const first = window.setTimeout(look, FIRST_MS);
    const timer = window.setInterval(look, TICK_MS);
    // 켠 지 얼마 안 돼 창을 눌렀을 때는 위의 첫 물음이 맡는다
    const onFocus = () => last && look();
    window.addEventListener("focus", onFocus);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, []);
  useEffect(() => {
    if (at !== "wait") return;
    let touched = Date.now();
    let asking = false;
    const touch = () => void (touched = Date.now());
    const timer = window.setInterval(async () => {
      if (asking || state?.at !== "wait") return;
      const s = state;
      const hold = now.current.hold() ?? (document.querySelector('[role="dialog"], [role="menu"]') ? "soon" : null);
      if (JSON.stringify(hold ?? "soon") !== JSON.stringify(s.hold)) set({ ...s, hold: hold ?? "soon" });
      if (hold || Date.now() - touched < QUIET_MS) return;
      asking = true;
      try {
        // 도는 일이 있으면 false: 조금 뒤 다시. 됐으면 앱이 곧 꺼진다
        if (!(await call<boolean>("update_restart", { keep: now.current.keep() }))) asking = false;
      } catch (e) {
        broke(s.v, e);
      }
    }, 500);
    for (const e of ["keydown", "mousedown"]) window.addEventListener(e, touch, true);
    return () => {
      window.clearInterval(timer);
      for (const e of ["keydown", "mousedown"]) window.removeEventListener(e, touch, true);
    };
  }, [at]);
  return at !== null;
}

const notes = (v: string) => void call("open_url", { url: `https://github.com/NeatKYU/skein/releases/tag/skein-v${v}` }).catch(() => {});

/** 상태마다의 글 · 단추 · × 의 뜻 */
function words(s: State) {
  switch (s.at) {
    case "new":
      return { title: `Skein ${s.v}${sub(s.v)} 나왔어요`, act: "업데이트", no: "이 판 건너뛰기" };
    case "get":
      return { title: `Skein ${s.v} 받는 중`, act: null, no: "그만 받기" };
    case "wait":
      return { title: "곧 다시 켜져요", act: null, no: "나중에" };
    case "fail":
      return { title: s.place ? "바꾸지 못했어요" : "받지 못했어요", act: s.place ? "다시" : "다시 받기", no: "닫기" };
  }
}

/** 펼친 도크 맨 아래 카드 */
export function UpdateCard({ onTab }: { onTab: (key: string) => void }) {
  const s = useSyncExternalStore(subscribe, () => state);
  if (!s) return null;
  const { title, act, no } = words(s);
  const hold = s.at === "wait" && typeof s.hold === "object" ? s.hold : null;
  return (
    <section className="up-card" aria-label="업데이트">
      <div className="up-row">
        <span className="up-text" role="status">
          <b>{hold ? `Skein ${s.v} 받았어요` : title}</b>
          <small title={s.at === "fail" ? s.text : undefined}>
            {s.at === "new" ? (
              <button type="button" className="up-link" onClick={() => notes(s.v)}>
                바뀐 것 보기
              </button>
            ) : s.at === "get" ? (
              `${s.pct}%`
            ) : hold ? (
              <button type="button" className="up-link" onClick={() => onTab(hold.tab)}>
                {hold.text}
              </button>
            ) : s.at === "wait" ? (
              "에이전트는 계속 돌아요"
            ) : s.place ? (
              "응용 프로그램 폴더로 옮겨 주세요"
            ) : (
              "지금 판은 그대로예요"
            )}
          </small>
        </span>
        {act && (
          <button type="button" className="pill dark" onClick={() => void fetchIt(s.v)}>
            {act}
          </button>
        )}
        <button type="button" className="up-x" title={no} aria-label={no} onClick={close}>
          <Close size={12} />
        </button>
      </div>
      {s.at === "get" && (
        <div className="up-bar">
          <i style={{ transform: `scaleX(${s.pct / 100})` }} />
        </div>
      )}
    </section>
  );
}

/** 접은 도크 맨 아래 아이콘 */
export function UpdateDot({ onTab }: { onTab: (key: string) => void }) {
  const s = useSyncExternalStore(subscribe, () => state);
  if (!s) return null;
  const { title } = words(s);
  const hold = s.at === "wait" && typeof s.hold === "object" ? s.hold : null;
  const label = hold ? hold.text : s.at === "get" ? `${title} ${s.pct}%` : s.at === "new" ? `Skein ${s.v}${toward(s.v)} 업데이트` : title;
  const press = () => {
    if (hold) onTab(hold.tab);
    else if (s.at === "new" || s.at === "fail") void fetchIt(s.v);
  };
  return (
    <button type="button" className="up-dot" title={label} aria-label={label} onClick={press}>
      {s.at === "get" ? <Ring pct={s.pct} /> : s.at === "wait" && !hold ? <Ring pct={100} /> : <Down />}
    </button>
  );
}

/** 설정 맨 위: 지금 판. 건너뛴 새 판이 있으면 여기서 다시 받는다 */
export function UpdateLine({ version }: { version: string }) {
  const s = useSyncExternalStore(subscribe, () => state);
  return (
    <span className="set-brand-v">
      {version}
      {!s && latest && (
        <button type="button" className="up-link" onClick={() => void fetchIt(latest!)}>
          {latest}
          {toward(latest)} 업데이트
        </button>
      )}
    </span>
  );
}

const Down = () => (
  <svg width={17} height={17} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M12 4v11M7.5 10.5L12 15l4.5-4.5M5 20h14" />
  </svg>
);

function Ring({ pct }: { pct: number }) {
  const c = 2 * Math.PI * 8;
  return (
    <svg width={18} height={18} viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth={2} aria-hidden="true">
      <circle cx={9} cy={9} r={8} opacity={0.25} />
      <circle cx={9} cy={9} r={8} strokeLinecap="round" strokeDasharray={`${(c * pct) / 100} ${c}`} transform="rotate(-90 9 9)" />
    </svg>
  );
}
