// 가운데 편집기의 한 칸: CodeMirror 하나에 파일 하나를 보여 준다. 칸을 나누면 칸마다 하나씩 뜬다 (App.tsx가 어느 칸에 어느 파일인지 정한다).
// 연 파일의 글 · 저장 · 다시 읽기는 docs.ts가 쥔다: 칸이 바뀌거나 가려져도 되돌리기 기록과 스크롤이 남는다. 탭 줄과 파일 목록은 App이 그린다.
// 커밋을 가리키는 탭(rev)은 그 커밋에서 바뀐 부분을 읽기만 한다.
// 그림 파일은 그림으로 보여 주고, 마크다운·SVG는 미리보기(통째로 또는 편집기 옆에)를 켤 수 있다.
import { forwardRef, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { EditorState } from "@codemirror/state";
import { EditorView, scrollPastEnd } from "@codemirror/view";
import { Loading } from "../agents";
import { FileTypeIcon } from "../fileIcons";
import { Splitter, useStoredSize } from "../split";
import { Columns, Diff, Eye, Minus, Palette, Plus, Wrap } from "../icons";
import { hint, hit } from "../shortcuts";
import { TileClose, type Grip } from "../tiles";
import type { FileRef, OpenRequest } from "../types";
import { changedChunks, fontSlot, fontTheme, headOf, pastEndSlot, themeSlot, wrapSlot } from "./extensions";
import { useSettings } from "../settings";
import {
  askingFor,
  base,
  bump,
  chooseTheme,
  close,
  conflictOf,
  fileAt,
  handle,
  isOpening,
  look,
  open,
  reload,
  save,
  seat,
  serverOf,
  setAsking,
  setHost,
  setLook,
  setMode as setViewMode,
  showProblems,
  stateOf,
  toggleDiff,
  useFiles,
  watchCursor,
  type Host,
  type TabData,
  type ViewMode,
  type WorkspaceHandle,
} from "./docs";
import { openFind } from "./find";
import { mayHaveServer } from "./languages";
import ImageDiff from "./ImageDiff";
import ZoomImage, { ZoomBar, zoomByKey, type Zoom } from "./ZoomImage";
import Preview, { previewKind, type PreviewHandle } from "./Preview";
import { palette, palettesFor, themeExtension } from "./themes";

export type { WorkspaceHandle } from "./docs";

type Props = Host & {
  /** 이 칸이 보여 주는 파일 탭 */
  file: (FileRef & { key: string }) | null;
  /** 마지막으로 열어 달라고 한 것 (이 칸의 파일이면 그 줄 · 비교로 간다) */
  request: OpenRequest | null;
  /** 화면에 보이는 중 (다른 탭을 보는 동안에도 편집기 하나는 떠 있다) */
  visible: boolean;
  /** 보고 있는 칸: 글에 포커스가 가고, 아래 상태 줄과 창 전체 키가 이 파일 것이 된다 */
  focused: boolean;
  /** 바뀌면 글에 포커스 (칸 머리를 눌렀을 때) */
  focusKey: number;
  /** 칸이 둘 이상이면 경로 줄이 칸 머리도 겸한다 (끌기 · 크게 보기 · 닫기) */
  grip?: Grip;
  appDark: boolean;
  /** 아래 상태 줄에서 편집기 칸이 들어갈 자리 */
  statusSlot: HTMLElement | null;
  /** 마크다운 미리보기에서 같은 저장소의 다른 파일 링크를 눌렀다 */
  onOpenFile: (root: string, path: string) => void;
};

const kb = (n: number) => (n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))}KB` : `${(n / 1024 / 1024).toFixed(1)}MB`);

/** 마지막으로 처리한 요청 (`OpenRequest.n`). 요청은 App에 남아 있으므로 칸이 새로 떠도 다시 가지 않게 */
let handled = 0;

/** 대화창에서 `파일:줄`을 눌러 열었다: 그 줄 처음에 커서를 두고 가운데에 보인다.
 *  ⇧⌘F 찾은 곳이면(`col`·`len`) 그 글자를 골라 둔다 (그사이 줄이 바뀌었으면 줄 끝까지만).
 *  막 바꿔 끼운 화면은 줄 높이를 아직 못 재서 굴리기는 다음 그림에서 한다 */
function goLine(v: EditorView, to: FileRef) {
  if (!to.line) return;
  const { doc } = v.state;
  const line = doc.line(Math.min(Math.max(1, to.line), doc.lines));
  const from = Math.min(line.to, line.from + (to.col ?? 0));
  const end = Math.min(line.to, from + (to.len ?? 0));
  v.dispatch({ selection: { anchor: from, head: end } });
  if (to.focus) v.focus();
  window.requestAnimationFrame(() => v.dispatch({ effects: EditorView.scrollIntoView(from, { y: "center" }) }));
}

// ── 상태 줄의 커서 위치: 글자를 칠 때마다 이것만 다시 그린다 ──

function Cursor({ t }: { t: TabData }) {
  const [text, setText] = useState("");
  useEffect(
    () =>
      watchCursor(t, (s) => {
        const head = s.selection.main.head;
        const line = s.doc.lineAt(head);
        const picked = s.selection.ranges.length > 1 ? ` · 커서 ${s.selection.ranges.length}개` : "";
        setText(`줄 ${line.number}, 칸 ${head - line.from + 1}${picked}`);
      }),
    [t],
  );
  return <span>{text}</span>;
}

export default forwardRef<WorkspaceHandle, Props>(function Workspace(props, ref) {
  const { file, request, visible, focused, focusKey, grip, appDark, statusSlot } = props;
  useFiles();
  setHost(props);
  useImperativeHandle(ref, () => handle, []);
  const section = useRef<HTMLElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const preview = useRef<PreviewHandle>(null);
  const body = useRef<HTMLDivElement>(null);
  /** 나란히 볼 때 미리보기 칸의 너비 (편집기 영역의 몇 %) */
  const previewW = useStoredSize("ggl.previewPercent", 50, 20, 80);
  /** 설정 › 편집기 › 끝 줄 아래로 더 스크롤 */
  const { scrollPastEnd: pastEnd } = useSettings();
  const pal = palette(appDark ? look.dark : look.light, appDark);
  const { font, wrap } = look;

  const t = file ? fileAt(file.key) : undefined;
  const kind = t && !t.image ? previewKind(t.path) : null;
  const mode: ViewMode = kind ? t!.mode : "code";
  /** 글이 보이는 보기 (그림과 미리보기만 볼 때는 편집기를 숨긴다) */
  const code = !!t && !t.image && mode !== "preview";

  // ── 편집기 하나를 만들어 두고 파일을 바꿀 때 상태만 갈아 끼운다 ──
  // 만들기부터 부수기까지 적힌 차례가 중요하다. 리액트는 한 번에 바뀌는 모든 칸의 정리를 (적힌 차례대로) 먼저 다 하고 나서 새로 시작하므로,
  // 파일이 다른 칸으로 옮겨 가면 떠나는 편집기가 글과 스크롤을 남긴 뒤에 새 편집기가 그것을 받는다.
  useLayoutEffect(() => {
    view.current = new EditorView({ parent: box.current! });
  }, []);
  // JSX의 hidden이면 아래에서 스크롤을 남기기도 전에 숨겨진다 (숨은 칸의 스크롤은 0으로 읽힌다)
  useLayoutEffect(() => {
    box.current!.hidden = !code;
  }, [code]);
  const dress = () =>
    view.current!.dispatch({
      effects: [
        themeSlot.reconfigure(themeExtension(pal)),
        fontSlot.reconfigure(fontTheme(font)),
        wrapSlot.reconfigure(wrap ? EditorView.lineWrapping : []),
        pastEndSlot.reconfigure(pastEnd ? scrollPastEnd() : []),
      ],
    });
  useLayoutEffect(() => {
    const v = view.current!;
    v.setState(t?.state ?? EditorState.create());
    if (!t) return;
    dress();
    showProblems(t, v);
    const leave = seat(t, v);
    if (import.meta.env.DEV) {
      const q = new URLSearchParams(location.search);
      // 개발 빌드에서만: 미리보기 주소 `sel=<줄>`이면 그 줄 대부분을 골라 둔다 (선택이 보이는지 확인용)
      const sel = Number(q.get("sel"));
      if (sel && sel <= v.state.doc.lines) {
        const line = v.state.doc.line(sel);
        v.dispatch({ selection: { anchor: line.from + 2, head: line.to - 1 } });
      }
      // 개발 빌드에서만: 미리보기 주소 `find=<글>`이면 찾기 상자를 열어 둔다 (`find=<글>|<바꿀 글>`이면 바꾸기 줄까지)
      const find = q.get("find");
      if (find) window.setTimeout(() => openFind(v, ...(find.split("|") as [string, string?])), 100);
    }
    return leave;
  }, [t]);
  // 보던 자리: 떠날 때 남기고 돌아오면 그리로 (편집기는 파일을 바꿔 끼워도 스크롤을 그대로 둔다: 앞 파일의 자리가 남는다)
  const shown = code && visible;
  useLayoutEffect(() => {
    if (!t || !shown) return;
    const v = view.current!;
    if (t.scroll) {
      v.dispatch({ effects: t.scroll });
      // 다음 그림에서 줄 높이를 잰 뒤에 간다. 그 전에 떠나면 남겨 둔 자리가 그대로 있어야 한다
      v.requestMeasure({ read: () => void (t.scroll = undefined) });
    } else v.scrollDOM.scrollTo(0, 0);
    return () => {
      t.scroll ??= v.scrollSnapshot();
    };
  }, [t, shown]);
  useLayoutEffect(dress, [pal, font, wrap, pastEnd]);
  useLayoutEffect(() => () => view.current!.destroy(), []);

  // 아직 안 읽은 파일이면 읽는다 (여러 칸 탭을 열거나 새 판으로 다시 켜면 파일 칸이 한꺼번에 뜬다).
  // 이 파일을 열어 달라는 요청이면 그 줄 · 비교로
  useEffect(() => {
    if (!file) return;
    const asked = request?.key === file.key && request.n > handled ? request : null;
    if (asked) handled = asked.n;
    if (!t) {
      if (asked || !isOpening(file.key)) void open(file.key, asked ?? file);
    } else if (asked) {
      if (asked.diff && !t.diff) toggleDiff(t);
      goLine(view.current!, asked);
    }
  }, [file?.key, request?.n]);
  useEffect(() => {
    if (!t?.jump) return;
    goLine(view.current!, t.jump);
    t.jump = undefined;
  }, [t]);

  // 보는 칸이 되면 글에 포커스. 이 칸 안의 다른 곳(찾기 상자 …)을 눌러서 왔으면 그대로 둔다
  useEffect(() => {
    if (!focused || !t) return;
    // 개발 빌드에서만: 화면 밖 WebKit 시험이 선택을 바꿔 볼 수 있게
    if (import.meta.env.DEV) (window as unknown as { __gglEditor: EditorView }).__gglEditor = view.current!;
    const next = window.requestAnimationFrame(() => {
      view.current?.requestMeasure();
      if (code && !section.current?.contains(document.activeElement)) view.current?.focus();
    });
    return () => window.cancelAnimationFrame(next);
  }, [focused, t, focusKey, request?.n]);

  /** 미리보기 켜고 끄기 */
  const setMode = (want: ViewMode) => {
    if (!t) return;
    setViewMode(t, want);
    window.requestAnimationFrame(() => {
      view.current?.requestMeasure();
      if (t.mode !== "preview") view.current?.focus();
    });
  };

  const [picScale, setPicScale] = useState(0);
  const zoomTab = (t: TabData, z: Zoom) => {
    t.zoom = z;
    bump();
  };
  // 편집기에 포커스가 없을 때도 듣는 키라 창에서 듣는다 (보고 있는 칸만):
  // - ⇧⌘V(설정 → 단축키의 마크다운 미리보기): 미리보기 켜고 끄기
  // - 그림 탭·SVG 미리보기만 볼 때 배율 (⌘= ⌘- ⌘0). SVG를 나란히 볼 때는 편집기의 글자 크기 ⌘= ⌘-가 그대로고 배율은 단추·휠로
  const onKey = useRef<(e: KeyboardEvent) => void>(() => {});
  onKey.current = (e) => {
    if (!t) return;
    if (kind && hit(e, "preview")) {
      e.preventDefault();
      return setMode("preview");
    }
    if (!(t.image || (kind === "svg" && mode === "preview")) || e.defaultPrevented) return;
    const z = zoomByKey(e, t.zoom ?? null, picScale);
    if (z === undefined) return;
    e.preventDefault();
    zoomTab(t, z);
  };
  useEffect(() => {
    if (!focused) return;
    const key = (e: KeyboardEvent) => onKey.current(e);
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [focused]);

  // 나란히 볼 때 미리보기가 편집기 스크롤을 따라간다
  useEffect(() => {
    const v = view.current;
    if (mode !== "split" || kind !== "markdown" || !v) return;
    const follow = () => {
      const top = v.scrollDOM.scrollTop;
      const block = v.lineBlockAtHeight(top);
      const line = v.state.doc.lineAt(block.from).number - 1 + Math.max(0, Math.min(1, (top - block.top) / Math.max(1, block.height)));
      preview.current?.syncTo(line, top > 0 && top + v.scrollDOM.clientHeight >= v.scrollDOM.scrollHeight - 2);
    };
    v.scrollDOM.addEventListener("scroll", follow, { passive: true });
    follow();
    return () => v.scrollDOM.removeEventListener("scroll", follow);
  }, [mode, kind, t, t?.text]);

  const chunks = t ? changedChunks(stateOf(t)) : 0;
  const errors = t?.problems.filter((p) => p.severity === 1).length ?? 0;
  const warnings = t?.problems.filter((p) => p.severity === 2).length ?? 0;
  const server = t && serverOf(t);
  const mem = server?.status ? ` · ${server.status.mem_mb}MB` : "";
  const helper = !t || !server
    ? ""
    : t.image
      ? [t.image.size && `${t.image.size[0]}×${t.image.size[1]}`, kb(t.image.bytes)].filter(Boolean).join(" · ")
      : t.rev
        ? "커밋 보기 · 읽기만"
        : !mayHaveServer(t.path)
          ? "자동완성: 문서 안 단어"
          : server.on
            ? server.status?.busy
              ? `${t.lang} 도우미 프로젝트 읽는 중…${mem}`
              : `${t.lang} 도우미 켜짐${mem} · 10분 쉬면 꺼져요`
            : server.none
              ? "도우미 없음 · 문서 안 단어로 자동완성"
              : `${t.lang} 도우미 켜는 중…`;

  const vars = {
    "--ed-bg": pal.bg,
    "--ed-chrome": pal.chrome,
    "--ed-fg": pal.fg,
    "--ed-muted": pal.gutter,
    "--ed-line": pal.line,
    "--ed-accent": pal.cursor,
    "--ed-sel": pal.selection,
  } as React.CSSProperties;

  const status = focused && t && statusSlot
    ? createPortal(
        <>
          <span>{t.lang}</span>
          <span className={server?.on ? "ok" : ""}>{helper}</span>
          {(errors > 0 || warnings > 0) && (
            <span className="probs">
              {errors > 0 && <b className="e">오류 {errors}</b>}
              {warnings > 0 && <b className="w">경고 {warnings}</b>}
            </span>
          )}
          {!t.image && <Cursor t={t} />}
          {!t.image && <span>{t.state.lineBreak === "\r\n" ? "CRLF" : "LF"}</span>}
          <label className="sb-theme" title={`편집기 테마 (앱이 ${appDark ? "어둡게라 어두운" : "밝게라 밝은"} 테마만)`}>
            <Palette size={13} />
            <select value={pal.id} onChange={(e) => chooseTheme(e.target.value, true)} aria-label="편집기 테마">
              {palettesFor(appDark).map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </label>
          <span className="sb-font">
            <button type="button" onClick={() => setLook({ font: font - 1 })} title="글자 작게 (⌘-)" aria-label="글자 작게">
              <Minus size={12} />
            </button>
            {font}
            <button type="button" onClick={() => setLook({ font: font + 1 })} title="글자 크게 (⌘=)" aria-label="글자 크게">
              <Plus size={12} />
            </button>
          </span>
        </>,
        statusSlot,
      )
    : null;

  // 칸 머리를 겸하면 읽는 동안에도 어느 파일인지 보인다
  const named = t ?? (grip && file);
  const crumbs = named ? [base(named.root), ...named.path.split("/")] : [];

  return (
    <section className={`editor${pal.dark ? " ed-dark" : ""}`} style={vars} aria-label="편집기" ref={section}>
      {named && (
        <div className={`ed-bar${grip ? " tile-head" : ""}`} onMouseDown={grip?.onMouseDown} onDoubleClick={grip?.onDoubleClick}>
          <div className="ed-crumbs">
            {crumbs.map((c, i) => (
              <span key={i}>
                {i === crumbs.length - 1 && <FileTypeIcon path={named.path} size={14} />}
                {c}
              </span>
            ))}
            {named.rev && <em>커밋 {named.rev.slice(0, 7)} · 읽기만</em>}
            {t && !t.rev && !t.image && t.readonly && <em>읽기만</em>}
          </div>
          {kind && (
            <>
              <button
                type="button"
                className={`ed-btn${mode === "split" ? " on" : ""}`}
                onClick={() => setMode("split")}
                title={mode === "split" ? "미리보기 닫기" : "옆에 미리보기"}
                aria-label="옆에 미리보기"
                aria-pressed={mode === "split"}
              >
                <Columns size={15} />
              </button>
              <button
                type="button"
                className={`ed-btn${mode === "preview" ? " on" : ""}`}
                onClick={() => setMode("preview")}
                title={`${mode === "preview" ? "글로 보기" : "미리보기"}${hint("preview")}`}
                aria-label="미리보기"
                aria-pressed={mode === "preview"}
              >
                <Eye size={15} />
              </button>
            </>
          )}
          {t && (t.image || (kind === "svg" && mode !== "code")) && (
            <ZoomBar zoom={t.zoom ?? null} scale={picScale} onZoom={(z) => zoomTab(t, z)} />
          )}
          {t?.image && t.picDiff && (
            <button
              type="button"
              className={`ed-btn${t.diff ? " on" : ""}`}
              onClick={() => toggleDiff(t)}
              title={t.diff ? "그림만 보기" : t.rev ? "이 커밋 전과 나란히 비교" : "HEAD(마지막 커밋)와 나란히 비교"}
              aria-label="그림 비교"
              aria-pressed={t.diff}
            >
              <Diff size={15} />
            </button>
          )}
          {t && code && headOf(stateOf(t)) && (chunks > 0 || t.diff) && (
            <button
              type="button"
              className={`ed-btn${t.diff ? " on" : ""}`}
              onClick={() => toggleDiff(t)}
              title={t.diff ? "바뀐 부분 접기" : "바뀐 부분 펼치기 (지운 줄까지 보기)"}
              aria-label="바뀐 부분 펼치기"
              aria-pressed={t.diff}
            >
              <Diff size={15} />
              {chunks > 0 && <b>{chunks}</b>}
            </button>
          )}
          {code && (
            <button
              type="button"
              className={`ed-btn${wrap ? " on" : ""}`}
              onClick={() => setLook({ wrap: !wrap })}
              title="긴 줄 접기 (⌥Z)"
              aria-label="긴 줄 접기"
              aria-pressed={wrap}
            >
              <Wrap size={15} />
            </button>
          )}
          {grip && <TileClose onClose={grip.close} />}
        </div>
      )}

      {t && conflictOf(t.key) && (
        <div className="ed-banner" role="alert">
          디스크의 이 파일이 바뀌었어요. 에이전트가 고쳤을 수 있어요.
          <button type="button" onClick={() => reload(t, true)}>
            디스크 내용 불러오기
          </button>
          <button type="button" onClick={() => save(t, true)}>
            내 것으로 덮어쓰기
          </button>
        </div>
      )}
      {t && askingFor() === t.key && (
        <div className="ed-banner" role="alert">
          {base(t.path)}에 저장하지 않은 수정이 있어요.
          <button
            type="button"
            onClick={async () => {
              await save(t);
              close(t.key);
            }}
          >
            저장하고 닫기
          </button>
          <button type="button" onClick={() => close(t.key, true)}>
            버리고 닫기
          </button>
          <button type="button" onClick={() => setAsking(null)}>
            그만두기
          </button>
        </div>
      )}

      {!t && file && (
        <div className="ed-loading">
          <Loading text="파일을 여는 중…" />
        </div>
      )}
      <div className={`ed-body ${mode}`} ref={body} style={{ "--preview-w": `${previewW.size ?? 50}%` } as React.CSSProperties}>
        <div className="ed-view" ref={box} />
        {t?.image && t.diff && t.picDiff && (
          <ImageDiff
            key={t.key}
            root={t.root}
            {...t.picDiff}
            version={t.picVer}
            zoom={t.zoom ?? null}
            onZoom={(z) => zoomTab(t, z)}
            onScale={setPicScale}
          />
        )}
        {t?.image && !(t.diff && t.picDiff) && (
          <ZoomImage
            key={t.key}
            className="ed-image"
            url={t.image.url}
            alt={base(t.path)}
            zoom={t.zoom ?? null}
            onZoom={(z) => zoomTab(t, z)}
            onScale={setPicScale}
            onNatural={(w, h) => {
              if (t.image && !t.image.size) {
                t.image.size = [w, h];
                bump();
              }
            }}
          />
        )}
        {t && kind && mode === "split" && (
          <Splitter
            dir="x"
            reverse
            label="미리보기 칸 너비"
            get={() => previewW.size ?? 50}
            per={() => (body.current?.clientWidth ?? 1000) / 100}
            onSize={previewW.set}
            onDone={previewW.commit}
            onReset={previewW.reset}
          />
        )}
        {t && kind && mode !== "code" && (
          <Preview
            ref={preview}
            kind={kind}
            text={t.text}
            root={t.root}
            path={t.path}
            pal={pal}
            onOpen={(path) => props.onOpenFile(t.root, path)}
            onError={props.onNotice}
            zoom={t.zoom ?? null}
            onZoom={(z) => zoomTab(t, z)}
            onScale={setPicScale}
          />
        )}
      </div>
      {status}
    </section>
  );
});
