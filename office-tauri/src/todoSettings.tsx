// 설정 → 할 일 (2026-12-24 「노션이라고 하지말고 할일 이라고 해두고 … 안에는 노션이랑 깃허브 지라 이렇게 설정할 수 있게」).
// 맨 위에서 도구를 고르고(이은 것에 초록 점) 그 밑은 셋 다 같은 모양: 이어진 그림 → 도구에서 할 일로 → 할 일에서 도구로.
// 노션은 notion.tsx. GitHub는 설정 → GitHub의 로그인을 그대로 쓰고, Jira는 API 토큰을 붙여 넣는다.
import { useEffect, useState } from "react";
import { Loading } from "./agents";
import { GithubMark, JiraMark, NotionMark } from "./brandIcons";
import { call } from "./bridge";
import { GithubLogin, type useGithubStatus } from "./github";
import { IssueIcon, OutLink, PullRequest, Spinner } from "./icons";
import { useNotionItems } from "./notion";
import { TokenGuide } from "./notionGuide";
import { Slide } from "./slide";
import { Chain, Field, Moments, plain, spot, TODO_END, TODO_NODE, Way, type Item, type ToggleType } from "./todoParts";
import { sourceOf, SOURCE_NAME, type Pick, type Source, type TodoList } from "./todos";

const MARKS = { notion: NotionMark, github: GithubMark, jira: JiraMark };
const SOURCES: Source[] = ["notion", "github", "jira"];
const GH_WORDS = "github 깃허브 할 일 이슈 issue pr 리뷰 review 연결 연동";
const JIRA_WORDS = "jira 지라 atlassian 아틀라시안 할 일 업무 토큰 token 연결 연동";
const TOKEN_PAGE = "https://id.atlassian.com/manage-profile/security/api-tokens";

/** 보고 있던 도구 (설정을 다시 열어도 그대로) */
let picked: Source | null = null;
/** 할 일 화면에서 그 도구의 설정으로 바로 갈 때 */
export function showTodoSource(s: Source) {
  picked = s;
  window.dispatchEvent(new CustomEvent("skein-todo-source", { detail: s }));
}

type Props = {
  /** 할 일 묶음이 보인다 */
  on: boolean;
  /** 설정 찾기에 친 글 (도구 이름이면 그 도구를 보인다) */
  q: string;
  lists: Pick[];
  gh: ReturnType<typeof useGithubStatus>;
  onTodo: () => void;
  /** 설정 → GitHub (계정) */
  onAccount: () => void;
  Toggle: ToggleType;
};

export function useTodoItems(p: Props): Item[] {
  const [sel, setSel] = useState<Source>(() => picked ?? (p.lists[0] ? sourceOf(p.lists[0].id) : "notion"));
  const [auto, setAuto] = useState<boolean | null>(null);
  useEffect(() => {
    const go = (e: Event) => setSel((e as CustomEvent<Source>).detail);
    window.addEventListener("skein-todo-source", go);
    return () => window.removeEventListener("skein-todo-source", go);
  }, []);
  useEffect(() => {
    if (p.on) call<TodoList>("todo_get").then((t) => setAuto(t.autoRead), () => {});
  }, [p.on]);
  const at = /jira|지라/i.test(p.q) ? "jira" : /git|깃|이슈|리뷰/i.test(p.q) ? "github" : /노션|notion|칸반/i.test(p.q) ? "notion" : sel;
  const notion = useNotionItems(p.on && at === "notion", p.onTodo);
  const github = useGithubItems(p.on && at === "github", p);
  const jira = useJiraItems(p.on && at === "jira", p.onTodo);
  const linked = new Set(p.lists.map((l) => sourceOf(l.id)));
  return [
    {
      key: "todo-src",
      title: "업무를 가져올 곳",
      words: `notion 노션 칸반 보드 ${GH_WORDS} ${JIRA_WORDS}`,
      head: null,
      below: (
        <Slide
          className="todo-src"
          label="업무를 가져올 곳"
          value={at}
          onChange={(s) => ((picked = s), setSel(s))}
          items={SOURCES.map((id) => {
            const Mark = MARKS[id];
            return {
              id,
              title: linked.has(id) ? `${SOURCE_NAME[id]} · 이어짐` : SOURCE_NAME[id],
              label: (
                <>
                  <Mark size={16} />
                  <span className="sl-txt">{SOURCE_NAME[id]}</span>
                  {linked.has(id) && <i className="set-dot good" />}
                </>
              ),
            };
          })}
        />
      ),
    },
    ...{ notion, github, jira }[at],
    ...(linked.size
      ? [
          {
            key: "todo-auto",
            title: "새 업무 내용 미리 읽기",
            words: "할 일 업무 원문 본문 댓글 스크린샷 동영상 노션 github jira",
            desc: "끄면 업무를 누를 때 읽어요",
            node: auto === null ? <Loading text="" /> : <p.Toggle on={auto} onChange={(on) => (setAuto(on), void call("todo_auto", { on }).catch(() => setAuto(!on)))} label="새 업무 내용 미리 읽기" />,
          },
        ]
      : []),
  ];
}

