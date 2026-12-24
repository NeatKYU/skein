// 크롬에 열린 노션 화면에서 읽고 상태를 바꾼다 (notion.rs가 `await (이 파일)(할 일, 값)`으로 부른다).
// 돌려주는 것은 줄들이고 한 줄이 JSON 배열 하나다. 크롬 도구가 긴 글(천 자)과 긴 목록(백 개)을 잘라서, 줄을 구백 자까지 묶어 보내고
// 마지막에 줄 수를 붙인다 (받는 쪽이 다 왔는지 본다).
// 화면 글(「더 불러오기」 …)은 말에 따라 달라서 모양으로 찾고, 어쩔 수 없는 것만 한국어 · 영어로 적는다.
// 누르는 것: 접힌 것 펼치기 · 더 불러오기 · 보기 탭 · (set일 때만) 상태 고르기. 그 밖에는 아무것도 안 바꾼다.
async (op, arg) => {
  const pack = (rows) => {
    const out = [];
    for (const r of [...rows, JSON.stringify(["end", rows.length])]) {
      if (out.length && out[out.length - 1].length + r.length < 900) out[out.length - 1] += "\n" + r;
      else out.push(r);
    }
    return out;
  };
  return pack(await (async () => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (f, ms = 12000) => {
    for (const end = Date.now() + ms; Date.now() < end; await wait(120)) {
      const v = f();
      if (v) return v;
    }
    return null;
  };
  // 주소의 ? 뒤는 뺀다 (서명 · 열쇠가 들어 있을 수 있다)
  const clean = (s) => (s || "").replace(/[\u0000-\u0008\u200b\ufeff]/g, "").replace(/(https?:\/\/[^\s?]+)\?[^\s#]*/g, "$1").trim();
  const lines = (e) => (e?.innerText || "").split("\n").map(clean).filter(Boolean);
  const row = (...a) => JSON.stringify(a);
  /** 긴 글은 나눠 보낸다: 이어지는 조각은 "+" */
  const long = (kind, text, ...rest) => {
    // 앞의 빈칸은 들여쓰기다
    const parts = (text.match(/^ */)[0] + clean(text)).match(/[\s\S]{1,600}/g) || [""];
    return parts.map((p, i) => row(i ? "+" : kind, p, ...(i ? [] : rest)));
  };
  const leaf = (e) => /^\d[\d,]*$/.test(e) && Number(e.replace(/,/g, ""));
  const name = (t) => {
    let e = t;
    while (e && !lines(e).length) e = e.parentElement;
    return lines(e).pop() || "";
  };

  // ── 어디에 있나 ──
  // 업무 페이지: 속성 줄이 있다. 읽기만 되는 페이지에는 property-value 표시가 없어서 본문이 같이 있는지로도 본다
  const isPage = () => document.querySelector("main [role=row] [data-testid=property-value]") || (document.querySelector("main [role=row]") && document.querySelector(".notion-page-content"));
  const onTable = op === "table" || op === "list";
  const at = await until(() => {
    if (document.querySelector('input[type="email"]') || /\/login/.test(location.pathname)) return "login";
    if (!/(^|\.)notion\.(com|so|site)$/.test(location.hostname)) return "away";
    // 업무 페이지 안에 다른 표가 들어 있어도 페이지다
    if (!onTable && op !== "where" && isPage()) return "page";
    if (document.querySelector(".notion-collection-view-body [aria-expanded], .notion-collection-item")) return "table";
    if (isPage()) return "page";
    return document.querySelector(".notion-sidebar-container, .notion-sidebar") && op === "where" ? "in" : null;
  }, op === "where" ? 9000 : 14000);
  if (op === "where" || at === "login" || at === "away" || !at) return [row("at", at || "none")];
  const title = clean(document.title.replace(/^\(\d+\+?\)\s*/, "").replace(/\s*\|\s*Notion$/, "").split(" | ")[0]);

  // ── 업무 표 ──
  const scroller = () => [...document.querySelectorAll(".notion-scroller")].filter((s) => s.querySelector("main, .notion-collection-view-body, .notion-page-content")).sort((a, b) => b.scrollHeight - a.scrollHeight)[0] || document.scrollingElement;
  /** 묶음(담당자)들: 이름 · 펼침 단추 · 묶음 상자 */
  const groups = () => {
    const body = document.querySelector(".notion-collection-view-body");
    // 묶음 머리에는 여닫는 단추 셋이 나란히 있다: 화살표(글자 없음) · 이름 · 옵션(글자 없음)
    const l = [...(body?.querySelectorAll("[aria-expanded]") || [])].filter((t) => !t.closest(".notion-collection-item, .notion-table-view-header-cell"));
    const found = new Map();
    l.forEach((t, i) => {
      const n = l[i + 1] && !lines(t).length && lines(l[i + 1]).pop();
      if (!n || !l[i + 2] || lines(l[i + 2]).length || name(l[i + 2]) !== n || name(t) !== n) return;
      const near = Math.abs(t.getBoundingClientRect().top - l[i + 1].getBoundingClientRect().top) < 16;
      if (near && !/^[\d,]+(\/[\d,]+)?%?$/.test(n) && !found.has(n)) found.set(n, t);
    });
    const heads = [...found.values()];
    return [...found].map(([n, t]) => {
      let box = t;
      while (box.parentElement && box.parentElement !== body && !heads.some((h) => h !== t && box.parentElement.contains(h))) box = box.parentElement;
      return { name: n, toggle: t, box };
    });
  };
  /** 사람 묶음인가: 이름 앞에 동그란 얼굴이 있다 (상태 묶음의 점은 작다) */
  const person = (g) =>
    [...(g.toggle.parentElement?.parentElement?.querySelectorAll("*") || [])].some((e) => {
      const w = e.getBoundingClientRect().width;
      return w >= 14 && w <= 40 && /^(50|100)%$/.test(getComputedStyle(e).borderRadius) && !e.closest(".notion-collection-item");
    });
  const tabs = () => [...document.querySelectorAll("[role=tab]")];
  /** 끝까지 내려가며 본다. f가 참을 돌려주면 멈춘다 */
  const sweep = async (f) => {
    const s = scroller();
    s.scrollTop = 0;
    await wait(250);
    for (let i = 0; i < 60; i++) {
      const got = await f();
      if (got) return got;
      const y = s.scrollTop;
      s.scrollTop = y + Math.max(300, s.clientHeight * 0.8);
      await wait(180);
      if (s.scrollTop === y) break;
    }
    return f();
  };
  const cells = (r) => [...r.querySelectorAll("[data-col-index]")].map((c) => lines(c));
  const columns = (box) => {
    const out = [];
    for (const h of box.querySelectorAll(".notion-table-view-header-cell")) {
      const n = lines(h)[0];
      if (!n || out.includes(n)) break;
      out.push(n);
    }
    return out;
  };

  // ── 칸반 ── 카드에는 값만 있고 칸 이름이 없다: 상태는 카드가 놓인 칸으로, 사람은 이름 앞의 동그란 얼굴로 안다
  const board = () => document.querySelector(".notion-board-view");
  /** 동그란 얼굴 뒤의 이름들 */
  const faces = (box) => {
    const out = [];
    for (const e of box.querySelectorAll("*")) {
      const w = e.getBoundingClientRect().width;
      if (w < 14 || w > 40 || !/^(50|100)%$/.test(getComputedStyle(e).borderRadius) || e.closest(".notion-record-icon, button, [role=button] svg")) continue;
      // 사진이 없으면 얼굴 자리에 이름 첫 글자가 있다
      const own = lines(e).length;
      let up = e;
      while (up !== box && lines(up).length <= own) up = up.parentElement;
      const n = lines(up)[own];
      if (n && !out.includes(n)) out.push(n);
    }
    return out;
  };
  /** 칸(가로 자리로)과 묶음 상자마다 [칸, 하위 묶음] 이름. 내리면 머리글이 화면 위에 붙으면서 제자리에서 사라져서 처음 본 것을 기억한다 */
  const columnOf = new Map();
  const placeOf = new Map();
  /** 지금 그려진 카드들 */
  const cards = () => {
    const b = board();
    if (!b) return { list: [], faces: [] };
    const inside = ".notion-collection-item, .notion-board-group";
    const heads = [...b.querySelectorAll("*")].filter((e) => !e.children.length && !e.closest(inside) && clean(e.textContent));
    const folds = [...b.querySelectorAll("[aria-expanded]")].filter((e) => !e.closest(inside) && !e.getAttribute("aria-haspopup") && !lines(e).length);
    /** 하위 묶음 이름: 여닫는 화살표 바로 뒤의 글자 */
    const subs = folds.map((f) => [f, heads.find((h) => f.compareDocumentPosition(h) & 4)]).filter((x) => x[1]);
    const sub = (box) => clean(subs.filter(([f]) => f.compareDocumentPosition(box) & 4).pop()?.[1].textContent);
    const tops = heads.filter((h) => !folds.some((f) => f.compareDocumentPosition(h) & 4));
    const column = (box) => {
      const r = box.getBoundingClientRect();
      const key = Math.round(r.left);
      if (!columnOf.get(key)?.name) {
        const here = tops.filter((h) => ((x) => x >= r.left - 4 && x < r.right)(h.getBoundingClientRect().left)).map((h) => clean(h.textContent));
        columnOf.set(key, { name: here.find((t) => leaf(t) === false) || "", count: leaf(here.find((t) => leaf(t) !== false) || "") || 0 });
      }
      return columnOf.get(key).name;
    };
    const list = [];
    for (const g of b.querySelectorAll(".notion-board-group")) {
      if (!placeOf.get(g)?.[0]) placeOf.set(g, [column(g), sub(g)]);
      const [col, under] = placeOf.get(g);
      for (const c of g.querySelectorAll(".notion-collection-item[data-block-id]")) {
        const l = lines(c);
        const t = clean(c.querySelector("[data-content-editable-leaf]")?.textContent) || l[0] || "";
        const who = faces(c);
        const i = l.indexOf(t);
        list.push({ id: c.dataset.blockId, title: t, col, under, who, rest: l.filter((x, k) => k !== i && !who.includes(x) && !(x.length === 1 && who.some((w) => w[0] === x))) });
      }
    }
    return { list, faces: list.length ? faces(b) : [] };
  };
  /** 칸반을 끝까지: 접힌 하위 묶음을 펼치고 「더 불러오기」를 누르며 카드를 모은다 */
  const allCards = async (skip = []) => {
    const got = new Map();
    const who = new Set();
    const shut = () => [...board().querySelectorAll("[aria-expanded=false]")].filter((e) => !e.getAttribute("aria-haspopup") && !e.closest(".notion-collection-item") && !lines(e).length);
    for (const e of shut().slice(0, 30)) (e.click(), await wait(150));
    const grab = () => {
      const c = cards();
      for (const x of c.list) got.set(x.id, x);
      c.faces.forEach((n) => who.add(n));
    };
    const more = () => [...board().querySelectorAll("[role=button]")].filter((b) => !b.closest(".notion-collection-item") && /^(더 불러오기|load more|\d+개 더 (보기|불러오기)|(load )?\d+ more)$/i.test(lines(b).join(" ")));
    const end = Date.now() + 26000;
    for (let pass = 0; pass < 12 && Date.now() < end; pass++) {
      await sweep(async () => (await wait(120), grab()));
      const b = more();
      const n = got.size;
      if (!b.length) break;
      for (const x of b) (x.click(), await wait(400));
      await wait(900);
      grab();
      if (got.size === n) break;
    }
    // 칸 머리의 수와 견준다 (끝난 칸은 빼고)
    const open = (n) => !skip.includes(n);
    const want = [...columnOf.values()].filter((c) => open(c.name)).reduce((n, c) => n + c.count, 0);
    const list = [...got.values()];
    return { list, faces: [...who], short: Math.max(0, want - list.filter((x) => open(x.col)).length) };
  };

  if (op === "table") {
    if (at !== "table") return [row("at", at)];
    const people = new Set();
    const boards = [];
    const byPerson = () => {
      if (board()) return boards.push(new URLSearchParams(location.search).get("v") || "") && false;
      return groups().some(person);
    };
    const asBoard = async (view) => {
      const all = await allCards();
      const who = new Set([...all.list.flatMap((x) => x.who), ...all.faces]);
      return { who, rows: [row("at", at), row("name", title), row("view", view), row("board"), row("first", all.list[0]?.id || null), ...[...who].map((p) => row("who", p))] };
    };
    // 칸반의 링크를 붙여 넣었으면 그 칸반을 읽는다 (12-24 「칸반보드도 설정할 수 있으면」. 그 전에는 담당자별 표가 있으면 늘 표를 골랐다).
    // 카드에 담당자가 안 보이면 예전처럼 표를 찾아본다
    const here = (await until(board, 1500)) && (await asBoard(new URLSearchParams(location.search).get("v") || ""));
    if (here && here.who.size) return here.rows;
    if (!(await until(byPerson, 3000))) {
      // 담당자별로 묶은 보기를 찾는다 (링크를 어느 보기에서 복사했든 되게)
      for (const n of tabs().filter((t) => t.getAttribute("aria-selected") !== "true").map(name)) {
        tabs().find((t) => name(t) === n)?.click();
        await wait(700);
        if (await until(byPerson, 2500)) break;
      }
    }
    let first = null;
    let cols = [];
    if (!byPerson() && boards.length) {
      // 담당자별로 묶은 표가 없으면 칸반으로 (붙여 넣은 링크가 칸반이면 그것부터)
      if (here) return here.rows;
      const home = boards.find(Boolean) || "";
      for (const n of [null, ...tabs().map(name)]) {
        if (n !== null) (tabs().find((t) => name(t) === n)?.click(), await wait(1500));
        if (!board() || (home && new URLSearchParams(location.search).get("v") !== home)) continue;
        return (await asBoard(home)).rows;
      }
    }
    await sweep(() => {
      for (const g of groups()) if (person(g)) people.add(g.name);
      const r = document.querySelector(".notion-collection-item[data-block-id]");
      if (r && !first) {
        first = r.dataset.blockId;
        cols = columns(document.querySelector(".notion-collection-view-body"));
      }
    });
    return [row("at", at), row("name", title), row("view", new URLSearchParams(location.search).get("v") || ""), row("first", first), row("cols", ...cols), ...[...people].map((p) => row("who", p))];
  }

  if (op === "list") {
    if (at !== "table") return [row("at", at)];
    if (await until(board, 1500)) {
      const done = [...arg.done, "완료", "Complete", "Done"];
      const all = await allCards(done);
      const keep = all.list.filter((x) => [x.col, x.under, ...x.who].includes(arg.who) && ![x.col, x.under, ...x.rest].some((v) => done.includes(v)));
      const known = all.list.some((x) => x.who.length) || all.faces.includes(arg.who);
      if (!known && all.list.length) return [row("at", at), row("noface")];
      return [row("at", at), row("name", title), row("count", keep.length, keep.length + all.short, false), ...keep.map((x) => row("card", x.id, x.title.slice(0, 200), x.col, x.under, ...x.rest.map((v) => v.slice(0, 120)).slice(0, 8)))];
    }
    const mine = () => groups().find((g) => g.name === arg.who);
    let g = await sweep(mine);
    if (!g) {
      // 지금 보기가 담당자별로 묶이지 않았다: 다른 보기 탭을 차례로
      for (const n of tabs().filter((t) => t.getAttribute("aria-selected") !== "true").map(name)) {
        tabs().find((t) => name(t) === n)?.click();
        await wait(1500);
        if ((g = await sweep(mine))) break;
      }
    }
    if (!g) return [row("at", at), row("missing", arg.who)];
    if (g.toggle.getAttribute("aria-expanded") === "false") {
      g.toggle.click();
      await until(() => mine()?.box.querySelector(".notion-collection-item"), 6000);
    }
    const s = scroller();
    const got = new Map();
    let cols = [];
    let total = null;
    let titleAt = -1;
    const grab = () => {
      const b = mine()?.box;
      if (!b) return;
      if (!cols.length) cols = columns(b);
      for (const r of b.querySelectorAll(".notion-collection-item[data-block-id]")) {
        const c = cells(r);
        if (titleAt < 0) titleAt = [...r.querySelectorAll("[data-col-index]")].findIndex((x) => x.querySelector(".notion-record-icon"));
        if (c.length && c.some((x) => x.length)) got.set(r.dataset.blockId, c);
      }
      // 바닥의 「완료 528/550」
      for (const e of b.querySelectorAll("*")) {
        const m = !e.children.length && !e.closest(".notion-collection-item") && /^(\d[\d,]*)\/(\d[\d,]*)$/.exec(e.textContent.trim());
        if (m) total = [leaf(m[1]), leaf(m[2])];
      }
    };
    const more = () => [...(mine()?.box.querySelectorAll("[role=button]") || [])].reverse().find((b) => !b.closest(".notion-collection-item") && /^(더 불러오기|load more)$/i.test(lines(b).join(" ")));
    const open = () => [...got.values()].filter((c) => !c.some((x) => x.length === 1 && arg.done.includes(x[0]))).length;
    const enough = () => total && open() >= total[1] - total[0];
    /** 화면에 새로 나온 줄이 다 그려질 때까지 (그리기 전에 지나가면 빠진다) */
    const settle = async () => {
      let n = -1;
      for (let same = 0, i = 0; same < 3 && i < 20; i++) {
        await wait(90);
        grab();
        const now = got.size + (mine()?.box.querySelectorAll(".notion-collection-item").length || 0) * 1000;
        same = now === n ? same + 1 : 0;
        n = now;
      }
    };
    const end = Date.now() + 26000;
    let left = false;
    // 표 바닥의 셈과 안 맞으면 처음부터 한 번 더 훑는다
    for (let pass = 0; pass < 3 && Date.now() < end && !(pass && (enough() || !total)); pass++) {
      if (pass) await sweep(mine);
      await settle();
      while (Date.now() < end) {
        const b = more();
        if (b && b.getBoundingClientRect().top < innerHeight) {
          await settle();
          // 다 끝난 일만 남았으면 더 부르지 않는다
          left = !enough();
          if (!left) break;
          const n = got.size;
          b.click();
          await until(() => (grab(), got.size > n), 5000);
          if (got.size === n) break;
          left = false;
          continue;
        }
        const bottom = mine()?.box.getBoundingClientRect().bottom ?? innerHeight + 1;
        if (!b && bottom > 0 && bottom < innerHeight) break;
        const y = s.scrollTop;
        s.scrollTop = y + Math.max(240, innerHeight * 0.5);
        await settle();
        if (s.scrollTop === y) break;
      }
      if (enough()) break;
    }
    const expect = total ? total[1] - total[0] : -1;
    const keep = [...got].filter(([, c]) => !c.some((x) => x.length === 1 && arg.done.includes(x[0])) || arg.keep.length === 0);
    return [
      row("at", at),
      row("name", title),
      row("count", keep.length, expect, left),
      row("cols", ...cols),
      row("titlecol", titleAt),
      ...keep.map(([id, c]) => row("row", id, ...c.map((x) => x.join("\n").slice(0, 160))).slice(0, 940)),
    ];
  }

  // ── 업무 하나 ──
  if (at !== "page") return [row("at", at)];
  const props = () => [...document.querySelectorAll("main [role=row]")].map((r) => lines(r)).filter((l) => l.length);
  const propRow = (n) => [...document.querySelectorAll("main [role=row]")].find((r) => lines(r)[0] === n);
  const talk = () => document.querySelector(".notion-page-view-discussion");
  const pics = () =>
    [...document.querySelectorAll(".notion-page-content img, .notion-page-view-discussion img")].filter(
      (i) => i.naturalWidth >= 100 && i.getBoundingClientRect().width > 44 && !i.closest(".notion-record-icon, .notion-emoji"),
    );
  const films = () => [...document.querySelectorAll(".notion-page-content video, .notion-page-view-discussion video")];

  /** 단추 가운데 글자가 맞는 것을 누른다 (접힌 것 펼치기) */
  const press = async (re, where) => {
    const b = [...(where?.querySelectorAll("[role=button]") || [])].filter((x) => re.test(lines(x).pop() || "")).pop();
    if (b) (b.click(), await wait(700));
  };
  const moreProps = () => press(/^(속성 \d+개 더 보기|\d+ more propert(y|ies))$/i, document.querySelector("main"));

  /** 관계 칸 · 댓글 · 본문은 조금씩 늦게 온다: 1초 동안 그대로일 때까지 */
  const still = async (ms) => {
    let was = "";
    for (let same = 0, end = Date.now() + ms; same < 4 && Date.now() < end; await wait(250)) {
      const now = [props().join().length, talk()?.innerText.length, document.querySelectorAll(".notion-page-content [data-block-id]").length].join();
      same = now === was ? same + 1 : 0;
      was = now;
    }
  };

  if (op === "props") (await still(6000), await moreProps(), await still(3000));
  if (op === "props") return [row("at", at), ...props().map((l) => row("prop", ...l.map((x) => x.slice(0, 160)).slice(0, 8)))];

  if (op === "page") {
    const s = scroller();
    // 접힌 것 펼치기: 속성 더 보기 · 예전 댓글 · 토글 (체크 칸은 건드리지 않는다)
    await until(() => document.querySelector(".notion-page-content"), 5000);
    if (arg.talks) await until(talk, 8000);
    await still(8000);
    await moreProps();
    await press(/^(추가 \d+개|(show )?\d+ more( comments| replies)?)$/i, talk());
    for (let i = 0, was = 0; i < 20; i++) {
      const re = /^(답글( \d+개)? 보기|(view |show )?(\d+ )?repl(y|ies))$/i;
      const n = [...(talk()?.querySelectorAll("[role=button]") || [])].filter((x) => re.test(lines(x).pop() || "")).length;
      if (!n || n === was) break;
      was = n;
      await press(re, talk());
    }
    for (let i = 0; i < 3; i++) {
      const shut = [...document.querySelectorAll(".notion-page-content .notion-toggle-block [aria-expanded=false][role=button]")];
      if (!shut.length) break;
      shut.slice(0, 30).forEach((b) => b.click());
      await wait(600);
    }
    // 그림은 보여야 받아 온다
    for (let i = 0; i < 40; i++) {
      const y = s.scrollTop;
      s.scrollTop = y + s.clientHeight * 0.9;
      await wait(120);
      if (s.scrollTop === y) break;
    }
    await until(() => [...document.querySelectorAll(".notion-page-content img, .notion-page-view-discussion img")].every((i) => i.complete), 6000);
    await still(4000);
    const p = pics();
    const v = films();
    const out = [row("at", at), row("title", title.slice(0, 300)), ...props().map((l) => row("prop", ...l.map((x) => x.slice(0, 160)).slice(0, 8)))];
    for (const b of document.querySelectorAll(".notion-page-content [data-block-id]")) {
      const kind = /notion-([a-z_]+)-block/.exec(b.className)?.[1] || "";
      const own = (e) => e.closest("[data-block-id]") === b;
      let text = "";
      const walk = document.createTreeWalker(b, NodeFilter.SHOW_TEXT);
      while (walk.nextNode()) if (own(walk.currentNode.parentElement)) text += walk.currentNode.data;
      // 줄바꿈은 적힌 그대로
      text = text.split("\n").map(clean).filter(Boolean).join("\n");
      // 목록 안의 것은 두 칸씩 들인다
      let pad = "";
      for (let e = b.parentElement?.closest("[data-block-id]"); e; e = e.parentElement?.closest("[data-block-id]")) if (/notion-(to_do|bulleted_list|numbered_list|toggle)-block/.test(e.className)) pad += "  ";
      if (kind === "code") {
        const code = b.querySelector("[data-content-editable-leaf]")?.textContent.replace(/\n+$/, "") || text;
        out.push(row("body", "```"), ...code.split("\n").flatMap((x) => long("body", x.replace(/^```$/, "` ` `") || " ")), row("body", "```"));
        continue;
      }
      if (kind === "table") {
        for (const r of b.querySelectorAll("tr")) out.push(...long("body", "| " + [...r.cells].map((c) => clean(c.textContent).replace(/ \| /g, " / ") || " ").join(" | ")));
        continue;
      }
      const img = p.findIndex((i) => own(i));
      const film = v.findIndex((i) => own(i));
      const box = kind === "to_do" ? [...b.querySelectorAll("input[type=checkbox], [role=checkbox]")].find(own) : null;
      const mark = { header: "# ", sub_header: "## ", sub_sub_header: "### ", bulleted_list: "- ", numbered_list: "1. ", quote: "> ", toggle: "- " }[kind] || (box ? (box.checked || box.getAttribute("aria-checked") === "true" ? "- [x] " : "- [ ] ") : "");
      if (img >= 0) out.push(row("img", img, "body", `${b.dataset.blockId}`));
      if (film >= 0) out.push(row("film", film, "body", `${b.dataset.blockId}`, Math.round(v[film].duration || 0)));
      if (img < 0 && film < 0 && /^(image|video|file|pdf|embed|audio|figma|loom|bookmark|link_preview|external_object_instance)$/.test(kind)) {
        const a = b.querySelector("a[href^=http], iframe[src^=http]");
        out.push(row("cant", kind, clean(a?.href || a?.src || text).slice(0, 300)));
      } else if (text && !/^(table_of_contents|breadcrumb)$/.test(kind)) out.push(...text.split("\n").flatMap((x, i) => long("body", pad + (i ? "" : mark) + x)));
    }
    // 댓글: 칸 하나가 묶음(댓글과 그 답글들)이고, 날짜마다 댓글이 하나다. 글은 글 칸에서 가져온다.
    // 그 밖의 글자는 대부분 우리 것이 아니다: 얼굴의 첫 글자 · 「1 답글 보기」의 1 · 「New」 · 「(편집됨)」 · 답글 입력칸의 내 얼굴
    const t = talk();
    if (t) {
      const skip = /^(열기|회신|해결|리액션 추가|추가 작업|답글 보기|답글 숨기기|접기|new|open|reply|resolve|add reaction|more actions|view replies|hide replies|댓글 추가.*|add a comment.*)$/i;
      const when = /^(\d+월 \d+일|[A-Z][a-z]{2} \d+|오늘|어제|방금|\d+(초|분|시간|일|주|개월|년)( 전)?$|today|yesterday|just now|\d+ ?(s|m|h|d|w|mo|y)( ago)?$|\d{4}(년|\/|\.|-))/i;
      const said = [];
      let box = t;
      while (box.children.length === 1) box = box.children[0];
      for (const part of box.children) {
        const from = said.length;
        /** 글 칸 밖의 글자: 다음이 날짜면 쓴 사람, 아니면 앞 댓글의 것 (파일 이름 …) */
        let odd = [];
        let leaf = null;
        const flush = () => (said.length > from && said[said.length - 1].text.push(...odd), (odd = []));
        const w = document.createTreeWalker(part, NodeFilter.SHOW_TEXT);
        while (w.nextNode()) {
          const e = w.currentNode.parentElement;
          const x = clean(w.currentNode.data);
          // (페이지 전체가 contenteditable이라 그것으로는 입력칸을 못 가른다)
          if (!x || e.closest(".notion-discussion-input")) continue;
          const l = e.closest("[data-content-editable-leaf]");
          if (l) {
            if (l !== leaf) (flush(), (odd = lines(l)), flush());
            leaf = l;
            continue;
          }
          const b = e.closest("[role=button]");
          const face = !b && x.length < 3 && e.closest("[aria-label]")?.getAttribute("aria-label").startsWith(x);
          if (face || skip.test(x) || (b && (b.hasAttribute("aria-expanded") || !/\p{L}/u.test(x)))) continue;
          if (when.test(x) && x.length < 34 && odd.length) {
            const who = odd.pop();
            flush();
            said.push({ who, at: x, e, reply: said.length > from, text: [] });
          } else if (!(/^\(.+\)$/.test(x) && said.length > from && !said[said.length - 1].text.length)) odd.push(x);
        }
        flush();
      }
      /** 「2일」은 내일이면 틀린 말이 된다: 날짜 위에 마우스를 올리면 나오는 시각으로. 안 나오면 세어서 */
      const date = async ({ e, at }) => {
        const say = (d) => `${d.getFullYear() === new Date().getFullYear() ? "" : `${d.getFullYear()}년 `}${d.getMonth() + 1}월 ${d.getDate()}일`;
        if (/^[A-Z][a-z]{2} \d/.test(at)) return say(new Date(/\d{4}/.test(at) ? at : `${at}, ${new Date().getFullYear()}`));
        if (/^(\d+월|\d{4})/.test(at)) return at;
        const tip = () => {
          const m = [...document.querySelectorAll(".notion-overlay-container, [role=tooltip]")].map((o) => o.innerText).join(" ").match(/(\d{4})년 (\d+)월 (\d+)일|[A-Z][a-z]+ \d+, \d{4}/);
          return m && (m[1] ? new Date(+m[1], m[2] - 1, +m[3]) : new Date(m[0]));
        };
        const mouse = (...names) => names.forEach((n) => e.dispatchEvent(new MouseEvent(n, { bubbles: true, clientX: e.getBoundingClientRect().x + 3, clientY: e.getBoundingClientRect().y + 3 })));
        if (!tip()) {
          mouse("pointerover", "mouseover", "mousemove");
          const d = await until(tip, 1500);
          mouse("pointerout", "mouseout");
          await until(() => !tip(), 1500);
          if (d) return say(d);
        }
        const unit = { 시간: 1 / 24, h: 1 / 24, 일: 1, d: 1, 주: 7, w: 7, 개월: 30, mo: 30, 년: 365, y: 365 }[(at.match(/개월|시간|[일주년]|mo|[hdwy]/i) || [""])[0].toLowerCase()] || 0;
        return say(new Date(Date.now() - (/어제|yesterday/i.test(at) ? 1 : (parseInt(at) || 0) * unit) * 864e5));
      };
      for (const s of said) out.push(row("said", s.who, await date(s), s.reply ? 1 : 0), ...s.text.flatMap((x) => long("talk", x)));
      /** 몇 번째 댓글에 붙었나 */
      const nth = (e) => Math.max(0, said.filter((s) => s.e.compareDocumentPosition(e) & 4).length - 1);
      p.forEach((i, n) => t.contains(i) && out.push(row("img", n, "comment", `c${i.naturalWidth}x${i.naturalHeight}-${n}`, nth(i))));
      v.forEach((i, n) => t.contains(i) && out.push(row("film", n, "comment", `v${n}`, Math.round(i.duration || 0), nth(i))));
    }
    return out;
  }

  // ── 그림 · 동영상 장면을 화면 가득 (찍는 것은 부른 쪽이 한다) ──
  if (op === "show" || op === "frame") {
    document.getElementById("skein-show")?.remove();
    const bg = document.createElement("div");
    bg.id = "skein-show";
    bg.style.cssText = "position:fixed;inset:0;z-index:2147483647;background:#fff;display:flex;align-items:center;justify-content:center";
    let e = null;
    if (op === "show") {
      const i = pics()[arg.n];
      if (!i) return [row("none")];
      e = new Image();
      e.src = i.currentSrc || i.src;
      await until(() => e.complete, 8000);
    } else {
      const f = films()[arg.n];
      if (!f) return [row("none")];
      f.muted = true;
      f.preload = "auto";
      if (!f.duration) await until(() => f.duration, 8000);
      if (!f.duration) return [row("none")];
      const t = f.duration * arg.part;
      f.currentTime = t;
      await until(() => !f.seeking && Math.abs(f.currentTime - t) < 1 && f.readyState >= 2, 8000);
      e = document.createElement("canvas");
      [e.width, e.height] = [f.videoWidth, f.videoHeight];
      e.getContext("2d").drawImage(f, 0, 0);
    }
    e.style.cssText = "max-width:100vw;max-height:100vh;object-fit:contain";
    bg.append(e);
    document.body.append(bg);
    await wait(150);
    const r = e.getBoundingClientRect();
    return [row("shown", innerWidth, innerHeight, Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height), op === "frame" ? Math.round(films()[arg.n].duration * arg.part) : 0)];
  }

  // ── 상태 ──
  const value = () => lines(propRow(arg.prop)).slice(1).join(" ");
  if (op === "state") return [row("at", at), row("state", value())];
  if (op === "states" || op === "set") {
    if (arg.page && !location.pathname.replace(/-/g, "").includes(arg.page.replace(/-/g, ""))) return [row("at", "away")];
    const over = () => document.querySelector(".notion-overlay-container");
    const shut = async () => {
      (document.activeElement || document.body).dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", keyCode: 27, which: 27, bubbles: true, cancelable: true }));
      await until(() => !over()?.querySelector("[role=option]"), 1500);
    };
    const names = op === "set" ? [arg.prop] : arg.props;
    const out = [row("at", at)];
    for (const n of names) {
      const cell = propRow(n)?.querySelector("[data-testid=property-value]");
      if (!cell) continue;
      cell.click();
      const ok = await until(() => over()?.querySelector("[role=option]"), 2500);
      if (!ok) {
        await shut();
        continue;
      }
      await wait(250);
      const options = [...over().querySelectorAll("[role=option]")];
      if (op === "set") {
        const hit = options.filter((o) => lines(o)[0] === arg.to);
        if (hit.length !== 1) {
          await shut();
          return [...out, row("nooption", arg.to)];
        }
        hit[0].click();
        const done = await until(() => lines(propRow(arg.prop)).slice(1).join(" ") === arg.to, 4000);
        await shut();
        // 노션이 서버로 보낼 틈
        await wait(2500);
        return [...out, row("set", !!done)];
      }
      // 고를 수 있는 이름들과 그 위의 묶음 이름 (할 일 · 진행 중 · 완료)
      const set = new Set(options.map((o) => lines(o)[0]));
      const seen = new Set();
      const seq = [];
      for (const x of lines(over())) {
        const o = set.has(x);
        if (o && seen.has(x)) continue;
        if (o && options.some((e) => lines(e)[0] === x)) seen.add(x);
        seq.push(o ? `o:${x}` : `h:${x}`);
      }
      out.push(row("options", n, ...seq.map((x) => x.slice(0, 60)).slice(0, 14)));
      await shut();
    }
    return out;
  }
  return [row("at", at)];
  })());
}
