// 할 일 탭 (2026-12-23 「노션에 task를 만들어서 하는중인데 연동해두면 내 업무가 여기에 todo로 나와서 바로 실행」).
// 왼쪽은 한 줄짜리 목록, 오른쪽은 고른 업무와 실행 (같은 날 「보기 편하게」 시안 셋 가운데 「1로 해줘」).
// 오른쪽에는 업무에 적힌 원문을 그대로 (「ai 가 정리보단 원문을 보여주는게 낫겠다」). AI 정리는 단추를 누를 때만, 원문 위에.
// 같은 마감은 머리에 한 번만, 우선순위는 위아래 화살표로. 누르면 NEW가 없어진다.
// 노션 · GitHub · Jira의 일이 한 목록에 (12-24). 둘 이상을 이었을 때만 줄 앞에 온 곳의 마크가 붙는다.
// 상태 이름은 온 곳의 것 그대로. 완료는 사람이 체크할 때만 (운영은 사용자가 직접 올린다).
import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { ago, inBackground, Loading, RowMark } from "./agents";
import { GithubMark, JiraMark, NotionMark } from "./brandIcons";
import { call } from "./bridge";
import { Check, Gear, Message, OutLink, Spinner } from "./icons";
import { ShotView, useShot } from "./shotView";
import { Splitter, useStoredSize } from "./split";
import { blocks, commonDue, dday, daysLeft, groupTodos, runAgent, shotGroups, sourceOf, SOURCE_NAME, type Raw, type Source, type Todo, type TodoList } from "./todos";
import type { Agent } from "./types";

type Props = {
  list: TodoList;
  onList: (l: TodoList) => void;
  agents: Agent[];
  roots: string[];
  /** 그 저장소에서 새 Claude를 띄우고 업무를 입력칸에 붙인다 */
  onRun: (t: Todo, root: string) => Promise<void>;
  /** 맡긴 에이전트로 (닫혔으면 그 대화를 다시 띄워서) */
  onTalk: (t: Todo) => void;
  /** 첨부 그림을 편집기 탭으로 (절대 경로) */
  onFile: (abs: string) => void;
  /** 설정 → 할 일 (그 도구의 칸으로) */
  onSettings: (source?: Source) => void;
  say: (text: string) => void;
};
type Act = (cmd: string, args: Record<string, unknown>) => Promise<void>;

const base = (p: string) => p.split("/").pop() ?? p;
const FROM = { body: "본문", comment: "댓글", image: "그림", video: "동영상" };
const plain = (e: unknown) => String(e).replace(/^Error: /, "");
const dayName = (due: string) => `${Number(due.slice(5, 7))}월 ${Number(due.slice(8, 10))}일`;
const MARKS = { notion: NotionMark, github: GithubMark, jira: JiraMark };
/** 리뷰를 부탁받은 PR (맡아서 고치는 일이 아니다) */
const isReview = (t: Todo) => t.list === "github:reviews";
/** 고른 업무. 다른 탭에 갔다 와도 그대로 */
let lastPick: string | null = null;

