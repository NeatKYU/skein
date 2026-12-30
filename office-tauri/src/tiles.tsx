// 칸 나누기의 화면: 탭 하나를 여러 칸으로 나누고 끌어 옮긴다 (2026-12-30 「창 하나에 다른 여러창을 켜고 싶은데 tmux처럼 드래그해서
// 옮기기도 하고」 → 캔버스 「칸 나누기」 시안 1 「한 탭에 여러 칸」). 셈은 tileTree.ts, 탭과 묶음은 App이 쥔다.
// 가볍게 두는 것 셋 (재 보고 정했다):
// - 칸들은 한 줄로 늘어놓고 자리(left · top · 너비 · 높이)만 바꾼다. 옮기거나 나눠도 대화창(xterm · WebGL)을 부수고 새로 만들지 않는다
// - 칸 사이 선을 끄는 동안은 선만 움직이고 놓을 때 한 번 맞춘다 (끌 때마다 맞추면 터미널마다 다시 접고 에이전트가 화면을 새로 그린다)
// - 칸이 하나면 재지도 나누지도 않는다: 전과 똑같은 화면
// 한 화면에 살 수 있는 WebGL은 16개까지라 17번째 대화창부터는 xterm이 느린 그리기(DOM)로 넘어간다
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Close } from "./icons";
import { Splitter } from "./split";
import { fits, GAP, half, MIN_AT, over, place, setAt, sideAt, type Rect, type Target, type Tree } from "./tileTree";
import type { Tab } from "./types";

// ── 끌기: 칸 머리 · 다른 탭 · 왼쪽 목록의 에이전트와 터미널 ──

/** 끌고 있는 것 */
export type Carried = {
  from: "tile" | "tab" | "list";
  /** 놓으면 들어갈 탭 (이미 열려 있으면 그 탭을 옮긴다). 여러 칸 탭을 끌면 그 탭에서 보던 칸 */
  tab: Tab;
  /** 마우스를 따라다니는 이름표 */
  mark: React.ReactNode;
  name: string;
  /** 끄는 동안 흐려질 것 (그 칸 · 그 탭) */
  el?: Element | null;
};

/** 놓을 곳과 미리 칠할 자리 (창에서 잰 px) */
type Hit = { to: Target; box: Rect };

/** 지금 화면이 아는 것: 어디에 놓을 수 있나, 놓으면 · 아무 데도 안 놓으면 무엇을 하나 (화면은 하나뿐이라 여기에 둔다) */
let floor: { aim: (c: Carried, x: number, y: number) => Hit | null; land: (c: Carried, to: Target) => void; miss: () => void } | null = null;
let paint: ((s: { c: Carried; box: Rect | null } | null) => void) | null = null;
/** 이름표의 자리. 마우스가 움직일 때마다 React를 거치지 않고 바로 옮긴다 */
const tag = { el: null as HTMLElement | null, w: 0, x: 0, y: 0 };
const moveTag = () => {
  if (!tag.el) return;
  const x = Math.min(tag.x + 12, window.innerWidth - tag.w - 8);
  const y = Math.min(tag.y + 10, window.innerHeight - 42);
  tag.el.style.transform = `translate(${x}px, ${y}px)`;
};

/** 들어 올린다. 돌려준 것으로 옮기고(`move`) 끝낸다(`end`: 놓기 또는 그만두기). Esc를 누르면 그만둔다(`over`) */
export function lift(c: Carried) {
  const html = document.documentElement;
  let hit: Hit | null = null;
  let done = false;
  html.classList.add("carrying");
  c.el?.setAttribute("data-lifted", "");
  const end = (drop: boolean) => {
    if (done) return;
    done = true;
    window.removeEventListener("keydown", key, true);
    html.classList.remove("carrying");
    c.el?.removeAttribute("data-lifted");
    paint?.(null);
    // 놓은 뒤에 오는 click은 누른 것이 아니다
    const stop = (e: Event) => (e.stopPropagation(), e.preventDefault());
    window.addEventListener("click", stop, { capture: true, once: true });
    window.setTimeout(() => window.removeEventListener("click", stop, true), 0);
    if (drop && hit) floor?.land(c, hit.to);
    else floor?.miss();
  };
  // 포커스는 아직 대화창에 있다: Esc가 에이전트를 멈추지 않게 여기서 끊는다
  const key = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopImmediatePropagation();
    end(false);
  };
  window.addEventListener("keydown", key, true);
  paint?.({ c, box: null });
  return {
    move(x: number, y: number) {
      if (done) return;
      tag.x = x;
      tag.y = y;
      moveTag();
      const next = floor?.aim(c, x, y) ?? null;
      if (JSON.stringify(next) === JSON.stringify(hit)) return;
      hit = next;
      paint?.({ c, box: next?.box ?? null });
    },
    end,
    over: () => done,
  };
}

