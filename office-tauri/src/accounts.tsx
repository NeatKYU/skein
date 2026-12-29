// 상태 줄의 Claude 계정 (ccsw, herdr의 claude-account 플러그인 대신). 지금 계정과 주간 사용량을 보이고,
// 누르면 계정 창: 계정마다 사용량 막대와 바꾸기. 창을 열면 뒤에서 사용량을 새로 확인한다 (ccsw usage, 30초 안에 본 계정은 건너뛴다).
// 바꾸면 떠 있는 Claude는 끄지 않고 다음 요청부터 새 계정을 쓴다 (ccsw use).
// 상태 줄의 사용량은 오른쪽 새로고침 단추로도 새로 보고 (창을 열지 않고, `checkUsage`), 마지막으로 본 지 30분이 지나면 저절로 새로 본다.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { useShowBusy } from "./agents";
import { call } from "./bridge";
import { Check, Refresh, Spinner } from "./icons";
import type { Account, Limit } from "./types";

/** 계정 목록 (null = 아직 모름 또는 ccsw가 없다). 상태 줄과 계정 창이 같이 본다 */
let accounts: Account[] | null = null;
const listeners = new Set<() => void>();
function setAccounts(list: Account[] | null) {
  accounts = list;
  listeners.forEach((f) => f());
}
const useAccounts = () =>
  useSyncExternalStore(
    (f) => (listeners.add(f), () => void listeners.delete(f)),
    () => accounts,
  );
/** 저절로 새로 보는 간격 (2026-12-29 「내가 누르지 않으면 안됨 30분마다 자동 업데이트」).
 *  한 번에 1초 · 7.5MB쯤인 `ccsw`가 떴다 사라지고, 그 사이에는 타이머 하나만 남는다 */
const AUTO_MS = 30 * 60_000;
/** 마지막으로 확인을 시작한 시각. 실패하면 `fetched_at`이 그대로라 이것도 봐야 곧바로 다시 묻지 않는다 */
let tried = 0;
/** 사용량을 새로 본다 (`ccsw usage --quiet`, 네트워크라 몇 초) */
export const checkUsage = () => {
  tried = Date.now();
  return call<Account[]>("account_usage").then(setAccounts);
};

/** 리셋까지 남은 시간 ("5일 7시간", "3시간 12분", "40분"). 지났거나 모르면 빈 글 */
function untilReset(iso: string | null, now: number): string {
  const t = iso ? Date.parse(iso) : NaN;
  if (!Number.isFinite(t) || t <= now) return "";
  const m = Math.ceil((t - now) / 60000);
  if (m >= 1440) return `${Math.floor(m / 1440)}일 ${Math.floor((m % 1440) / 60)}시간`;
  if (m >= 60) return `${Math.floor(m / 60)}시간 ${m % 60}분`;
  return `${m}분`;
}

/** 쓴 비율. 리셋 시각이 지났으면 0 (ccsw 목록과 같다) */
function used(l: Limit, now: number): number {
  const t = l.resets_at ? Date.parse(l.resets_at) : NaN;
  return Number.isFinite(t) && t <= now ? 0 : Math.round(Math.min(100, Math.max(0, l.percent)));
}

function ago(sec: number, now: number): string {
  const s = Math.max(0, Math.floor(now / 1000) - sec);
  if (s < 300) return "";
  if (s < 3600) return `${Math.floor(s / 60)}분 전`;
  if (s < 86400) return `${Math.floor(s / 3600)}시간 전`;
  return `${Math.floor(s / 86400)}일 전`;
}

const PROBLEM: Record<string, string> = {
  dead: "저장된 로그인이 끊겼어요. 그 계정으로 /login 하세요",
  expired: "저장된 로그인이 만료됐어요. 그 계정으로 /login 하세요",
};