export function TodoView(p: Props) {
  const [at, setAt] = useState(lastPick);
  /** 날짜가 바뀌면 D-day도 바뀐다 */
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = window.setInterval(() => setNow(new Date()), 60_000);
    return () => window.clearInterval(t);
  }, []);
  const width = useStoredSize("ggl.todoWidth", 366, 220, 620);
  const g = useMemo(() => groupTodos(p.list.todos, now), [p.list.todos, now]);
  const due = useMemo(() => commonDue(p.list.todos), [p.list.todos]);
  const all = [...g.doing, ...g.todo, ...g.done];
  const on = all.find((t) => t.id === at) ?? all[0];
  const act: Act = (cmd, args) =>
    call<TodoList>(cmd, args).then(p.onList, (e) => {
      p.say(plain(e));
    });
  const pick = (t: Todo) => {
    lastPick = t.id;
    setAt(t.id);
    // NEW가 없어지고, 원문이 없거나 바뀌었으면 읽는다
    void act("todo_open", { id: t.id });
  };
  const group = (kind: "doing" | "todo" | "done", name: string, list: Todo[]) =>
    list.length > 0 && (
      <section>
        <h3 className="td-h">
          <PhaseMark kind={kind} />
          {name} <span className="count">{list.length}</span>
        </h3>
        {list.map((t) => (
          <Row key={t.id} t={t} mark={many} now={now} due={due} on={t === on} onPick={() => pick(t)} act={act} p={p} />
        ))}
      </section>
    );
  const many = new Set(p.list.lists.map((l) => sourceOf(l.id))).size > 1;
  return (
    <div className="lg">
      <div className="lg-head">
        <b>할 일</b>
        {due && (
          <span className="muted">
            {dayName(due)}까지 <Due due={due} now={now} />
          </span>
        )}
        <span className="grow" />
        <button type="button" className="pill" title={p.list.syncedAt ? `${ago(p.list.syncedAt)}에 불러왔어요` : undefined} disabled={p.list.syncing} onClick={() => void call("todo_sync")}>
          {p.list.syncing ? <Loading text="불러오는 중…" /> : "불러오기"}
        </button>
        <button type="button" className="ib" title="할 일 설정" aria-label="할 일 설정" onClick={() => p.onSettings()}>
          <Gear size={16} />
        </button>
      </div>
      {p.list.problems.map(({ source, say }) => {
        const setup = /로그인|확장|크롬을|이어 주세요/.test(say);
        return (
          <div key={source} className="notice td-problem">
            <span className="grow">{say}</span>
            <button type="button" className="pill" onClick={() => (setup ? p.onSettings(source) : void call("todo_sync"))}>
              {setup ? "설정 열기" : "다시 확인"}
            </button>
          </div>
        );
      })}
      {on ? (
        <div className="td">
          <nav className="td-list" aria-label="할 일 목록" style={{ width: width.size ?? 366 }} onKeyDown={walk}>
            {group("doing", "하는 중", g.doing)}
            {group("todo", "할 일", g.todo)}
            {group("done", "오늘 끝낸 일", g.done)}
          </nav>
          <Splitter dir="x" label="할 일 목록 너비" get={() => width.size ?? 366} onSize={width.set} onDone={width.commit} onReset={width.reset} />
          <Detail key={on.id} t={on} now={now} due={due} act={act} p={p} />
        </div>
      ) : p.list.syncing ? (
        <div className="loading-block">
          <Loading text="불러오는 중…" />
        </div>
      ) : (
        !p.list.problems.length && p.list.syncedAt && <p className="set-empty td-empty">나에게 맡겨진 일이 없어요</p>
      )}
    </div>
  );
}

/** ↑↓로 줄을 옮겨 다닌다 (고르는 것은 Enter) */
function walk(e: React.KeyboardEvent<HTMLElement>) {
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  const rows = [...e.currentTarget.querySelectorAll<HTMLElement>(".td-main")];
  const i = rows.findIndex((r) => r.parentElement!.contains(document.activeElement));
  if (i < 0) return;
  e.preventDefault();
  rows[i + (e.key === "ArrowDown" ? 1 : -1)]?.focus();
}

function Due({ due, now }: { due: string; now: Date }) {
  const left = daysLeft(due, now);
  return (
    <span className={`td-due${left < 0 ? " late" : left <= 2 ? " near" : ""}`} title={`마감 ${due}`}>
      {dday(left)}
    </span>
  );
}

/** 묶음 이름 앞의 그림: 할 일 = 점선 동그라미, 하는 중 = 반쯤 찬 동그라미, 끝 = 체크 (노션의 상태 그림과 같은 말) */
function PhaseMark({ kind }: { kind: "doing" | "todo" | "done" }) {
  return (
    <svg className={`td-mark ${kind}`} width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true">
      {kind === "done" ? (
        <>
          <circle cx="8" cy="8" r="7" fill="currentColor" stroke="none" />
          <path d="M5 8.3l2 2 4-4.3" className="tick" strokeLinecap="round" strokeLinejoin="round" />
        </>
      ) : (
        <circle cx="8" cy="8" r="6.2" strokeDasharray={kind === "todo" ? "2.4 2.47" : undefined} />
      )}
      {kind === "doing" && <path d="M8 4.6a3.4 3.4 0 0 1 0 6.8z" fill="currentColor" stroke="none" />}
    </svg>
  );
}

