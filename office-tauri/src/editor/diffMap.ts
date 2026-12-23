// 비교 칸 오른쪽 띠: 파일 전체를 작게 그려서 어디가 바뀌었는지 스크롤하지 않고 한눈에 본다
// (2026-12-23 「오른쪽에 미리보기 좀 나오게 … 지금은 어딘지 모르고 계속 스크롤 해야함」).
// 줄마다 들여쓰기 · 길이만큼 막대를 긋고 (코드 모양), 지운 줄은 빨강 · 새 줄은 초록으로 칠한다.
// 나란히 보기면 왼쪽 줄기 = 전, 오른쪽 줄기 = 후 (편집기처럼 맞은편에만 있는 줄은 빈 자리로 맞춘다). 한 칸 보기면 한 줄기.
// 지금 보이는 곳은 옅은 상자. 띠를 누르면 그 자리로 (바뀐 곳 가까이면 그 바뀐 곳으로), 끌면 따라 스크롤, 휠도 비교 칸으로 넘긴다.
// 비교 칸은 줄을 바꾸지 않아서 (lineWrapping 없음) 줄 수만으로 자리를 셈한다.
import type { Chunk } from "@codemirror/merge";
import type { Text } from "@codemirror/state";

/** 줄 종류: 그대로 · 새 줄 · 지운 줄 · 빈 자리 (맞은편에만 있는 줄) */
const SAME = 0;
const ADDED = 1;
const DELETED = 2;
const GAP = 3;

/** 한 줄기의 줄들 (종류, 들여쓰기 칸, 글 길이) */
class Column {
  kind: number[] = [];
  indent: number[] = [];
  len: number[] = [];
  line(kind: number, text: string) {
    let ind = 0;
    let i = 0;
    for (; i < text.length; i++) {
      const c = text.charCodeAt(i);
      if (c === 32) ind++;
      else if (c === 9) ind += 4;
      else break;
    }
    let end = text.length;
    while (end > i && text.charCodeAt(end - 1) <= 32) end--;
    this.kind.push(kind);
    this.indent.push(ind);
    this.len.push(end - i);
  }
  gap() {
    this.kind.push(GAP);
    this.indent.push(0);
    this.len.push(0);
  }
}

export type DiffRows = {
  cols: Column[];
  count: number;
  /** 바뀐 곳마다 [첫 줄, 끝 줄 다음] (띠의 줄 번호) */
  chunks: [number, number][];
};

/** 전(a) · 후(b) 글과 바뀐 곳으로 띠의 줄을 만든다. pair = 나란히 보기 (전 · 후 두 줄기, 바뀐 곳은 긴 쪽 줄 수만큼) */
export function diffRows(a: Text, b: Text, chunks: readonly Chunk[], pair: boolean): DiffRows {
  const left = new Column();
  const right = pair ? new Column() : left;
  const spans: [number, number][] = [];
  /** 다음에 볼 줄 번호 (1부터) */
  let la = 1;
  let lb = 1;
  const first = (doc: Text, pos: number) => (pos > doc.length ? doc.lines + 1 : doc.lineAt(pos).number);
  /** 안 바뀐 줄: a는 toA 앞까지, b는 toB 앞까지 (두 쪽 수는 같다) */
  const same = (toA: number, toB: number) => {
    const n = Math.max(toA - la, toB - lb);
    for (let i = 0; i < n; i++) {
      if (pair) {
        if (la + i < toA) left.line(SAME, a.line(la + i).text);
        else left.gap();
        if (lb + i < toB) right.line(SAME, b.line(lb + i).text);
        else right.gap();
      } else if (lb + i < toB) left.line(SAME, b.line(lb + i).text);
    }
    la = toA;
    lb = toB;
  };
  for (const c of chunks) {
    const sA = first(a, c.fromA);
    const sB = first(b, c.fromB);
    same(sA, sB);
    const eA = c.fromA === c.toA ? sA : a.lineAt(c.endA).number + 1;
    const eB = c.fromB === c.toB ? sB : b.lineAt(c.endB).number + 1;
    const start = left.kind.length;
    if (pair) {
      const n = Math.max(eA - sA, eB - sB);
      for (let i = 0; i < n; i++) {
        if (sA + i < eA) left.line(DELETED, a.line(sA + i).text);
        else left.gap();
        if (sB + i < eB) right.line(ADDED, b.line(sB + i).text);
        else right.gap();
      }
    } else {
      // 한 칸 보기는 지운 줄을 새 줄 위에 펼친다
      for (let n = sA; n < eA; n++) left.line(DELETED, a.line(n).text);
      for (let n = sB; n < eB; n++) left.line(ADDED, b.line(n).text);
    }
    spans.push([start, left.kind.length]);
    la = eA;
    lb = eB;
  }
  same(a.lines + 1, b.lines + 1);
  return { cols: pair ? [left, right] : [left], count: left.kind.length, chunks: spans };
}

