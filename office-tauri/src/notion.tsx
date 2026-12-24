// 설정 → 할 일 → 노션 (2026-12-23): 로그인된 크롬 화면을 읽어 나에게 맡겨진 업무를 할 일로 (notion.rs).
// 화면은 캔버스 「노션 설정 (12-23)」의 시안 2 「이어진 그림」: Claude · 크롬 · 노션 · 할 일이 선으로 이어지고,
// 아직 안 이어진 자리 바로 밑에 거기서 할 일 하나만 나온다 (주황 + = 할 차례, 빨강 × = 막힘). 다 이어지면 그 자리에 고르는 칸들.
// 표와 칸반을 여럿 이을 수 있다 (12-24 「task 뿐 아니라 칸반보드도 설정할 수 있으면」). 붙여 넣은 링크의 보기가 칸반이면 칸반으로 읽는다.
import { useEffect, useState } from "react";
import { Loading } from "./agents";
import { ClaudeMark, NotionMark } from "./brandIcons";
import { call } from "./bridge";
import { BoardIcon, ChromeIcon, OutLink, Plus, Spinner, TableIcon } from "./icons";
import { LinkGuide, StoreGuide } from "./notionGuide";
import { Chain, Field, Moments, plain, spot, TODO_END, TODO_NODE, Way, type Item, type Wire } from "./todoParts";
import type { Pick, Table } from "./todos";

type Key = "claude" | "chrome" | "extension" | "login" | "table";
type Line = { key: Key; ok: boolean | null; say: string | null };
/** `tables`와 `picks`는 같은 차례 */
export type Link = { checks: Line[]; at: number | null; tables: Table[]; picks: Pick[] };
/** 지금 할 일: 막힌 준비 하나, 표 잇기, 내 이름 고르기 */
type Step = Key | "link" | "who";

const WORDS = "notion 노션 칸반 보드 할 일 업무 연결 연동 준비 점검 크롬 chrome 확장 로그인 claude 표 링크 주소";
/** 그 할 일이 어느 선의 일인가 (0 = Claude · 크롬, 1 = 크롬 · 노션, 2 = 노션 · 할 일) */
const WIRE: Record<Step, number> = { claude: 0, chrome: 0, extension: 0, login: 1, table: 1, link: 1, who: 2 };
const NODES: Parameters<typeof Chain>[0]["nodes"] = [["Claude", <ClaudeMark size={24} />], ["크롬", <ChromeIcon size={25} />], ["노션", <NotionMark size={24} />], TODO_NODE];
const fix = (key: Key) => void call("notion_fix", { key }).catch(() => {});