/** 세기마다 그림: 물음표(안 적힘) · 아래로 둘 · 아래로 · 가로줄(보통) · 위로 · 위로 둘 */
const RANKS = [
  "M4.6 5a2.4 2.4 0 1 1 3.7 2c-.8.5-1.3 1-1.3 1.9M7 11.9v.1",
  "M3.8 2v10M1.4 9.4L3.8 12l2.4-2.6M10.2 2v10M7.8 9.4l2.4 2.6 2.4-2.6",
  "M7 2v10M2.8 7.8L7 12l4.2-4.2",
  "M3 7h8",
  "M7 12V2M2.8 6.2L7 2l4.2 4.2",
  "M3.8 12V2M1.4 4.6L3.8 2l2.4 2.6M10.2 12V2M7.8 4.6L10.2 2l2.4 2.6",
];
const rankWords = (t: Todo) => (t.rankName ? `우선순위 ${t.rankName}` : "우선순위 없음");

function Rank({ t }: { t: Todo }) {
  // GitHub에는 우선순위 칸이 없다: 라벨로 적었을 때만 보이고, 없으면 자리만 (물음표가 줄줄이 붙지 않게)
  if (t.source === "github" && !t.rank) return <i className="td-rank" />;
  return (
    <svg className={`td-rank r${t.rank}`} width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth={t.rank === 1 || t.rank === 5 ? 1.8 : 2.1} strokeLinecap="round" strokeLinejoin="round" role="img" aria-label={rankWords(t)}>
      <title>{rankWords(t)}</title>
      <path d={RANKS[t.rank]} />
    </svg>
  );
}

type RowProps = { t: Todo; mark: boolean; now: Date; due: string | null; on: boolean; onPick: () => void; act: Act; p: Props };

function Row({ t, mark, now, due, on, onPick, act, p }: RowProps) {
  const [busy, setBusy] = useState(false);
  const pick = p.list.lists.find((l) => l.id === t.list);
  const lead = runAgent(t, p.agents)?.lead;
  const checked = !!t.checkedAt;
  const Mark = MARKS[t.source];
  const done = pick?.done ? ` · ${SOURCE_NAME[t.source]} 「${pick.done}」` : "";
  const check = () => {
    setBusy(true);
    void act("todo_check", { id: t.id, on: !checked }).finally(() => setBusy(false));
  };
  return (
    <div className={`td-row${on ? " on" : ""}${checked ? " checked" : ""}`}>
      <button
        type="button"
        role="checkbox"
        aria-checked={checked}
        aria-label={`${t.title} 완료`}
        title={checked ? "완료 풀기" : `${isReview(t) ? "리뷰를 남겼으면" : "운영까지 올렸으면"} 체크${done}`}
        className={`td-check${busy ? " busy" : ""}`}
        disabled={busy}
        onClick={check}
      >
        {busy ? <Spinner size={12} /> : checked && <Check size={10} />}
      </button>
      <button type="button" className="td-main" aria-current={on || undefined} title={t.title} onClick={onPick}>
        {mark && (
          <span className="td-from" title={SOURCE_NAME[t.source]}>
            <Mark size={13} />
          </span>
        )}
        <Rank t={t} />
        <span className="row-title">{t.title}</span>
        {isReview(t) && <small className="td-kind">리뷰</small>}
        {t.isNew && <b className="td-new">NEW</b>}
        {!checked && t.due !== due && (t.due ? <Due due={t.due} now={now} /> : t.source !== "github" && <span className="td-due none">마감 없음</span>)}
        {lead && <RowMark kind={lead.kind} status={lead.status} bg={inBackground(lead)} />}
      </button>
    </div>
  );
}