// 누르는 것이 먼저인 줄과 탭은 제 목록을 벗어나야 든 것이다: 그 안에서는 누르다 얼마를 밀려도 누른 것이다
// (2026-12-21 「에이전트를 클릭하면 드래그하는 모양으로 바뀌는데 … 선택이 안되고」)
/** 왼쪽 목록(도크 · 옆 카드)의 줄: 목록 오른쪽 끝을 넘었나 */
export const outOfList = (row: Element) => {
  const edge = row.closest(".dock")?.getBoundingClientRect().right ?? 0;
  return (m: MouseEvent) => m.clientX > edge;
};
/** 탭: 탭 줄 아래로 나왔나 */
export const outOfStrip = (tab: Element) => {
  const edge = tab.closest(".tabbar")?.getBoundingClientRect().bottom ?? 0;
  return (m: MouseEvent) => m.clientY > edge;
};

/**
 * 누른 채 끌기. 5px 넘게 움직이면, `out`을 주면 거기를 벗어나면 시작한다.
 * 마우스 이벤트로 듣는 까닭은 agents.tsx의 `startDrag`에 적혀 있다.
 */
export function grab(e: React.MouseEvent, make: () => Carried, out?: (m: MouseEvent) => boolean) {
  // ⌃+클릭은 오른쪽 클릭이다
  if (e.button !== 0 || e.ctrlKey) return;
  const [x0, y0] = [e.clientX, e.clientY];
  let carry: ReturnType<typeof lift> | null = null;
  const move = (m: MouseEvent) => {
    // 놓는 신호를 놓쳤다 (누르지 않고 움직이는 중)
    if (!m.which && !m.buttons) return finish(false);
    if (!carry) {
      if (out ? !out(m) : Math.hypot(m.clientX - x0, m.clientY - y0) < 5) return;
      carry = lift(make());
    }
    // 밑에 깔린 대화창이 마우스가 지나간다고 에이전트에 알리지 않게
    m.stopPropagation();
    carry.move(m.clientX, m.clientY);
  };
  const up = () => finish(true);
  const finish = (drop: boolean) => {
    window.removeEventListener("mousemove", move, true);
    window.removeEventListener("mouseup", up, true);
    carry?.end(drop);
  };
  window.addEventListener("mousemove", move, true);
  window.addEventListener("mouseup", up, true);
}

/** 끄는 동안 뜨는 것: 들어갈 자리와 따라다니는 이름표 */
export function CarryLayer() {
  const [s, set] = useState<{ c: Carried; box: Rect | null } | null>(null);
  useEffect(() => {
    paint = set;
    return () => void (paint = null);
  }, []);
  if (!s) return null;
  return (
    <>
      {s.box && <div className="tile-drop" style={css(s.box)} />}
      <div
        className="tile-tag"
        ref={(el) => {
          tag.el = el;
          tag.w = el?.offsetWidth ?? 0;
          moveTag();
        }}
      >
        {s.c.mark}
        <span>{s.c.name}</span>
      </div>
    </>
  );
}

// ── 칸 ──

/** 칸 머리가 하는 일: 끌면 옮기고, 두 번 누르면 크게 보기와 되돌리기, ×는 그 칸만 닫기 */
export type Grip = {
  onMouseDown: (e: React.MouseEvent) => void;
  onDoubleClick: (e: React.MouseEvent) => void;
  close: () => void;
};
/** 머리에 든 단추(×, 편집기의 미리보기 · 비교)를 누른 것은 머리를 누른 게 아니다 */
const onButton = (e: React.MouseEvent) => !!(e.target as Element).closest("button, input, select");

export function gripOf(p: { grab: (e: React.MouseEvent) => void; big: () => void; close: () => void }): Grip {
  return {
    onMouseDown: (e) => {
      if (onButton(e)) return;
      // 글자가 골라지거나 대화창의 포커스가 풀리지 않게
      e.preventDefault();
      p.grab(e);
    },
    onDoubleClick: (e) => !onButton(e) && p.big(),
    close: p.close,
  };
}

/** 칸 닫기 (그 안의 에이전트는 계속 돈다). 다른 칸의 ×를 눌러도 보던 칸의 포커스가 풀리지 않게 누르는 것은 막아 둔다 */
export function TileClose({ onClose }: { onClose: () => void }) {
  return (
    <button type="button" className="tile-x" onMouseDown={(e) => e.preventDefault()} onClick={onClose} aria-label="칸 닫기">
      <Close size={12} />
    </button>
  );
}

