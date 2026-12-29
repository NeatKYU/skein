// 설정 › 폰 연결: 브리지(src-tauri/src/mobile.rs)를 켜고 끄고, 폰 앱(office-tauri/mobile)을 QR로 등록하고, 등록한 폰을 지운다.
// 밖에서도 연결(중계 서버, src-tauri/src/relay.rs)을 켜고 끄고 서버 주소를 바꾼다. QR 그리기(uqr)는 QR을 띄울 때만 불러온다.
import { useEffect, useRef, useState } from "react";
import { call, listenTo } from "./bridge";
import { Check, Close, Spinner } from "./icons";

export type Phone = {
  id: string;
  name: string;
  key: string;
  added: number;
  last: number;
  online: boolean;
  /** 중계 서버로 붙어 있다 (밖에서) */
  relayed: boolean;
  viewing: string | null;
};
/** 밖에서도 연결 (중계 서버) */
export type RelayStatus = {
  /** 쓰기로 했다 (끄지 않았다) */
  on: boolean;
  url: string;
  /** 기본 서버가 아니다 */
  custom: boolean;
  /** 지금 붙어 있으려는 중 (폰 연결이 켜져 있고 폰을 등록했거나 QR을 띄웠다) */
  running: boolean;
  up: boolean;
  error: string | null;
  /** 서버가 이 맥을 받지 않았다 (허락된 맥 목록에 없음): 다시 붙지 않는다 */
  refused: boolean;
};
export type MobileStatus = {
  on: boolean;
  port: number | null;
  addrs: string[];
  mac: string;
  phones: Phone[];
  /** QR이 살아 있으면 남은 초 */
  pairing: number | null;
  error: string | null;
  relay: RelayStatus;
};

/** 브리지 상태. 폰이 붙거나 떨어지거나 등록되면 다시 읽는다 */
export function useMobile() {
  const [st, setSt] = useState<MobileStatus | null>(null);
  useEffect(() => {
    let alive = true;
    const load = () => {
      call<MobileStatus>("mobile_status")
        .then((s) => alive && setSt(s))
        .catch(() => {});
    };
    load();
    const off = listenTo("mobile-changed", load);
    // "마지막 연결 3분 전"이 흐르게
    const tick = setInterval(load, 30_000);
    return () => {
      alive = false;
      clearInterval(tick);
      off.then((f) => f());
    };
  }, []);
  return {
    st,
    set: (on: boolean) => call<MobileStatus>("mobile_set", { on }).then(setSt),
    forget: (id: string) => call("mobile_forget", { id }).then(() => call<MobileStatus>("mobile_status").then(setSt)),
    /** null = 기본 서버, "" = 끄기, 그 밖 = 그 주소. 주소가 틀리면 거절(오류 글) */
    relay: (url: string | null) => call<MobileStatus>("mobile_relay", { url }).then(setSt),
    /** 내 Cloudflare 계정에 중계 서버를 올리고 그 주소로 바꾼다 (단계는 "relay-setup" 알림) */
    ownRelay: () => call<MobileStatus>("mobile_own_relay").then(setSt),
    cancelOwnRelay: () => call("mobile_own_relay_cancel"),
  };
}

/** 「밖에서도 연결」 줄의 설명 */
export function relayText(st: MobileStatus) {
  const r = st.relay;
  if (!r.on) return "끄면 폰은 맥과 같은 Wi-Fi에서만 붙어요";
  if (!r.running) {
    return st.on
      ? "폰을 등록하면 중계 서버에 붙어요. 그러면 폰이 LTE · 다른 Wi-Fi에 있어도 붙어요"
      : "폰 연결을 켜고 폰을 등록하면 LTE · 다른 Wi-Fi에서도 붙어요";
  }
  if (r.up) return "중계 서버에 붙어 있어요. 폰이 LTE · 다른 Wi-Fi에 있어도 붙어요 (내용은 맥과 폰만 읽을 수 있게 암호화돼요)";
  if (r.refused) return "이 중계 서버는 이 맥을 받지 않아요. 아래 「내 중계 서버 만들기」로 이 맥만 쓰는 서버를 만들어요";
  if (r.error) return `중계 서버에 붙지 못했어요: ${r.error}. 저절로 다시 해 봐요`;
  return "중계 서버에 붙는 중…";
}