function Detail({ t, now, due, act, p }: { t: Todo; now: Date; due: string | null; act: Act; p: Props }) {
  /** 바꾸는 중인 상태 (크롬으로 바꾸면 이십 초쯤 걸린다) */
  const [to, setTo] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const repo = useRef<HTMLSelectElement>(null);
  const b = t.brief;
  const raw = t.raw;
  const from = SOURCE_NAME[t.source];
  const state = p.list.lists.find((l) => l.id === t.list)?.state;
  // GitHub 이슈는 열림 · 닫힘뿐이라 완료 체크가 그 일을 한다
  const options = state && state.kind !== "github" ? state.options : [];
  const roots = t.project && !p.roots.includes(t.project) ? [t.project, ...p.roots] : p.roots;
  const talk = !!t.run && (!!runAgent(t, p.agents) || !!t.run.session);
  const brief = () => void act("todo_brief_now", { id: t.id });
  const read = () => void act("todo_read", { id: t.id });
  const run = async () => {
    if (talk) return p.onTalk(t);
    if (!t.project) {
      repo.current?.focus();
      return p.say("어느 저장소에서 할지 골라 주세요");
    }
    setBusy(true);
    await p.onRun(t, t.project).finally(() => setBusy(false));
  };
  return (
    <section className="td-detail" aria-label={t.title}>
      <div className="td-scroll">
        <div className="td-top">
          <h2>{t.title}</h2>
          <div className="td-meta">
            {(t.source !== "github" || t.rank > 0) && (
              <span className="td-prio">
                <Rank t={t} />
                {rankWords(t)}
              </span>
            )}
            {isReview(t) && <span>리뷰 부탁</span>}
            {t.key && <span>{t.key}</span>}
            {t.due && t.due !== due && (
              <span>
                {dayName(t.due)}까지 <Due due={t.due} now={now} />
              </span>
            )}
            {options.length > 0 && (
              <select className="set-select" aria-label="상태" value={to ?? t.state ?? ""} disabled={!!to} onChange={(e) => (setTo(e.target.value), void act("todo_state", { id: t.id, name: e.target.value }).finally(() => setTo(null)))}>
                {!options.some((o) => o.name === t.state) && <option value={t.state ?? ""}>{t.state ?? "상태 없음"}</option>}
                {options.map((o) => (
                  <option key={o.name}>{o.name}</option>
                ))}
              </select>
            )}
            {to && <Loading text={`${from}에서 바꾸는 중…`} />}
            <span className="td-links">
              {t.talks > 0 && (
                <span className="td-talks">
                  <Message size={13} />
                  댓글 {t.talks}
                </span>
              )}
              <button type="button" className="pill ghost" title={`${from}에서 열기`} onClick={() => void call("open_url", { url: t.url })}>
                <OutLink size={13} />
                {from}
              </button>
            </span>
          </div>
        </div>
        {t.briefState === "making" && <Loading text={b ? "다시 정리하는 중…" : "AI가 정리하는 중…"} />}
        {t.briefState === "failed" && <p className="td-bad">{t.briefProblem}</p>}
        {b && (
          <div className="td-brief">
            <h3>AI 정리</h3>
            {b.summary && <p className="td-sum">{b.summary}</p>}
            {b.requirements.length > 0 && (
              <ol className="td-needs">
                {b.requirements.map((n, i) => (
                  <li key={i}>
                    <span>{n.text}</span>
                    <small>{FROM[n.from]}</small>
                  </li>
                ))}
              </ol>
            )}
            {b.questions.length > 0 && (
              <div className="td-ask">
                <b>먼저 물어볼 것</b>
                {b.questions.map((q) => (
                  <p key={q}>{q}</p>
                ))}
              </div>
            )}
          </div>
        )}
        {t.rawState === "reading" && <Loading text={raw ? "바뀐 내용을 읽는 중…" : `${from}에서 읽는 중…`} />}
        {t.rawState === "failed" && <p className="td-bad">{t.rawProblem}</p>}
        {(t.rawState === "failed" || t.rawState === "none") && (
          <button type="button" className="pill td-first" onClick={read}>
            {t.rawState === "failed" ? "다시 읽기" : "내용 읽기"}
          </button>
        )}
        {raw && <Original t={t} raw={raw} onFile={p.onFile} />}
      </div>
      <div className="td-foot">
        {raw && (raw.body.trim() || raw.comments.length > 0) && t.briefState !== "making" && (
          <button type="button" className="pill ghost" onClick={brief}>
            {b ? "다시 정리" : "AI로 정리"}
          </button>
        )}
        <span className="grow" />
        {!t.checkedAt && (
          <>
            <select ref={repo} className="set-select" aria-label="저장소" value={t.project ?? ""} onChange={(e) => void act("todo_project", { id: t.id, root: e.target.value || null })}>
              <option value="">저장소 고르기</option>
              {roots.map((r) => (
                <option key={r} value={r}>
                  {base(r)}
                </option>
              ))}
            </select>
            <button type="button" className="pill td-go" disabled={busy} onClick={() => void run()}>
              {busy ? <Spinner size={13} /> : talk ? "대화 보기" : "실행"}
            </button>
          </>
        )}
      </div>
    </section>
  );
}

