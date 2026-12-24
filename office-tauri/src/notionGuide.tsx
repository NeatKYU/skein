// 설정 → 할 일의 움직이는 안내 (노션 링크 · 크롬 확장 · Jira 토큰) (2026-12-23 「깔끔한 gif로 만들어줄 수 있나」: 찍은 화면 GIF 대신 그린 그림).
// 진짜 화면에서 누를 곳만 또렷하게 두고 나머지는 회색 줄이다. 움직이는 것은 transform · opacity뿐이고,
// 움직임을 끄면(`:root.still`) 다 누른 마지막 모습으로 멈춘다 (app.css의 `.np-*`).
import { ClaudeMark, NotionMark } from "./brandIcons";
import { ChromeIcon, LinkIcon, More, PuzzleIcon, TableIcon } from "./icons";

const Cursor = ({ name }: { name: string }) => (
  <svg className={`np-cursor ${name}`} width="24" height="24" viewBox="0 0 24 24" aria-hidden="true">
    <path d="M5 3l14 8-6.2 1.5L9.5 19z" fill="#111" stroke="#fff" strokeWidth="1.5" strokeLinejoin="round" />
  </svg>
);
const Bones = ({ widths }: { widths: number[] }) => (
  <>
    {widths.map((w, i) => (
      <i key={i} className="np-bone" style={{ width: w }} />
    ))}
  </>
);

/** 크롬 웹 스토어에서 「Chrome에 추가」를 누른다 */
export function StoreGuide() {
  return (
    <div className="np np-store" role="img" aria-label="크롬 웹 스토어의 Claude에서 Chrome에 추가를 누르는 그림">
      <div className="np-bar">
        <ChromeIcon size={15} />
        <span className="np-address" />
        <PuzzleIcon size={15} />
      </div>
      <div className="np-app">
        <span className="np-app-icon">
          <ClaudeMark size={32} />
        </span>
        <span className="np-app-name">
          <b>Claude</b>
          <Bones widths={[130, 86]} />
        </span>
        <span className="np-add">Chrome에 추가</span>
      </div>
      <div className="np-lines">
        <Bones widths={[270, 220]} />
      </div>
      <Cursor name="np-to-add" />
    </div>
  );
}

/** 노션 왼쪽 목록에서 업무 표를 열고, 오른쪽 위의 링크 단추를 누른다 */
export function LinkGuide() {
  const rows: [number, string][] = [
    [132, "work"],
    [96, "todo"],
    [150, "work"],
    [112, "todo"],
  ];
  return (
    <div className="np np-link" role="img" aria-label="노션에서 업무 표를 열고 오른쪽 위의 링크 단추를 눌러 복사하는 그림">
      <div className="np-side">
        <span className="np-side-head">
          <NotionMark size={15} />
          <Bones widths={[54]} />
        </span>
        <span className="np-item">
          <Bones widths={[84]} />
        </span>
        <span className="np-item np-item-on">
          <TableIcon size={14} />
          <span>업무 표</span>
        </span>
        <span className="np-item">
          <Bones widths={[66]} />
        </span>
        <span className="np-item">
          <Bones widths={[92]} />
        </span>
      </div>
      <div className="np-page">
        <div className="np-top">
          <Bones widths={[70]} />
          <span className="grow" />
          <Bones widths={[30]} />
          <span className="np-copy">
            <LinkIcon size={16} />
          </span>
          <More size={15} />
        </div>
        <span className="np-tip">링크 복사됨</span>
        <div className="np-table">
          <b>업무 표</b>
          {rows.map(([w, k], i) => (
            <span key={i} className="np-row">
              <i className="np-bone" style={{ width: w }} />
              <span className="grow" />
              <i className="np-face" />
              <i className={`np-chip ${k}`} />
            </span>
          ))}
        </div>
      </div>
      <Cursor name="np-to-link" />
    </div>
  );
}

/** Atlassian에서 API 토큰을 만들고 복사한다 (옆의 「범위가 있는 토큰」이 아니라 왼쪽 것) */
export function TokenGuide() {
  return (
    <div className="np np-token" role="img" aria-label="Atlassian에서 API 토큰 만들기를 누르고 나온 토큰을 복사하는 그림">
      <div className="np-lines">
        <b>API 토큰</b>
        <Bones widths={[250]} />
        <span className="np-makes">
          <span className="np-make">API 토큰 만들기</span>
          <span className="np-make-not">
            <Bones widths={[96]} />
          </span>
        </span>
        <Bones widths={[290, 210]} />
      </div>
      <div className="np-made">
        <b>토큰을 복사하세요</b>
        <span className="np-secret">
          <i>••••••••••••••••••</i>
          <span className="np-take">복사</span>
        </span>
      </div>
      <Cursor name="np-to-token" />
    </div>
  );
}
