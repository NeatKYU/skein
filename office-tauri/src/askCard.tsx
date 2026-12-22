// 화면 가운데에 카드로 묻는 창 (2026-12-22 캔버스 「Skein 시안 모음」 › 모달의 A · 가운데 카드): 에이전트 종료 · 프로젝트 빼기 · 태그 만들기.
// 위에서부터 동그란 그림 · 이름 · 한 줄 · (칸) · 큰 단추. 단추는 하려는 일이 먼저, 「취소」가 마지막.
import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";

export function AskCard(props: {
  icon: React.ReactNode;
  title: string;
  /** 이름 아래 한 줄 */
  sub?: string;
  /** 한 줄로 자르고 전체는 마우스를 올리면 (커밋 제목처럼 긴 것) */
  subTitle?: string;
  /** 메뉴에서 연 카드면 그 메뉴의 칸 (`useMenuBox`의 `box`): 카드 안을 눌러도 메뉴 바깥을 누른 것으로 보고 닫지 않게 */
  box?: React.Ref<HTMLDivElement>;
  onClose: () => void;
  children: React.ReactNode;
}) {
  const close = useRef(props.onClose);
  close.current = props.onClose;
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.isComposing) return;
      e.preventDefault();
      close.current();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  // Tab은 카드 안에서만 돈다 (뒤 화면은 가려져 있다)
  const loop = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Tab") return;
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>("button:not(:disabled), input")];
    const to = e.shiftKey ? all[all.length - 1] : all[0];
    if (document.activeElement !== (e.shiftKey ? all[0] : all[all.length - 1])) return;
    e.preventDefault();
    to?.focus();
  };
  // body에 그린다: 목록 줄 안에서 열려도 도크 카드에 잘리지 않게. React 이벤트는 그래도 그 줄로 올라가서(끌기 · 오른쪽 클릭 메뉴) 여기서 멈춘다
  return createPortal(
    <div
      className="ask-back"
      role="presentation"
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget) props.onClose();
      }}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => {
        e.stopPropagation();
        e.preventDefault();
      }}
    >
      <div className="ask" role="dialog" aria-modal="true" aria-label={props.title} ref={props.box} onKeyDown={loop}>
        {props.icon}
        <h2>{props.title}</h2>
        {props.sub && (
          <p className={props.subTitle ? "cut" : undefined} title={props.subTitle}>
            {props.sub}
          </p>
        )}
        {props.children}
      </div>
    </div>,
    document.body,
  );
}