/** 띠 안쪽 여백, 두 줄기 사이, 한 줄이 가장 크게 그려질 높이 (짧은 파일이 늘어나 보이지 않게), 한 줄기 너비에 담을 글자 수 */
const PAD = 5;
const TOP = 3;
const SPLIT = 4;
const MAX_ROW = 3;
const COLS = 72;

type Handlers = {
  /** 바뀐 곳 k로 (↑↓와 같은 이동) */
  chunk: (k: number) => void;
  /** 띠를 눌러 옮긴 자리 위로 마지막 바뀐 곳 (다음 ↓가 그 아래 바뀐 곳으로 가게) */
  passed: (k: number) => void;
};

/** host 안에 띠를 그리고, scroller(비교 칸의 스크롤 칸)와 묶는다. content는 글 높이가 바뀌는지 볼 칸. 돌려준 함수로 뗀다. */
export function mountDiffMap(host: HTMLElement, scroller: HTMLElement, content: Element, rows: DiffRows, on: Handlers): () => void {
  const canvas = document.createElement("canvas");
  const view = document.createElement("div");
  view.className = "gd-map-view";
  view.hidden = true;
  host.replaceChildren(canvas, view);

  const css = getComputedStyle(host);
  const pick = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  const ink = { code: pick("--text", "#888"), add: pick("--work", "#1d8f4e"), del: pick("--danger", "#c2413b") };

  /** 그린 높이와 한 줄 높이 (파일이 길면 1px보다 작다) */
  let drawn = 0;
  let row = 0;

  const draw = () => {
    const w = host.clientWidth;
    const h = host.clientHeight;
    if (!w || !h) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    canvas.style.width = `${w}px`;
    canvas.style.height = `${h}px`;
    const g = canvas.getContext("2d");
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    row = Math.min(MAX_ROW, (h - TOP * 2) / Math.max(1, rows.count));
    drawn = row * rows.count;
    const bar = row >= 1.5 ? row * 0.66 : row;
    const n = rows.cols.length;
    const colW = (w - PAD * 2 - SPLIT * (n - 1)) / n;
    const cw = colW / COLS;
    rows.cols.forEach((col, ci) => {
      const x0 = PAD + ci * (colW + SPLIT);
      const line = (r: number) => {
        const len = col.len[r];
        if (!len) return;
        const x = Math.min(col.indent[r] * cw, colW - 1);
        g.fillRect(x0 + x, TOP + r * row, Math.max(1, Math.min(len * cw, colW - x)), bar);
      };
      // 코드 모양 (안 바뀐 줄)
      g.fillStyle = ink.code;
      g.globalAlpha = 0.2;
      for (let r = 0; r < col.kind.length; r++) if (col.kind[r] === SAME) line(r);
      // 바뀐 줄: 같은 종류가 이어진 덩어리마다. 1~2줄짜리라 아주 얇으면 꽉 찬 막대로 (긴 파일에서도 보이게)
      for (let r = 0; r < col.kind.length; ) {
        const k = col.kind[r];
        let e = r + 1;
        while (e < col.kind.length && col.kind[e] === k) e++;
        if (k === ADDED || k === DELETED) {
          g.fillStyle = k === ADDED ? ink.add : ink.del;
          const y = TOP + r * row;
          const tall = (e - r) * row;
          if (tall < 3) {
            g.globalAlpha = 0.9;
            const hh = Math.max(2, tall);
            g.fillRect(x0, y + (tall - hh) / 2, colW, hh);
          } else {
            // 덩어리는 그 색으로 칠하고 그 안의 코드 모양은 더 진하게
            g.globalAlpha = 0.5;
            g.fillRect(x0, y, colW, tall);
            g.globalAlpha = 1;
            for (let i = r; i < e; i++) line(i);
          }
        }
        r = e;
      }
    });
    g.globalAlpha = 1;
  };

  /** 지금 보이는 곳 상자 (스크롤이 없으면 숨긴다) */
  const place = () => {
    const sh = scroller.scrollHeight;
    const ch = scroller.clientHeight;
    if (!drawn || sh <= ch + 1) {
      view.hidden = true;
      return;
    }
    view.hidden = false;
    view.style.top = `${TOP + (scroller.scrollTop / sh) * drawn}px`;
    view.style.height = `${Math.max(6, (ch / sh) * drawn)}px`;
  };

  const yOf = (e: MouseEvent) => e.clientY - host.getBoundingClientRect().top;
  /** 띠의 y가 상자 위끝이 되게 스크롤 */
  const scrollTo = (y: number) => {
    scroller.scrollTop = ((y - TOP) / drawn) * scroller.scrollHeight;
  };
  const boxTop = () => TOP + (scroller.scrollTop / Math.max(1, scroller.scrollHeight)) * drawn;
  const boxH = () => (scroller.clientHeight / Math.max(1, scroller.scrollHeight)) * drawn;

  /** 끄는 중이면 누른 자리와 상자 위끝의 거리. 마우스 이벤트로 듣는다: 앱 WebKit은 바쁘면 pointerup을 pointermove로 바꿔 보낸다
   *  (agents.tsx 목록 끌기와 같은 까닭). 놓은 알림을 놓쳐도 단추가 떨어진 채 움직이면(buttons 0) 끝낸다 */
  let grab = -1;
  /** 바뀐 곳으로 뛰면 편집기가 다음 그림에서 스크롤해서, 잡은 자리는 첫 움직임에서 잰다 */
  let regrab = false;
  const down = (e: MouseEvent) => {
    if (e.button !== 0 || !drawn) return;
    e.preventDefault();
    const y = yOf(e);
    const top = boxTop();
    if (!view.hidden && y >= top && y <= top + boxH()) {
      grab = y - top;
    } else {
      // 바뀐 곳 가까이(5px)를 누르면 그 바뀐 곳으로, 아니면 누른 자리가 가운데 오게
      const at = (y - TOP) / row;
      const slack = Math.max(1, 5 / row);
      let best = -1;
      let dist = Infinity;
      rows.chunks.forEach(([s, end], k) => {
        const d = at < s ? s - at : at >= end ? at - end + 1 : 0;
        if (d <= slack && d < dist) {
          best = k;
          dist = d;
        }
      });
      regrab = best >= 0;
      if (best >= 0) on.chunk(best);
      else {
        scrollTo(y - boxH() / 2);
        let above = -1;
        rows.chunks.forEach(([s], k) => {
          if (s <= at) above = k;
        });
        on.passed(above);
      }
      grab = Math.min(Math.max(0, y - boxTop()), boxH());
    }
    host.classList.add("drag");
    window.addEventListener("mousemove", move, true);
    window.addEventListener("mouseup", up, true);
  };
  const up = () => {
    grab = -1;
    host.classList.remove("drag");
    window.removeEventListener("mousemove", move, true);
    window.removeEventListener("mouseup", up, true);
  };
  const move = (e: MouseEvent) => {
    if (grab < 0 || !(e.buttons & 1)) up();
    else if (regrab) {
      regrab = false;
      grab = Math.min(Math.max(0, yOf(e) - boxTop()), boxH());
    } else scrollTo(yOf(e) - grab);
  };
  const wheel = (e: WheelEvent) => {
    e.preventDefault();
    scroller.scrollTop += e.deltaY;
  };

  host.addEventListener("mousedown", down);
  host.addEventListener("wheel", wheel, { passive: false });
  scroller.addEventListener("scroll", place, { passive: true });
  // 띠 크기(비교 칸 높이를 끌 때), 스크롤 칸 크기, 글 높이(줄 높이를 잰 뒤 · 글자 크기)가 바뀌면 다시
  const ro = new ResizeObserver(() => {
    draw();
    place();
  });
  ro.observe(host);
  ro.observe(scroller);
  ro.observe(content);
  draw();
  place();

  return () => {
    ro.disconnect();
    up();
    host.removeEventListener("mousedown", down);
    host.removeEventListener("wheel", wheel);
    scroller.removeEventListener("scroll", place);
    host.replaceChildren();
  };
}