/** 노션의 줄들. `on` = 보인다 (볼 때만 준비를 확인한다) */
export function useNotionItems(on: boolean, onTodo: () => void): Item[] {
  const [l, setL] = useState<Link | null>(null);
  const [checking, setChecking] = useState(false);
  const [reading, setReading] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [url, setUrl] = useState("");
  /** 이은 표가 있는데 하나 더 잇는 중 */
  const [more, setMore] = useState(false);
  useEffect(() => {
    if (!on) return;
    const read = () => void call<Link>("notion_get").then(setL, (e) => setNote(plain(e)));
    read();
    // 단추로 크롬에 다녀오면 바로 다시 본다
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [on]);
  if (!l) return [{ key: "nt-wait", title: "노션 잇기", words: WORDS, head: null, below: note ?? <Loading text="" /> }];

  const check = () => {
    setChecking(true);
    setNote(null);
    call<Link>("notion_check").then(setL, (e) => setNote(plain(e))).finally(() => setChecking(false));
  };
  const connect = () => {
    setReading(true);
    setNote(null);
    call<Link>("notion_table", { url })
      .then((n) => (setL(n), setUrl(""), setMore(false)), (e) => (setNote(plain(e)), void call<Link>("notion_get").then(setL, () => {})))
      .finally(() => setReading(false));
  };
  const save = (pick: Pick) => (p: Partial<Pick>, reguess = false) => {
    const next = { ...pick, ...p };
    next.on = !!next.who;
    const put = (x: Pick) => setL((o) => o && { ...o, picks: o.picks.map((y) => (y.id === x.id ? x : y)) });
    put(next);
    call<Pick>("todo_pick", { pick: next, reguess }).then(put, (e) => setNote(plain(e)));
  };
  const forget = (id: string) => void call<Link>("notion_forget", { id }).then((n) => (setL(n), setNote(null)), (e) => setNote(plain(e)));

  const linking = !l.tables.length || more;
  // 방금 넣은 링크를 못 읽은 것은 링크 칸에서 바로 고친다 (까닭은 note)
  const bad = l.checks.find((c) => c.ok === false && !(c.key === "table" && linking));
  /** 내 이름을 아직 안 고른 표 */
  const nameless = l.picks.findIndex((p) => !p.who);
  const step: Step | null = bad?.key ?? (linking ? "link" : nameless < 0 ? null : "who");
  const busy = reading ? 1 : checking ? (l.checks.slice(0, 3).every((c) => c.ok) ? 1 : 0) : null;
  const at = busy ?? (step ? WIRE[step] : 3);
  const wires = [0, 1, 2].map((i): Wire => (i < at ? "ok" : i > at ? "off" : busy !== null ? "wait" : bad ? "cut" : "add"));
  const many = l.tables.length > 1;

  return [
    {
      key: "nt-link",
      title: "노션 잇기",
      words: WORDS,
      head: null,
      below: (
        <div className="nt">
          <Chain nodes={NODES} wires={wires} at={l.at} busy={busy !== null} onCheck={check} />
          {(step || reading) && (
            <div className={`nt-fix${bad && busy === null ? " cut" : ""}`} style={spot(4, at)}>
              {busy !== null ? (
                <p className="nt-wait" role="status">
                  <Spinner size={18} /> {reading ? "노션을 읽고 있어요" : "크롬에서 확인하고 있어요"}
                </p>
              ) : bad ? (
                <Stuck line={bad} onCheck={check} />
              ) : step === "link" ? (
                <>
                  <h3>
                    어느 표나 칸반을 이을까요?
                    <span className="grow" />
                    {more && (
                      <button type="button" className="set-btn" onClick={() => (setMore(false), setNote(null))}>
                        취소
                      </button>
                    )}
                    <button type="button" className="set-btn" onClick={() => fix("table")}>
                      노션 열기 <OutLink size={13} />
                    </button>
                  </h3>
                  <div className="nt-pic">
                    <LinkGuide />
                  </div>
                  <form onSubmit={(e) => (e.preventDefault(), connect())}>
                    <input className="set-input" value={url} placeholder="복사한 링크 붙여 넣기" aria-label="업무 표나 칸반의 링크" spellCheck={false} onChange={(e) => setUrl(e.target.value)} />
                    <button type="submit" className="set-btn go" disabled={!url.trim()}>
                      잇기
                    </button>
                  </form>
                </>
              ) : (
                <People table={l.tables[nameless]} many={many} onPick={(who) => save(l.picks[nameless])({ who })} />
              )}
              {note && busy === null && <p className="nt-say">{note}</p>}
            </div>
          )}
          {!step && !reading && note && <p className="nt-say">{note}</p>}
        </div>
      ),
    },
    ...(more
      ? []
      : l.tables.flatMap((table, i): Item[] => {
          const pick = l.picks[i];
          const Kind = table.board ? BoardIcon : TableIcon;
          const kind = table.board ? "칸반" : "표";
          return [
            {
              key: `nt-in:${table.id}`,
              title: `노션 ${table.name}`,
              words: `${WORDS} 내 이름 담당자 마감일 연결 끊기`,
              head: (
                <Way
                  from={
                    <>
                      <NotionMark size={18} /> {table.name}
                      <span className="nt-kind" title={kind} aria-label={kind}>
                        <Kind size={15} />
                      </span>
                    </>
                  }
                  to={TODO_END}
                />
              ),
              node: (
                <>
                  <button type="button" className="set-btn" onClick={() => forget(table.id)}>
                    연결 끊기
                  </button>
                  {i === 0 && pick.who && (
                    <button type="button" className="set-btn go" onClick={onTodo}>
                      할 일 열기
                    </button>
                  )}
                </>
              ),
              below: pick.who ? (
                <div className="nt-fields">
                  <Field label="내 이름" value={pick.who} options={table.people} onChange={(v) => save(pick)({ who: v })} />
                  <Field label="마감일" value={pick.due} options={table.dates} none="없음" onChange={(v) => save(pick)({ due: v || null })} />
                </div>
              ) : undefined,
            },
            ...(table.states.length && pick.who
              ? [
                  {
                    key: `nt-out:${table.id}`,
                    title: "할 일에서 노션 상태로",
                    words: `${WORDS} 상태 작업 중 완료 개발계`,
                    head: (
                      <Way
                        from={TODO_END}
                        to={
                          <>
                            <NotionMark size={18} /> {many ? `${table.name} 상태` : "노션 상태"}
                          </>
                        }
                      />
                    ),
                    below: <Moments props={table.states} pick={pick} save={save(pick)} />,
                  },
                ]
              : []),
          ];
        })),
    ...(l.tables.length && !more
      ? [
          {
            key: "nt-more",
            title: "표나 칸반 더 잇기",
            words: WORDS,
            node: (
              <button type="button" className="set-btn" onClick={() => (setMore(true), setNote(null))}>
                <Plus size={13} /> 잇기
              </button>
            ),
          },
        ]
      : []),
  ];
}

/** 막힌 자리: 무엇이 안 됐는지와 고치는 단추. 크롬에 다녀오면 저절로 다시 보는 것(설치 · 켜기) 말고는 「다시 확인」도 */
function Stuck({ line, onCheck }: { line: Line; onCheck: () => void }) {
  const install = !!line.say?.includes("설치");
  const store = line.key === "extension" && install;
  const label = install ? "설치하러 가기" : { claude: "열기", chrome: "크롬 켜기", extension: "확장 열기", login: "노션 열기", table: "노션 열기" }[line.key];
  return (
    <>
      <h3>
        {store ? "크롬에 Claude 확장이 없어요" : line.say}
        <span className="grow" />
        {!install && line.key !== "chrome" && (
          <button type="button" className="set-btn" onClick={onCheck}>
            다시 확인
          </button>
        )}
        <button type="button" className="set-btn go" onClick={() => fix(line.key)}>
          {label} {line.key !== "chrome" || install ? <OutLink size={13} /> : null}
        </button>
      </h3>
      {store && (
        <div className="nt-pic">
          <StoreGuide />
        </div>
      )}
    </>
  );
}

function People({ table, many, onPick }: { table: Table; many: boolean; onPick: (who: string) => void }) {
  return (
    <>
      <h3>{many ? `「${table.name}」에서 ` : ""}누구 업무를 가져올까요?</h3>
      <div className="nt-people">
        {table.people.map((n, i) => (
          <button key={n} type="button" onClick={() => onPick(n)}>
            <span className="nt-face" style={{ background: `var(--team-${i % 6})` }} aria-hidden="true">
              {[...n][0]}
            </span>
            <span className="nt-name">{n}</span>
          </button>
        ))}
      </div>
    </>
  );
}
