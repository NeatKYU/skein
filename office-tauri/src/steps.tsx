// 진행 단계 링 (설정 › 실험실 › 진행 단계 보기, 2026-12-30, 캔버스 「Skein 시안 모음」 › 진행 단계 링의 시안 2 조각 링):
// 에이전트가 여러 단계로 나눈 일을 하는 동안 상태 링을 단계 수만큼 나누고 지금 단계까지 채운다. 단계는 키퍼가 화면에서 읽는다 (Rust `steps.rs`).
import { useSettings } from "./settings";
import type { Desk, Step } from "./types";

/** 링에 그릴 단계. 실험실에서 켰고 일하는 중 · 허락 기다림일 때만 (그 밖에는 상태 링 그대로) */
export function useStep(d: Pick<Desk, "status" | "step">): Step | null {
  const on = useSettings().labSteps;
  return on && (d.status === "working" || d.status === "blocked") ? (d.step ?? null) : null;
}

export const stepText = (s: Step) => `${s.at}/${s.of} ${s.what}`;

/** 이보다 많으면 조각이 붙어 보여서 이어진 링으로 (끊긴 점선은 「뒤에서 도는 일」의 링이다) */
const CUTS = 12;

/** size = 상태 링의 지름, rw = 선 굵기, out = 링이 동그라미 바깥에 있으면 그만큼 */
export function StepRing({ step, size, rw, out = 0 }: { step: Step; size: number; rw: number; out?: number }) {
  const full = size + out * 2;
  const m = full / 2;
  const r = (full - rw) / 2;
  const round = 2 * Math.PI * r;
  const one = round / step.of;
  // 조각이 많아지면 틈도 같이 좁힌다 (조각의 3할까지, 1.3px보다 좁아지지는 않게)
  const gap = Math.max(1.3, Math.min(Math.max(rw * 1.15, full * 0.075), one * 0.3));
  return (
    <svg className="step-ring" width={full} height={full} viewBox={`0 0 ${full} ${full}`} style={{ left: -out, top: -out }} aria-hidden="true">
      <g fill="none" stroke="var(--ring)" strokeWidth={rw} transform={`rotate(-90 ${m} ${m})`}>
        {step.of <= CUTS ? (
          Array.from({ length: step.of }, (_, i) => (
            <circle
              key={i}
              cx={m}
              cy={m}
              r={r}
              className={i < step.at ? undefined : "left"}
              strokeDasharray={`${one - gap} ${round - one + gap}`}
              strokeDashoffset={-(i * one + gap / 2)}
            />
          ))
        ) : (
          <>
            <circle cx={m} cy={m} r={r} className="left" />
            <circle cx={m} cy={m} r={r} strokeLinecap="round" strokeDasharray={`${(round * (step.at - 0.5)) / step.of} ${round}`} />
          </>
        )}
      </g>
    </svg>
  );
}
