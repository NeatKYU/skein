// 마우스를 올리면 바로 뜨는 말풍선. title이 있는 요소면 다 된다 (WKWebView의 기본 말풍선은 늦게 뜨거나 안 뜬다).
// 처음 올릴 때 title을 data-tip으로 옮겨서 기본 말풍선이 겹쳐 뜨지 않게 한다.
// 커서는 가리킨 점에서 아래로 뻗어서, 말풍선은 요소 위에 띄운다. 위가 모자라면(창 맨 위 단추) 커서 끝보다 아래에
// (2026-12-22 「커서가 다 가리는데 불편해」: 요소 바로 아래 6px에 띄워서, 손쉬운 사용에서 키운 커서가 글자를 덮었다).
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { call } from "./bridge";

const DELAY_MS = 300;
const GAP = 6;
/** 보통 크기 커서가 가리킨 점에서 아래로 뻗는 길이 (macOS 26에서 잼: 화살표 15.8, 손 17.8) */
const CURSOR_DOWN = 18;

/** y: 말풍선이 뜬 동안 커서가 가장 아래로 내려간 자리 */
type Tip = { text: string; rect: DOMRect; y: number };

export function Tips() {
  const [tip, setTip] = useState<Tip | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<React.CSSProperties>({ visibility: "hidden" });
  const cursorScale = useRef(1);

  // 커서 크기는 시스템 설정에서 바꾸고 돌아올 때 다시 읽는다
  useEffect(() => {
    const load = () => void call<number>("cursor_scale").then((n) => (cursorScale.current = n)).catch(() => {});
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, []);

  useEffect(() => {
    let timer: number | undefined;
    let current: Element | null = null;
    let y = 0;
    const hide = () => {
      window.clearTimeout(timer);
      current = null;
      setTip(null);
    };
    const move = (e: MouseEvent) => {
      y = e.clientY;
      setTip((t) => (t && y > t.y ? { ...t, y } : t));
    };
    const over = (e: MouseEvent) => {
      y = e.clientY;
      const el = (e.target as Element | null)?.closest?.("[title],[data-tip]") ?? null;
      if (el === current) return;
      hide();
      if (!el) return;
      const title = el.getAttribute("title");
      if (title) {
        el.setAttribute("data-tip", title);
        el.removeAttribute("title");
      }
      const text = el.getAttribute("data-tip");
      if (!text) return;
      current = el;
      timer = window.setTimeout(() => {
        if (current === el && el.isConnected) setTip({ text: el.getAttribute("data-tip") ?? text, rect: el.getBoundingClientRect(), y });
      }, DELAY_MS);
    };
    const out = (e: MouseEvent) => {
      if (!e.relatedTarget) hide();
    };
    document.addEventListener("mousemove", move, { passive: true });
    document.addEventListener("mouseover", over);
    document.addEventListener("mouseout", out);
    document.addEventListener("mousedown", hide, true);
    document.addEventListener("keydown", hide, true);
    document.addEventListener("scroll", hide, true);
    window.addEventListener("blur", hide);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("mousemove", move);
      document.removeEventListener("mouseover", over);
      document.removeEventListener("mouseout", out);
      document.removeEventListener("mousedown", hide, true);
      document.removeEventListener("keydown", hide, true);
      document.removeEventListener("scroll", hide, true);
      window.removeEventListener("blur", hide);
    };
  }, []);

  // 요소 위 가운데에 띄우고, 화면 밖으로 나가면 안쪽으로, 위가 모자라면 아래로 (커서 그림 끝을 피해서)
  useLayoutEffect(() => {
    if (!tip || !box.current) return;
    const w = box.current.offsetWidth;
    const h = box.current.offsetHeight;
    const { rect, y } = tip;
    const left = Math.min(Math.max(8, rect.left + rect.width / 2 - w / 2), window.innerWidth - w - 8);
    const above = rect.top - GAP - h;
    const below = Math.max(rect.bottom, y + CURSOR_DOWN * cursorScale.current) + GAP;
    setPos({ left, top: above >= 8 ? above : Math.min(below, window.innerHeight - h - 8) });
  }, [tip]);

  if (!tip) return null;
  return (
    <div className="tip" role="tooltip" ref={box} style={pos}>
      {tip.text}
    </div>
  );
}
