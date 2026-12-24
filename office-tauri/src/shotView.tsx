// 할 일의 첨부를 크게 보는 창 (2026-12-23 「첨부된 파일이나 동영상을 눌렀을 땐 모달처럼 뜨도록」). 가운데 카드(askCard.tsx)와 같은 바탕 위에.
// 그림은 편집기 그림 탭과 같은 확대 · 축소. 동영상은 뽑아 둔 장면들이라 ←→로 넘기고, 재생은 노션에서.
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { call } from "./bridge";
import ZoomImage, { ZoomBar, zoomByKey, type Zoom } from "./editor/ZoomImage";
import { ChevronLeft, ChevronRight, Close, OutLink } from "./icons";
import type { ShotGroup } from "./todos";

/** 첨부 파일 하나를 읽은 주소. 못 열면 `bad` */
export function useShot(id: string, name: string) {
  const [got, setGot] = useState<{ url: string | null; bad: boolean }>({ url: null, bad: false });
  useEffect(() => {
    let made: string | null = null;
    let gone = false;
    call<ArrayBuffer>("todo_shot", { id, name }).then(
      (b) => {
        if (!gone) setGot({ url: (made = URL.createObjectURL(new Blob([b], { type: "image/jpeg" }))), bad: false });
      },
      () => !gone && setGot({ url: null, bad: true }),
    );
    return () => {
      gone = true;
      if (made) URL.revokeObjectURL(made);
    };
  }, [id, name]);
  return got;
}

type Props = {
  id: string;
  groups: ShotGroup[];
  /** 누른 첨부 */
  from: number;
  onTab: (name: string) => void;
  /** 온 곳에서 열기 (동영상 재생) */
  onSource: () => void;
  source: string;
  onClose: () => void;
};

export function ShotView({ id, groups, from, onTab, onSource, source, onClose }: Props) {
  const all = groups.flatMap((g, i) =>
    g.names.map((name, k) => ({
      name,
      video: g.video,
      title: g.video ? `동영상 장면 ${k + 1} / ${g.names.length}` : `그림 ${groups.slice(0, i + 1).filter((x) => !x.video).length}`,
    })),
  );
  const [at, setAt] = useState(() => all.findIndex((x) => x.name === groups[from].names[0]));
  const [zoom, setZoom] = useState<Zoom>(null);
  const [scale, setScale] = useState(0);
  const now = all[at];
  const { url, bad } = useShot(id, now.name);
  const go = (by: 1 | -1) => {
    if (!all[at + by]) return;
    setAt(at + by);
    setZoom(null);
  };
  const box = useRef<HTMLDivElement>(null);
  const onKey = (e: KeyboardEvent) => {
    if (e.isComposing) return;
    if (e.key === "Escape") onClose();
    else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && !e.metaKey && !e.ctrlKey && !e.altKey) go(e.key === "ArrowLeft" ? -1 : 1);
    else {
      const z = zoomByKey(e, zoom, scale || 1);
      if (z === undefined) return;
      setZoom(z);
    }
    e.preventDefault();
  };
  const key = useRef(onKey);
  key.current = onKey;
  useEffect(() => {
    const back = document.activeElement as HTMLElement | null;
    box.current?.focus();
    const down = (e: KeyboardEvent) => key.current(e);
    window.addEventListener("keydown", down);
    return () => {
      window.removeEventListener("keydown", down);
      back?.focus();
    };
  }, []);
  // Tab은 창 안에서만 돈다
  const loop = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Tab") return;
    const can = [...e.currentTarget.querySelectorAll<HTMLElement>("button:not(:disabled)")];
    const i = can.indexOf(document.activeElement as HTMLElement);
    e.preventDefault();
    can[(i + (e.shiftKey ? (i < 0 ? 0 : -1) : 1) + can.length) % can.length]?.focus();
  };
  return createPortal(
    <div className="ask-back" role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="sv" role="dialog" aria-modal="true" aria-label={now.title} tabIndex={-1} ref={box} onKeyDown={loop}>
        <div className="sv-head">
          <b>{now.title}</b>
          <span className="grow" />
          {url && <ZoomBar zoom={zoom} scale={scale} onZoom={setZoom} />}
          {now.video && (
            <button type="button" className="pill" onClick={onSource}>
              <OutLink size={13} />
              {source}에서 재생
            </button>
          )}
          <button type="button" className="pill" onClick={() => onTab(now.name)}>
            탭으로 열기
          </button>
          <button type="button" className="ib" title="닫기 (Esc)" aria-label="닫기" onClick={onClose}>
            <Close size={16} />
          </button>
        </div>
        <div className="sv-body">
          {all.length > 1 && (
            <button type="button" className="ib" title="앞 (←)" aria-label="앞" disabled={at === 0} onClick={() => go(-1)}>
              <ChevronLeft size={20} />
            </button>
          )}
          {bad ? <p className="sv-bad">그림을 열지 못했어요</p> : url ? <ZoomImage url={url} alt={now.title} zoom={zoom} onZoom={setZoom} onScale={setScale} className="sv-pic" /> : <span className="grow" />}
          {all.length > 1 && (
            <button type="button" className="ib" title="다음 (→)" aria-label="다음" disabled={at === all.length - 1} onClick={() => go(1)}>
              <ChevronRight size={20} />
            </button>
          )}
        </div>
      </div>
    </div>,
    document.body,
  );
}
