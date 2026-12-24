// 설정 → 할 일의 부품: 이어진 그림(Chain) · 어디에서 어디로(Way) · 상태 고르기(Moments). 노션 · GitHub · Jira가 같이 쓴다.
import type { CSSProperties, ReactNode } from "react";
import { ago } from "./agents";
import { ArrowDown, ArrowRight, ArrowUp, Check, Close, Plus, Refresh, Spinner, TodoIcon } from "./icons";
import type { Pick, StateProp } from "./todos";

/** 설정의 한 줄. `head` = 제목 자리에 대신 그릴 것 (null이면 제목 자리 없이 below만) */
export type Item = { key: string; title: string; head?: ReactNode; desc?: string; words?: string; node?: ReactNode; below?: ReactNode };
export type ToggleType = (p: { on: boolean; onChange: (v: boolean) => void; label: string }) => ReactNode;
export const plain = (e: unknown) => String(e).replace(/^Error: /, "");

/** 선 하나: 이어짐 · 할 차례 · 막힘 · 확인하는 중 · 아직 */
export type Wire = "ok" | "add" | "cut" | "wait" | "off";
const WIRE_NAME: Record<Wire, string> = { ok: "이어짐", add: "이을 차례", cut: "막힘", wait: "확인하는 중", off: "아직" };
type Node = [name: string, mark: ReactNode];
export const TODO_NODE: Node = ["할 일", <TodoIcon size={25} />];
/** 칸 수에 따라 달라지는 자리 (app.css의 --n · --at) */
export const spot = (nodes: number, at: number) => ({ "--n": nodes, "--at": at }) as CSSProperties;

/** Claude ─ 크롬 ─ 노션 ─ 할 일, GitHub ─ 할 일, Jira ─ 할 일 */
export function Chain({ nodes, wires, at, busy, onCheck }: { nodes: Node[]; wires: Wire[]; at?: number | null; busy?: boolean; onCheck?: () => void }) {
  const say = wires.map((w, i) => `${nodes[i][0]}에서 ${nodes[i + 1][0]} ${WIRE_NAME[w]}`).join(", ");
  return (
    <div className="nt-chain">
      <div className="nt-row" role="img" aria-label={say}>
        {nodes.map(([name, mark], i) => (
          <div key={name} className="nt-part">
            {i > 0 && (
              <span className={`nt-wire ${wires[i - 1]}`}>
                <i />
                {wires[i - 1] !== "ok" && wires[i - 1] !== "off" && (
                  <>
                    <b>{wires[i - 1] === "add" ? <Plus size={15} /> : wires[i - 1] === "cut" ? <Close size={13} /> : <Spinner size={16} />}</b>
                    <i />
                  </>
                )}
              </span>
            )}
            <span className={`nt-node${i > 0 && wires[i - 1] === "off" ? " dim" : ""}`}>
              <span>{mark}</span>
              {name}
            </span>
          </div>
        ))}
      </div>
      {onCheck && (
        <button type="button" className="ib nt-check" disabled={busy} onClick={onCheck} title={`점검${at ? ` · ${ago(at)} 확인` : ""}`} aria-label="점검">
          <Refresh size={14} />
        </button>
      )}
    </div>
  );
}

/** 어디에서 어디로 가는 것인가 */
export function Way({ from, to }: { from: ReactNode; to: ReactNode }) {
  return (
    <b className="nt-way">
      <span>{from}</span>
      <ArrowRight size={17} />
      <span>{to}</span>
    </b>
  );
}
export const TODO_END = (
  <>
    <TodoIcon size={19} /> 할 일
  </>
);

export function Field(p: { label: string; value: string | null; options: string[]; onChange: (v: string) => void; none?: string; noneValue?: string }) {
  return (
    <label className="nt-field">
      <span>{p.label}</span>
      <select className="set-select" value={p.value ?? ""} onChange={(e) => p.onChange(e.target.value)}>
        {p.none && <option value={p.noneValue ?? ""}>{p.none}</option>}
        {p.options.map((o) => (
          <option key={o}>{o}</option>
        ))}
      </select>
    </label>
  );
}

/** 할 일이 넘어가는 세 순간마다 온 곳을 어느 상태로 바꿀지 (이름으로 짐작해 채워 둔다). 순간은 할 일 화면에서 보는 단추 · 표시 그대로 */
export function Moments({ props, pick, save }: { props: StateProp[]; pick: Pick; save: (p: Partial<Pick>, reguess?: boolean) => void }) {
  const states = pick.state?.options.map((o) => o.name) ?? [];
  const moments: ["doing" | "dev" | "done", string, ReactNode][] = [
    ["doing", "일을 시작하면", <span className="nt-run">실행</span>],
    ["dev", "개발계에 올라가면", <span className="nt-up"><ArrowUp size={15} /></span>],
    ["done", "내가 완료하면", <span className="nt-done"><Check size={13} /></span>],
  ];
  return (
    <>
      {(props.length > 1 || !pick.state) && (
        <div className="nt-fields nt-which">
          <Field label="상태 칸" value={pick.state?.name ?? null} options={props.map((s) => s.name)} none="없음" onChange={(v) => save({ state: props.find((s) => s.name === v) ?? null }, true)} />
        </div>
      )}
      {states.length > 0 && (
        <div className="nt-moments">
          {moments.map(([key, when, mark]) => (
            <label key={key}>
              <span className="nt-mark">{mark}</span>
              {when}
              <ArrowDown size={14} />
              <select className="set-select" value={pick[key] ?? ""} onChange={(e) => save({ [key]: e.target.value || null })}>
                <option value="">안 바꿈</option>
                {states.map((o) => (
                  <option key={o}>{o}</option>
                ))}
              </select>
            </label>
          ))}
        </div>
      )}
    </>
  );
}