export type Tile = {
  /** 담긴 그릇 (React key, tileTree.ts의 `seat`) */
  hold: string;
  /** 든 탭. 지금 안 보이면 null */
  key: string | null;
  /** 안 보이는 동안: `gone` = 그리지 않는다 (편집기), `veil` = 자리와 스크롤은 그대로 (깃 그래프: display: none이면 스크롤이 처음으로 간다) */
  off?: "gone" | "veil";
  /** 칸이 둘 이상일 때의 머리. 편집기 칸은 파일 경로 줄이 머리라 없다 */
  head?: { mark: React.ReactNode; name: string; title?: string; grip: Grip };
  body: React.ReactNode;
};

type Props = {
  className: string;
  tiles: Tile[];
  /** 칸이 둘 이상이면 그 나무 */
  tree: Tree | null;
  /** 포커스가 있는 칸 */
  on: string | null;
  /** 그 칸을 크게 보는 중 */
  zoom: boolean;
  /** 탭 줄 (여기에 놓으면 제 탭이 된다) */
  strip: React.RefObject<HTMLElement | null>;
  /** 다른 칸을 눌렀거나 포커스가 그 칸으로 갔다 */
  onFocus: (key: string) => void;
  /** 칸을 눌렀는데 아무것도 포커스를 안 받았다 (머리를 눌렀을 때): 그 칸의 입력칸에 포커스를 보내 달라 */
  onEnter: (key: string) => void;
  onTree: (tree: Tree) => void;
  onLand: (c: Carried, to: Target) => void;
  children?: React.ReactNode;
};

const css = (r: Rect): React.CSSProperties => ({ left: r.x, top: r.y, width: r.w, height: r.h });