// ───────────────────────── GitHub ─────────────────────────

type Want = { issues: boolean; reviews: boolean; only: boolean; close: boolean };
const GH_NODES: Parameters<typeof Chain>[0]["nodes"] = [["GitHub", <GithubMark size={25} />], TODO_NODE];
const KEEP = "안 바꿈";
const CLOSE = "이슈 닫기";
const ALL = "모든 저장소";
const MINE = "Skein에 있는 저장소만";

function useGithubItems(on: boolean, p: Props): Item[] {
  const [want, setWant] = useState<Want | null>(null);
  const [logging, setLogging] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  useEffect(() => {
    if (on) call<Want>("todo_github", { want: null }).then(setWant, (e) => setNote(plain(e)));
  }, [on]);
  const st = p.gh.st;
  if (!want || !st) return [{ key: "gt-wait", title: "GitHub", words: GH_WORDS, head: null, below: note ?? <Loading text="" /> }];
  const set = (o: Partial<Want>) => {
    const next = { ...want, ...o };
    setWant(next);
    call<Want>("todo_github", { want: next }).then(setWant, (e) => setNote(plain(e)));
  };
  const user = st.accounts.find((a) => a.active && a.ok)?.user;
  const any = want.issues || want.reviews;
  return [
    {
      key: "gt-link",
      title: "GitHub 잇기",
      words: GH_WORDS,
      head: null,
      below: (
        <div className="nt">
          <Chain nodes={GH_NODES} wires={[!user ? "cut" : any ? "ok" : "add"]} />
          {!user ? (
            <div className="nt-fix cut" style={spot(2, 0)}>
              {!st.installed ? (
                <h3>
                  GitHub CLI(gh)를 설치해 주세요
                  <span className="grow" />
                  <button type="button" className="set-btn" onClick={() => void navigator.clipboard.writeText("brew install gh").then(() => setNote("복사했어요. 터미널에 붙여 넣어 주세요"))}>
                    명령 복사
                  </button>
                  <button type="button" className="set-btn go" onClick={() => void p.gh.reload()}>
                    다시 확인
                  </button>
                </h3>
              ) : logging ? (
                <GithubLogin onDone={() => (setLogging(false), void p.gh.reload())} onClose={() => setLogging(false)} />
              ) : (
                <h3>
                  GitHub에 로그인해 주세요
                  <span className="grow" />
                  <button type="button" className="set-btn go" onClick={() => setLogging(true)}>
                    로그인
                  </button>
                </h3>
              )}
              {note && <p className="nt-tip">{note}</p>}
            </div>
          ) : (
            !any && (
              <div className="nt-fix" style={spot(2, 0)}>
                <h3>무엇을 가져올까요?</h3>
                <div className="nt-people two">
                  <button type="button" onClick={() => set({ issues: true })}>
                    <IssueIcon size={19} />
                    <span className="nt-name">나에게 맡겨진 이슈</span>
                  </button>
                  <button type="button" onClick={() => set({ reviews: true })}>
                    <PullRequest size={19} />
                    <span className="nt-name">리뷰를 부탁받은 PR</span>
                  </button>
                </div>
              </div>
            )
          )}
          {user && note && <p className="nt-say">{note}</p>}
        </div>
      ),
    },
    ...(user && any
      ? [
          {
            key: "gt-in",
            title: "GitHub에서 할 일로",
            words: GH_WORDS,
            head: (
              <Way
                from={
                  <>
                    <GithubMark size={18} /> {user}
                  </>
                }
                to={TODO_END}
              />
            ),
            node: (
              <>
                <button type="button" className="set-btn" onClick={p.onAccount}>
                  계정 바꾸기
                </button>
                <button type="button" className="set-btn go" onClick={p.onTodo}>
                  할 일 열기
                </button>
              </>
            ),
          },
          { key: "gt-issues", title: "나에게 맡겨진 이슈", words: GH_WORDS, node: <p.Toggle on={want.issues} onChange={(issues) => set({ issues })} label="나에게 맡겨진 이슈" /> },
          { key: "gt-reviews", title: "리뷰를 부탁받은 PR", words: GH_WORDS, node: <p.Toggle on={want.reviews} onChange={(reviews) => set({ reviews })} label="리뷰를 부탁받은 PR" /> },
          {
            key: "gt-only",
            title: "어느 저장소에서",
            words: GH_WORDS,
            node: (
              <select className="set-select" aria-label="어느 저장소에서" value={want.only ? MINE : ALL} onChange={(e) => set({ only: e.target.value === MINE })}>
                <option>{ALL}</option>
                <option>{MINE}</option>
              </select>
            ),
          },
          ...(want.issues
            ? [
                {
                  key: "gt-out",
                  title: "할 일에서 GitHub로",
                  words: `${GH_WORDS} 완료 닫기`,
                  head: (
                    <Way
                      from={TODO_END}
                      to={
                        <>
                          <GithubMark size={18} /> GitHub 이슈
                        </>
                      }
                    />
                  ),
                  below: (
                    <div className="nt-fields">
                      <Field label="내가 완료하면" value={want.close ? CLOSE : KEEP} options={[CLOSE, KEEP]} onChange={(v) => set({ close: v === CLOSE })} />
                    </div>
                  ),
                },
              ]
            : []),
        ]
      : []),
  ];
}