/** 중계 서버 주소 (Enter · 다른 곳 누르기 = 저장, Esc = 되돌리기) */
export function RelayAddress({ st, onSave }: { st: MobileStatus; onSave: (url: string | null) => Promise<unknown> }) {
  const [draft, setDraft] = useState(st.relay.url);
  const [err, setErr] = useState<string | null>(null);
  const dropped = useRef(false);
  useEffect(() => setDraft(st.relay.url), [st.relay.url]);
  const save = () => {
    if (dropped.current) {
      dropped.current = false;
      return;
    }
    const url = draft.trim();
    if (url === st.relay.url) return;
    setErr(null);
    onSave(url === "" ? null : url).catch((e) => setErr(String(e)));
  };
  return (
    <>
      <label className="set-launch-row">
        <span>서버 주소</span>
        <input
          className="set-input"
          value={draft}
          spellCheck={false}
          placeholder="wss://…"
          onChange={(e) => setDraft(e.target.value)}
          onBlur={save}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing) e.currentTarget.blur();
            if (e.key === "Escape") {
              dropped.current = true;
              setDraft(st.relay.url);
              e.currentTarget.blur();
            }
          }}
        />
        {st.relay.custom && (
          <button type="button" className="set-btn" onClick={() => void onSave(null).then(() => setErr(null))} title="Skein 기본 중계 서버로">
            기본으로
          </button>
        )}
      </label>
      {err && <small className="err">{err}</small>}
    </>
  );
}

/** 내 중계 서버 줄: 「만들기…」를 누르면 자세한 안내 창(OwnRelayDialog)이 뜨고 거기서 시작한다 */
export function OwnRelay({
  st,
  onMake,
  onCancel,
}: {
  st: MobileStatus;
  onMake: () => Promise<unknown>;
  onCancel: () => Promise<unknown>;
}) {
  // 미리보기 주소 값 ownrelay=1: 창을 바로 연다
  const [open, setOpen] = useState(() => new URLSearchParams(location.search).get("ownrelay") === "1");
  const text = st.relay.custom
    ? `내 중계 서버를 쓰는 중 · ${st.relay.url.replace("wss://", "")}`
    : "폰을 밖(LTE · 다른 Wi-Fi)에서 쓰려면 내 Cloudflare 계정(무료)에 이 맥만 쓰는 중계 서버를 하나 올려요";
  return (
    <>
      <div className="set-launch-row">
        <span>내 중계 서버</span>
        <small className="set-own-relay">{text}</small>
        <button type="button" className="set-btn" onClick={() => setOpen(true)}>
          {st.relay.custom ? "다시 만들기…" : "만들기…"}
        </button>
      </div>
      {open && <OwnRelayDialog onMake={onMake} onCancel={onCancel} onClose={() => setOpen(false)} />}
    </>
  );
}