/** 가운데 무대: 칸이 하나면 무대가 곧 그 칸이고, 둘 이상이면 칸마다 카드 하나 */
export function Tiles(props: Props) {
  const { tree, on, zoom } = props;
  const stage = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  const split = tree !== null;
  useLayoutEffect(() => {
    if (!split) return;
    const el = stage.current!;
    const measure = () => setSize((s) => (s?.w === el.clientWidth && s.h === el.clientHeight ? s : { w: el.clientWidth, h: el.clientHeight }));
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => {
      ro.disconnect();
      setSize(null);
    };
  }, [split]);

  // 칸은 처음 그릴 때부터 제 크기여야 한다: 0에서 시작하면 대화창이 두 칸짜리로 붙었다가 커져서 에이전트가 화면을 두 번 그린다.
  // 막 나눴으면 무대에서 바로 재고, 켜자마자 여러 칸이면(새 판으로 다시 켠 뒤) 무대를 잰 다음에 칸을 만든다
  const box = stage.current;
  const room = split ? (size ?? (box && { w: box.clientWidth, h: box.clientHeight })) : null;
  const full: Rect = { x: 0, y: 0, w: room?.w ?? 0, h: room?.h ?? 0 };
  const { rects, bars } = tree && room ? place(tree, full) : { rects: new Map<string, Rect>(), bars: [] };
  if (zoom && on && room) rects.set(on, full);

  const now = useRef(props);
  now.current = props;
  const shown = useRef(rects);
  shown.current = rects;

  // 끌던 것을 놓을 자리
  useEffect(() => {
    const mine = {
      aim: (c: Carried, x: number, y: number): Hit | null => {
        const { tree, on, zoom, strip } = now.current;
        const s = stage.current!.getBoundingClientRect();
        // 보고 있는 탭을 제 화면에 끌어 놓을 데는 없다
        if (c.from === "tab" && (c.tab.key === on || shown.current.has(c.tab.key))) return null;
        if (x < s.left - GAP || x > s.right + GAP || y < 0 || y > s.bottom + GAP) return null;
        if (y < s.top) {
          const b = strip.current?.getBoundingClientRect();
          return c.from !== "tab" && b ? { to: { at: "strip" }, box: { x: b.left, y: b.top, w: b.width, h: 32 } } : null;
        }
        const whole = { x: 0, y: 0, w: s.width, h: s.height };
        const shift = (r: Rect) => ({ ...r, x: r.x + s.left, y: r.y + s.top });
        if (!on) return { to: { at: "stage" }, box: shift(whole) };
        // 칸 하나짜리 탭이거나 크게 보는 중이면 보이는 칸은 하나다
        for (const [key, r] of !tree || zoom ? [[on, whole] as const] : shown.current) {
          if (!over(r, x - s.left, y - s.top)) continue;
          if (key === c.tab.key) return null;
          const side = sideAt(r, x - s.left, y - s.top);
          return fits(r, side) ? { to: { at: "tile", key, side }, box: shift(half(r, side)) } : null;
        }
        return null;
      },
      land: (c: Carried, to: Target) => now.current.onLand(c, to),
      // 줄이나 탭을 누르면서 풀린 포커스를 보던 칸에 돌려준다
      miss: () => {
        const { on, onEnter } = now.current;
        if (on && document.activeElement === document.body) onEnter(on);
      },
    };
    floor = mine;
    return () => void (floor === mine && (floor = null));
  }, []);

  // 누르거나 포커스가 들어온 칸이 보는 칸이다. 편집기 · 대화창이 이벤트를 먼저 쓰기도 해서 위에서(capture) 듣는다
  useEffect(() => {
    const el = stage.current!;
    const tileAt = (e: Event) => (now.current.tree ? (e.target as Element).closest<HTMLElement>("[data-tile]") : null);
    const press = (e: MouseEvent) => {
      const tile = tileAt(e);
      const key = tile?.dataset.tile;
      // ×는 그 칸을 닫을 뿐이다: 옮겨 갔다가 닫으면 보던 칸을 잃는다
      if (!tile || !key || (e.target as Element).closest(".tile-x")) return;
      // 앞 칸의 대화창에 포커스가 남으면 Esc와 친 글이 그리로 간다 (깃 그래프처럼 포커스를 안 받는 칸을 눌렀을 때)
      const was = document.activeElement;
      if (was instanceof HTMLElement && el.contains(was) && !tile.contains(was)) was.blur();
      if (key !== now.current.on) now.current.onFocus(key);
      const done = () =>
        window.setTimeout(() => {
          if (!tile.contains(document.activeElement) && window.getSelection()?.isCollapsed !== false) now.current.onEnter(key);
        }, 0);
      window.addEventListener("mouseup", done, { capture: true, once: true });
    };
    const enter = (e: Event) => {
      const key = tileAt(e)?.dataset.tile;
      if (key && key !== now.current.on) now.current.onFocus(key);
    };
    el.addEventListener("mousedown", press, true);
    el.addEventListener("focusin", enter);
    return () => {
      el.removeEventListener("mousedown", press, true);
      el.removeEventListener("focusin", enter);
    };
  }, []);

  /** 끌고 있는 선과 그 몫. 놓을 때 나무에 넣는다 */
  const [pull, setPull] = useState<{ path: string; at: number } | null>(null);
  const pulled = useRef(pull);
  const drag = (next: { path: string; at: number } | null) => {
    pulled.current = next;
    setPull(next);
  };

  return (
    <div className={`stage${split ? " split-stage" : ""} ${props.className}`} ref={stage}>
      {(split && !room ? [] : [...props.tiles])
        // 차례는 그릇 이름대로: 칸이 자리를 바꿔도 DOM 차례는 그대로다 (React가 노드를 옮기면 스크롤이 처음으로 가고 그림판이 다시 붙는다)
        .sort((a, b) => (a.hold < b.hold ? -1 : 1))
        .map((t) => {
          const r = split && t.key ? rects.get(t.key) : undefined;
          const hidden = zoom && split && t.key !== on;
          return (
            <section
              key={t.hold}
              className={`tile${t.key && t.key === on ? " on" : ""}${t.off ? ` ${t.off}` : ""}${hidden ? " veil" : ""}`}
              data-tile={t.key ?? undefined}
              style={r && css(r)}
            >
              {split && t.head && (
                <header className="tile-head" title={t.head.title} onMouseDown={t.head.grip.onMouseDown} onDoubleClick={t.head.grip.onDoubleClick}>
                  {t.head.mark}
                  <span className="tile-name">{t.head.name}</span>
                  <TileClose onClose={t.head.grip.close} />
                </header>
              )}
              <div className="tile-body">{t.body}</div>
            </section>
          );
        })}
      {!zoom &&
        bars.map((b) => {
          const len = Math.max(1, (b.dir === "x" ? b.full.w : b.full.h) - GAP);
          const moved = pull?.path === b.path ? Math.round((pull.at - b.at) * len) : 0;
          return (
            <div
              key={b.path}
              className="tile-bar"
              style={{ ...css(b.rect), transform: moved ? `translate${b.dir === "x" ? "X" : "Y"}(${moved}px)` : undefined }}
            >
              <Splitter
                dir={b.dir}
                label="칸 크기"
                get={() => (pulled.current?.path === b.path ? pulled.current.at : b.at) * len}
                onSize={(v) => drag({ path: b.path, at: Math.min(1 - MIN_AT, Math.max(MIN_AT, v / len)) })}
                onDone={() => {
                  const p = pulled.current;
                  drag(null);
                  if (p) props.onTree(setAt(tree!, p.path, p.at));
                }}
                onReset={() => props.onTree(setAt(tree!, b.path, 0.5))}
              />
            </div>
          );
        })}
      {props.children}
    </div>
  );
}