// ───────────────────────── Jira ─────────────────────────

type JiraLink = { account: { site: string; email: string; name: string } | null; pick: Pick | null };
const JIRA_NODES: Parameters<typeof Chain>[0]["nodes"] = [["Jira", <JiraMark size={24} />], TODO_NODE];

function useJiraItems(on: boolean, onTodo: () => void): Item[] {
  const [l, setL] = useState<JiraLink | null>(null);
  const [form, setForm] = useState({ site: "", email: "", token: "" });
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  useEffect(() => {
    if (on) call<JiraLink>("jira_get").then(setL, (e) => setNote(plain(e)));
  }, [on]);
  if (!l) return [{ key: "jr-wait", title: "Jira", words: JIRA_WORDS, head: null, below: note ?? <Loading text="" /> }];
  const connect = () => {
    setBusy(true);
    setNote(null);
    call<JiraLink>("jira_link", form)
      .then((n) => (setL(n), setForm({ site: "", email: "", token: "" })), (e) => setNote(plain(e)))
      .finally(() => setBusy(false));
  };
  const { account, pick } = l;
  const save = (o: Partial<Pick>, reguess = false) => {
    const next = { ...pick!, ...o };
    const put = (x: Pick) => setL((v) => v && { ...v, pick: x });
    put(next);
    call<Pick>("todo_pick", { pick: next, reguess }).then(put, (e) => setNote(plain(e)));
  };
  const input = (key: keyof typeof form, name: string, type: string, hint: string) => (
    <label className="nt-field">
      <span>{name}</span>
      <input className="set-input" type={type} value={form[key]} placeholder={hint} autoComplete="off" spellCheck={false} onChange={(e) => setForm({ ...form, [key]: e.target.value })} />
    </label>
  );
  return [
    {
      key: "jr-link",
      title: "Jira 잇기",
      words: JIRA_WORDS,
      head: null,
      below: (
        <div className="nt">
          <Chain nodes={JIRA_NODES} wires={[busy ? "wait" : account ? "ok" : "add"]} />
          {!account && (
            <div className="nt-fix" style={spot(2, 0)}>
              {busy ? (
                <p className="nt-wait" role="status">
                  <Spinner size={18} /> Jira에 잇고 있어요
                </p>
              ) : (
                <>
                  <h3>
                    API 토큰을 만들어 붙여 넣어 주세요
                    <span className="grow" />
                    <button type="button" className="set-btn" onClick={() => void call("open_url", { url: TOKEN_PAGE })}>
                      토큰 만들기 <OutLink size={13} />
                    </button>
                  </h3>
                  <div className="nt-pic">
                    <TokenGuide />
                  </div>
                  <form className="jr-form" onSubmit={(e) => (e.preventDefault(), connect())}>
                    {input("site", "Jira 주소", "text", "회사이름.atlassian.net")}
                    {input("email", "로그인 이메일", "email", "")}
                    {input("token", "API 토큰", "password", "")}
                    <button type="submit" className="set-btn go" disabled={!form.site.trim() || !form.email.trim() || !form.token.trim()}>
                      잇기
                    </button>
                  </form>
                </>
              )}
              {note && !busy && <p className="nt-say">{note}</p>}
            </div>
          )}
          {account && note && <p className="nt-say">{note}</p>}
        </div>
      ),
    },
    ...(account && pick
      ? [
          {
            key: "jr-in",
            title: "Jira에서 할 일로",
            words: `${JIRA_WORDS} 연결 끊기`,
            head: (
              <Way
                from={
                  <>
                    <JiraMark size={17} /> {account.site.replace(".atlassian.net", "")}
                  </>
                }
                to={TODO_END}
              />
            ),
            desc: account.name,
            node: (
              <>
                <button type="button" className="set-btn" onClick={() => void call<JiraLink>("jira_forget").then((n) => (setL(n), setNote(null)), (e) => setNote(plain(e)))}>
                  연결 끊기
                </button>
                <button type="button" className="set-btn go" onClick={onTodo}>
                  할 일 열기
                </button>
              </>
            ),
          },
          ...(pick.state
            ? [
                {
                  key: "jr-out",
                  title: "할 일에서 Jira 상태로",
                  words: `${JIRA_WORDS} 상태 작업 중 완료 개발계`,
                  head: (
                    <Way
                      from={TODO_END}
                      to={
                        <>
                          <JiraMark size={17} /> Jira 상태
                        </>
                      }
                    />
                  ),
                  below: <Moments props={[pick.state]} pick={pick} save={save} />,
                },
              ]
            : []),
        ]
      : []),
  ];
}