/** 단계: 안내 글과 지금 하는 일(relay_setup.rs가 보내는 글)을 맞춰 본다 */
const OWN_STEPS = [
  {
    title: "Cloudflare에 로그인",
    text: "「시작」을 누르면 브라우저에 Cloudflare 로그인 화면이 떠요. 계정이 없으면 Sign up으로 무료 가입하고, 가입 메일의 인증 링크까지 눌러 주세요.",
    when: /찾는|확인하는 중 \(처음/,
  },
  {
    title: "권한 허락",
    text: "계정 읽기 · Workers 올리기 권한을 묻는 화면이 나와요. 「Allow」를 누르면 브라우저는 닫아도 돼요.",
    when: /Allow/,
  },
  {
    title: "서버 올리기",
    text: "Skein이 중계 서버를 올리고 이 맥만 허락해요. 처음에는 도구를 받느라 1분쯤 걸려요.",
    when: /workers\.dev|올리는|허락하는|붙어 보는/,
  },
  {
    title: "폰 한 번 열기",
    text: "끝나면 맥과 같은 Wi-Fi에서 폰 앱을 한 번 열어요. 폰이 새 서버 주소를 받아서, 그 뒤로는 어디서나 붙어요.",
    when: /^$/,
  },
];
/** 움짤 한 바퀴 (app.css의 rs- 애니메이션과 같은 길이) */
const SCENE_MS = 4500;

/** 내 중계 서버 만들기 창 (src-tauri/src/relay_setup.rs): 단계마다 움짤 · 체크리스트(준비됐으면 검은 ✓, 아니면 빨간 ✕) · 시작 · 진행 · 결과 */
function OwnRelayDialog({
  onMake,
  onCancel,
  onClose,
}: {
  onMake: () => Promise<unknown>;
  onCancel: () => Promise<unknown>;
  onClose: () => void;
}) {
  /** undefined = 확인 중 */
  const [ready, setReady] = useState<{ node: string | null; online: boolean } | undefined>(undefined);
  const [step, setStep] = useState<string | null>(null);
  const [state, setState] = useState<"ready" | "running" | "done" | "failed">("ready");
  const [err, setErr] = useState<string | null>(null);
  /** 움짤로 보여 줄 단계: 가만히 있으면 차례로 돌고, 마우스를 올리면 그 단계, 누르면 그 단계에 고정 (다시 누르면 풀림, 2026-12-29) */
  const [shown, setShown] = useState(0);
  const [over, setOver] = useState<number | null>(null);
  // 미리보기 주소 값 orscene=<0~3>: 그 단계에 고정해 둔다
  const [pinned, setPinned] = useState<number | null>(() => {
    const v = new URLSearchParams(location.search).get("orscene");
    return v === null ? null : Number(v);
  });
  const check = () => {
    setReady(undefined);
    call<{ node: string | null; online: boolean }>("mobile_own_relay_check")
      .then(setReady)
      .catch(() => setReady({ node: null, online: false }));
  };
  useEffect(check, []);
  useEffect(() => {
    const off = listenTo<string>("relay-setup", (s) => setStep(s));
    return () => {
      off.then((f) => f());
    };
  }, []);
  const running = state === "running";
  // 지금 단계: 끝났으면 마지막(폰 한 번 열기), 하는 중이면 받은 글에 맞는 단계
  const now = state === "done" ? 3 : running ? Math.max(0, OWN_STEPS.findIndex((x) => step !== null && x.when.test(step))) : -1;
  useEffect(() => {
    if (now >= 0 || pinned !== null || over !== null) return;
    const t = setInterval(() => setShown((i) => (i + 1) % OWN_STEPS.length), SCENE_MS);
    return () => clearInterval(t);
  }, [now, pinned, over]);
  const scene = now >= 0 ? now : (pinned ?? over ?? shown);
  const close = () => !running && onClose();
  const start = () => {
    setErr(null);
    setStep(null);
    setState("running");
    onMake()
      .then(() => setState("done"))
      .catch((e) => {
        setErr(String(e));
        setState(String(e).includes("그만뒀어요") ? "ready" : "failed");
      });
  };
  const nodeState = !ready ? "wait" : ready.node ? "ok" : "bad";
  const netState = !ready ? "wait" : ready.online ? "ok" : "bad";
  return (
    <div className="qo-back" onMouseDown={close}>
      <div
        className="qo ap or"
        role="dialog"
        aria-modal="true"
        aria-labelledby="or-title"
        // 단계나 빈 곳을 눌러도 초점이 창 안에 남아 Esc가 듣는다 (WebKit은 누른 단추에 초점을 주지 않는다)
        tabIndex={-1}
        onMouseDown={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && close()}
      >
        <header className="ap-head">
          <h2 id="or-title">내 중계 서버 만들기</h2>
          <button type="button" className="ib" aria-label="닫기" title={running ? "만드는 중에는 닫을 수 없어요" : "닫기 (Esc)"} disabled={running} onClick={close}>
            <Close size={16} />
          </button>
        </header>
        {/* 앱 창이 낮으면 여기만 스크롤된다: 머리와 아래 단추는 늘 보인다 */}
        <div className="or-body">
          <p className="or-lead">
            폰이 맥과 다른 Wi-Fi나 LTE에 있을 때는 중계 서버를 거쳐 붙어요. Skein에 들어 있는 기본 서버는 만든 사람의 맥만 받아서, 내
            Cloudflare 계정에 이 맥만 쓰는 중계 서버를 하나 올려요. 처음 한 번만 하면 돼요.
          </p>
          <div className="or-how">
            <ol className="or-steps" onMouseLeave={() => setOver(null)}>
              {OWN_STEPS.map((x, i) => (
                <li
                  key={x.title}
                  className={i === now ? "now" : i < now ? "past" : now < 0 && i === scene ? "sel" : undefined}
                  onMouseEnter={() => setOver(i)}
                >
                  <button
                    type="button"
                    className="or-step"
                    disabled={now >= 0}
                    aria-pressed={pinned === i}
                    onClick={() => setPinned((p) => (p === i ? null : i))}
                  >
                    <span className="or-n">{i < now ? <Check size={12} /> : i + 1}</span>
                    <span className="or-say">
                      <b>{x.title}</b>
                      <span>{x.text}</span>
                    </span>
                  </button>
                </li>
              ))}
            </ol>
            <div className="or-stage" aria-hidden="true">
              <RelayScene key={scene} step={scene} />
            </div>
          </div>
          <ul className="or-checks">
            <CheckRow
              state={nodeState}
              label="Node.js"
              text={
                !ready ? (
                  "확인하는 중…"
                ) : ready.node ? (
                  `${ready.node}이 있어요`
                ) : (
                  <>
                    없어요.{" "}
                    <button type="button" className="or-link" onClick={() => void call("open_url", { url: "https://nodejs.org" }).catch(() => {})}>
                      nodejs.org
                    </button>
                    에서 받거나 터미널에서 <code>brew install node</code>로 깐 뒤{" "}
                    <button type="button" className="or-link" onClick={check}>
                      다시 확인
                    </button>
                  </>
                )
              }
            />
            <CheckRow
              state={netState}
              label="인터넷"
              text={
                !ready ? (
                  "확인하는 중…"
                ) : ready.online ? (
                  "Cloudflare에 닿아요"
                ) : (
                  <>
                    Cloudflare에 닿지 않아요. 인터넷 연결을 본 뒤{" "}
                    <button type="button" className="or-link" onClick={check}>
                      다시 확인
                    </button>
                  </>
                )
              }
            />
            <CheckRow state="ok" label="비용" text="Cloudflare 무료 요금제로 돼요 (하루 10만 요청까지, 넘으면 그날만 멈춰요)" />
            <CheckRow state="ok" label="안전" text="대화 내용은 맥과 폰만 읽어요. 중계 서버도 Cloudflare도 못 읽고, Skein은 Cloudflare 로그인 정보를 저장하지 않아요" />
            <CheckRow state="ok" label="지우기" text="언제든 Cloudflare 대시보드 › Workers에서 skein-relay를 지우면 끝이에요" />
          </ul>
        </div>
        <footer className="or-foot">
          <span className={`or-state${state === "failed" ? " bad" : ""}`}>
            {running && <Spinner size={13} />}
            {running
              ? `${step ?? "시작하는 중"}…`
              : state === "done"
                ? "다 됐어요. 이제 이 맥은 내 중계 서버를 써요"
                : state === "failed"
                  ? err
                  : ready && (!ready.node || !ready.online)
                    ? "빨간 항목을 먼저 해결해 주세요"
                    : (err ?? "")}
          </span>
          {running ? (
            <button type="button" className="pill" onClick={() => void onCancel()}>
              그만두기
            </button>
          ) : state === "done" ? (
            <button type="button" className="pill dark" autoFocus onClick={onClose}>
              닫기
            </button>
          ) : (
            <>
              <button type="button" className="pill ghost" onClick={onClose}>
                닫기
              </button>
              <button type="button" className="pill dark" autoFocus disabled={!ready?.node || !ready.online} onClick={start}>
                {state === "failed" ? "다시 시작" : "시작"}
              </button>
            </>
          )}
        </footer>
      </div>
    </div>
  );
}

/** 체크리스트 한 줄: 준비됐으면 검은 ✓, 아니면 빨간 ✕와 고치는 법, 확인 중이면 도는 고리 */
function CheckRow({ state, label, text }: { state: "ok" | "bad" | "wait"; label: string; text: React.ReactNode }) {
  return (
    <li className={`or-check ${state}`}>
      <span className="or-mark">{state === "ok" ? <Check size={11} /> : state === "bad" ? <Close size={10} /> : <Spinner size={11} />}</span>
      <b>{label}</b>
      <span>{text}</span>
    </li>
  );
}

/** 단계 움짤 (app.css의 .rs): 그림은 단순한 선 · 상자, 움직임은 transform · opacity만 (움직임 끔이면 마지막 장면으로 멈춘다) */
function RelayScene({ step }: { step: number }) {
  const cloud = (
    <svg className="rs-cloud" viewBox="0 0 24 16" width="18" height="12">
      <path d="M6.5 15h12a4.5 4.5 0 0 0 .6-8.96A6 6 0 0 0 7.6 5.5 4.75 4.75 0 0 0 6.5 15z" />
    </svg>
  );
  const cursor = (
    <svg className="rs-cursor" viewBox="0 0 16 16" width="15" height="15">
      <path d="M3 1.5l10 7-4.6 1.1L6.2 14z" />
    </svg>
  );
  const win = (url: string, body: React.ReactNode) => (
    <div className="rs-win">
      <div className="rs-bar">
        <i />
        <i />
        <i />
        <span>{url}</span>
      </div>
      <div className="rs-body">{body}</div>
    </div>
  );
  if (step === 0)
    return (
      <div className="rs s1">
        {win(
          "dash.cloudflare.com/login",
          <>
            <div className="rs-brand">{cloud}Cloudflare</div>
            <div className="rs-field f1">
              <span />
            </div>
            <div className="rs-field f2">
              <span />
            </div>
            <div className="rs-btn">
              Log in
              {cursor}
            </div>
          </>,
        )}
      </div>
    );
  if (step === 1)
    return (
      <div className="rs s2">
        {win(
          "dash.cloudflare.com/oauth2",
          <>
            <div className="rs-brand">{cloud}권한을 허락할까요?</div>
            <div className="rs-perm p1">
              <Check size={10} /> 계정 읽기
            </div>
            <div className="rs-perm p2">
              <Check size={10} /> Workers 올리기
            </div>
            <div className="rs-btn">
              Allow
              {cursor}
            </div>
          </>,
        )}
        <span className="rs-ok">
          <Check size={13} />
        </span>
      </div>
    );
  if (step === 2)
    return (
      <div className="rs s3">
        {win(
          "Skein",
          <>
            <div className="rs-brand">{cloud}skein-relay</div>
            <div className="rs-prog">
              <span />
            </div>
            <div className="rs-swap">
              <span className="a">올리는 중…</span>
              <span className="b">
                <Check size={11} /> 이 맥만 허락했어요
              </span>
            </div>
          </>,
        )}
      </div>
    );
  return (
    <div className="rs s4">
      <div className="rs-pair">
        <svg className="rs-mac" viewBox="0 0 48 34" width="56" height="40">
          <rect x="7" y="3" width="34" height="22" rx="2.5" />
          <path d="M2 29h44l-3 3H5z" />
        </svg>
        <div className="rs-line">
          <i />
          <i />
          <i />
        </div>
        <svg className="rs-phone" viewBox="0 0 22 38" width="24" height="40">
          <rect x="1.5" y="1.5" width="19" height="35" rx="4" />
          <circle className="rs-live" cx="11" cy="19" r="3" />
        </svg>
      </div>
      <div className="rs-swap tags">
        <span className="a">같은 Wi-Fi에서 한 번 열기</span>
        <span className="b">그 뒤로는 LTE에서도</span>
      </div>
    </div>
  );
}

export function ago(sec: number) {
  const d = Math.max(0, Date.now() / 1000 - sec);
  if (d < 60) return "방금";
  if (d < 3600) return `${Math.floor(d / 60)}분 전`;
  if (d < 86400) return `${Math.floor(d / 3600)}시간 전`;
  return `${Math.floor(d / 86400)}일 전`;
}

/** 폰을 등록할 QR (맥 주소·포트·공개 열쇠·5분 동안 한 번 쓰는 코드). 등록되면 부모가 닫는다 */
export function PairQR({
  onClose,
  replaces,
  anywhere,
}: {
  onClose: () => void;
  /** 이미 등록된 폰 (새로 등록하면 지워진다) */
  replaces?: string;
  /** 중계를 써서 같은 Wi-Fi가 아니어도 된다 */
  anywhere?: boolean;
}) {
  const [cells, setCells] = useState<boolean[][] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [left, setLeft] = useState(300);
  const [round, setRound] = useState(0);
  useEffect(() => {
    let alive = true;
    setCells(null);
    setErr(null);
    setLeft(300);
    call<string>("mobile_pair")
      .then(async (text) => {
        const { encode } = await import("uqr");
        if (alive) setCells(encode(text, { ecc: "M", border: 2 }).data);
      })
      .catch((e) => alive && setErr(String(e)));
    const t = setInterval(() => setLeft((n) => Math.max(0, n - 1)), 1000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [round]);
  const n = cells?.length ?? 0;
  const path = cells?.flatMap((row, y) => row.map((on, x) => (on ? `M${x} ${y}h1v1h-1z` : ""))).join("") ?? "";
  return (
    <div className="set-qr">
      <div className={`set-qr-code${left === 0 ? " old" : ""}`}>
        {cells ? (
          <svg viewBox={`0 0 ${n} ${n}`} shapeRendering="crispEdges" role="img" aria-label="폰 등록 QR">
            <rect width={n} height={n} fill="#fff" />
            <path d={path} fill="#111" />
          </svg>
        ) : (
          <span>{err ?? "만드는 중…"}</span>
        )}
      </div>
      <div className="set-qr-text">
        <b>폰의 Skein 앱에서 「QR 찍기」를 누르고 이 QR을 찍어 주세요</b>
        <span>
          {anywhere ? "같은 Wi-Fi가 아니어도 돼요 (밖에서는 중계 서버를 거쳐요)." : "폰과 맥이 같은 Wi-Fi에 있어야 해요."} QR은 한 번만 쓸 수 있어요.
        </span>
        {replaces && <span>폰은 한 대만 등록돼요. 새 폰을 등록하면 지금 등록된 「{replaces}」는 지워져요.</span>}
        <span>{left > 0 ? `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")} 뒤에 만료돼요` : "만료됐어요"}</span>
        <span className="set-qr-btns">
          {left === 0 && (
            <button type="button" className="set-btn" onClick={() => setRound((r) => r + 1)}>
              다시 띄우기
            </button>
          )}
          <button type="button" className="set-btn" onClick={onClose}>
            닫기
          </button>
        </span>
      </div>
    </div>
  );
}