export function AccountButton({ say }: { say: (text: string) => void }) {
  /** null = ccsw가 없다 (단추를 띄우지 않는다) */
  const list = useAccounts();
  const [open, setOpen] = useState(false);
  const [checking, setChecking] = useState(false);
  const [switching, setSwitching] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<React.CSSProperties>({ visibility: "hidden" });

  const load = () => call<Account[] | null>("accounts").then(setAccounts).catch(() => {});
  // 켤 때, 창이 앞으로 올 때 (다른 곳에서 /login 했을 수 있다)
  useEffect(() => {
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, []);

  const show = () => {
    setOpen(true);
    setError(null);
    setChecking(true);
    checkUsage()
      .catch((e) => setError(String(e)))
      .finally(() => setChecking(false));
  };

  // 상태 줄의 새로고침 단추: 창을 열지 않고 사용량만 새로 본다 (2026-12-10 「계속 새로고침 안 하면 똑같은데」).
  // 상태 줄 글은 ccsw가 남긴 파일이라 새로 물어야 새 값이 된다. `quiet` = 저절로 볼 때: 못 봤어도 알리지 않는다 (30분 뒤에 다시 본다)
  const refresh = (quiet = false) => {
    if (checking) return;
    setError(null);
    setChecking(true);
    checkUsage()
      .catch((e) => quiet || say(`사용량을 확인하지 못했어요: ${e}`))
      .finally(() => setChecking(false));
  };
  // 마지막으로 본 지 30분이 지나면 저절로 새로 본다. 손으로 보거나 계정 창을 열면 그때부터 다시 30분.
  // 맥이 자는 동안에는 타이머가 멈추니 창이 앞으로 오거나 다시 보일 때도 지났는지 본다
  const seen = (list?.find((a) => a.current)?.usage?.fetched_at ?? 0) * 1000;
  const has = !!list?.length;
  useEffect(() => {
    if (!has || checking) return;
    let timer: number | undefined;
    const wait = () => {
      window.clearTimeout(timer);
      const left = Math.max(seen, tried) + AUTO_MS - Date.now();
      if (left <= 0) refresh(true);
      else timer = window.setTimeout(wait, Math.min(left, AUTO_MS));
    };
    wait();
    window.addEventListener("focus", wait);
    document.addEventListener("visibilitychange", wait);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", wait);
      document.removeEventListener("visibilitychange", wait);
    };
  }, [has, seen, checking]);
  const spinning = useShowBusy(checking);

  // 상태 줄 단추 위에 연다 (오른쪽 끝이 화면을 넘으면 왼쪽으로)
  useLayoutEffect(() => {
    if (!open || !button.current || !box.current) return;
    const at = button.current.getBoundingClientRect();
    const w = box.current.offsetWidth;
    setPos({ bottom: window.innerHeight - at.top + 6, left: Math.max(8, Math.min(at.left, window.innerWidth - w - 8)) });
  }, [open, list]);

  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node) && !button.current?.contains(e.target as Node)) setOpen(false);
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", away);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", key);
    };
  }, [open]);

  const use = async (a: Account) => {
    setSwitching(a.n);
    setError(null);
    try {
      const said = await call<string>("account_use", { n: a.n });
      say(said || `${a.email}로 바꿨어요`);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setSwitching(null);
    }
  };

  if (!list?.length) return null;
  const now = Date.now();
  const cur = list.find((a) => a.current);
  // 상태 줄에는 전체 주간 한도만 (2026-12-10 「fable 주간 사용량은 관심없어 주간사용량을 알려줘」: 전에는 가장 많이 쓴 한도라
  // 모델별 주간이 먼저 차면 그것이 보였다). 5시간·모델별 주간은 계정 창에서 본다.
  const top: Limit | undefined = cur?.usage?.error ? undefined : cur?.usage?.limits.find((l) => l.name === "주간");
  const topUsed = top ? used(top, now) : 0;
  const name = cur ? cur.email.split("@")[0] : "계정";

  return (
    <>
      <button
        ref={button}
        type="button"
        className={`sb-item${topUsed >= 90 ? " acct-full" : ""}`}
        onClick={() => (open ? setOpen(false) : show())}
        title={cur ? `Claude 계정 ${cur.email} · ${cur.plan}. 눌러서 계정 바꾸기` : "지금 Claude 계정이 목록에 없어요. 눌러서 계정 보기"}
        aria-expanded={open}
      >
        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
          <circle cx="12" cy="8" r="4" />
          <path d="M4 20c1.5-4 4.5-6 8-6s6.5 2 8 6" />
        </svg>
        {name}
        {top && ` · ${top.name} ${topUsed}%`}
      </button>
      <button
        type="button"
        className="sb-item sb-refresh"
        onClick={() => refresh()}
        disabled={spinning}
        title={spinning ? "사용량 확인 중…" : `사용량 새로 보기 (지금 값: ${(cur?.usage && ago(cur.usage.fetched_at, now)) || "방금"} 확인)`}
        aria-label="사용량 새로 보기"
        aria-busy={spinning}
      >
        {spinning ? <Spinner size={12} /> : <Refresh size={12} />}
      </button>
      {open && (
        <div className="acct" ref={box} style={pos} role="dialog" aria-label="Claude 계정">
          <div className="acct-head">
            <b>Claude 계정</b>
            <span className="acct-check">{checking ? <><Spinner size={12} /> 사용량 확인 중…</> : "사용량은 30분마다 새로 봐요"}</span>
          </div>
          {/* 줄 전체가 단추: 누르면 바로 그 계정으로. 하나만 쓰니 왼쪽 표시는 동그란 체크 (2026-12-29) */}
          <ul className="acct-list" role="radiogroup" aria-label="쓸 계정">
            {list.map((a) => {
              const problem = a.usage?.error ? PROBLEM[a.usage.error] : undefined;
              const when = a.usage && !problem ? ago(a.usage.fetched_at, now) : "";
              return (
                <li key={a.n} role="presentation">
                  <button
                    type="button"
                    role="radio"
                    aria-checked={a.current}
                    className={`acct-pick${a.current ? " on" : ""}`}
                    disabled={switching !== null}
                    onClick={() => !a.current && use(a)}
                  >
                    {switching === a.n ? <Spinner size={18} /> : <span className="acct-mark">{a.current && <Check size={12} />}</span>}
                    <span className="acct-body">
                      <b>{a.email}</b>
                      <small>
                        {a.plan}
                        {when && ` · ${when}`}
                        {a.usage?.error === "failed" && " · 확인 못 함"}
                      </small>
                      {problem ? (
                        <span className="acct-bad">{problem}</span>
                      ) : (
                        a.usage?.limits.map((l) => {
                          const p = used(l, now);
                          const reset = untilReset(l.resets_at, now);
                          return (
                            <span key={l.name} className="acct-bar">
                              <span className="acct-label">{l.name}</span>
                              <span className="acct-track">
                                <i style={{ width: `${p}%` }} className={p >= 90 ? "full" : ""} />
                              </span>
                              <span className="acct-pct">{p}%</span>
                              <span className="acct-reset">{reset && `${reset} 후 리셋`}</span>
                            </span>
                          );
                        })
                      )}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
          {error && <p className="acct-bad">{error}</p>}
          <p className="acct-foot">새 계정은 아무 Claude에서 /login 하면 목록에 들어와요. 바꿔도 떠 있는 Claude는 끄지 않고 다음 요청부터 새 계정을 써요.</p>
        </div>
      )}
    </>
  );
}