/** 업무에 적힌 그대로: 본문과 댓글. 첨부는 있던 자리에 두고, 누르면 가운데에 크게 (shotView.tsx) */
function Original({ t, raw, onFile }: { t: Todo; raw: Raw; onFile: Props["onFile"] }) {
  const groups = useMemo(() => shotGroups(raw.files), [raw]);
  const [open, setOpen] = useState<number | null>(null);
  const shots = (list: number[]) => {
    const here = list.map((no) => groups.findIndex((g) => g.no === no)).filter((i) => i >= 0);
    return (
      here.length > 0 && (
        <div className="td-shots">
          {here.map((i) => (
            <button key={i} type="button" className="td-shot" aria-haspopup="dialog" title={groups[i].video ? `동영상 장면 ${groups[i].names.length}개` : "크게 보기"} onClick={() => setOpen(i)}>
              <Shot id={t.id} name={groups[i].names[0]} alt={groups[i].video ? "동영상" : `그림 ${i + 1}`} />
              {groups[i].video && (
                <i className="td-play" aria-hidden="true">
                  <svg width="10" height="10" viewBox="0 0 10 10">
                    <path d="M2 1l7 4-7 4z" fill="currentColor" />
                  </svg>
                </i>
              )}
            </button>
          ))}
        </div>
      )
    );
  };
  return (
    <>
      {raw.body.trim() ? <Lines text={raw.body} shots={shots} /> : <p className="muted">본문이 비어 있어요</p>}
      {raw.comments.length > 0 && (
        <div className="td-says">
          <h3>
            댓글 <span className="count">{raw.comments.length}</span>
          </h3>
          {raw.comments.map((c, i) => (
            <div key={i} className="td-say">
              <b>{c.who}</b>
              <small>{c.at}</small>
              <Lines text={c.text} shots={shots} />
            </div>
          ))}
        </div>
      )}
      {raw.unseen.length > 0 && (
        <p className="td-bad">
          {SOURCE_NAME[t.source]}에서 직접 봐야 하는 것: <Words text={raw.unseen.join(", ")} />
        </p>
      )}
      {open !== null && groups[open] && (
        <ShotView
          id={t.id}
          groups={groups}
          from={open}
          onTab={(name) => onFile(raw.files.find((f) => f.endsWith(`/${name}`))!)}
          source={SOURCE_NAME[t.source]}
          onSource={() => void call("open_url", { url: t.url })}
          onClose={() => setOpen(null)}
        />
      )}
    </>
  );
}

function Lines({ text, shots }: { text: string; shots: (list: number[]) => React.ReactNode }) {
  const list = useMemo(() => blocks(text), [text]);
  return (
    <div className="td-raw">
      {list.map((b, i) => {
        const style = b.depth ? { marginLeft: b.depth * 20 } : undefined;
        if (b.kind === "shots") return <Fragment key={i}>{shots(b.list)}</Fragment>;
        if (b.kind === "code") return <pre key={i}>{b.text}</pre>;
        if (b.kind === "table")
          return (
            <div key={i} className="td-table">
              <table>
                <tbody>
                  {b.rows.map((r, k) => (
                    <tr key={k}>
                      {r.map((c, n) => (
                        <td key={n}>
                          <Words text={c} />
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          );
        if (b.kind === "li")
          return (
            <p key={i} className={`li${b.mark === true ? " did" : ""}`} style={style}>
              {typeof b.mark === "string" ? <i>{b.mark}</i> : <i className={`box${b.mark ? " on" : ""}`}>{b.mark && <Check size={9} />}</i>}
              <span>
                <Words text={b.text} />
              </span>
            </p>
          );
        return (
          <p key={i} className={b.kind} style={style}>
            <Words text={b.text} />
          </p>
        );
      })}
    </div>
  );
}

/** 글 속의 주소는 누르면 브라우저로 */
function Words({ text }: { text: string }) {
  return text.split(/(https?:\/\/[^\s<>"'」』)\],]+)/).map((s, i) =>
    i % 2 ? (
      <a key={i} href={s} onClick={(e) => (e.preventDefault(), void call("open_url", { url: s }).catch(() => {}))}>
        {s}
      </a>
    ) : (
      s
    ),
  );
}

function Shot({ id, name, alt }: { id: string; name: string; alt: string }) {
  const { url } = useShot(id, name);
  return url ? <img src={url} alt={alt} draggable={false} /> : null;
}
