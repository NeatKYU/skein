// 칸 나누기의 셈 (2026-12-30 캔버스 「칸 나누기」 시안 1 「한 탭에 여러 칸」, 화면은 tiles.tsx).
// 탭 하나가 칸 나무 하나를 쥔다: 잎 = 칸(그 안의 탭 열쇠), 마디 = 가르는 선. 옮기기는 잎을 떼어 다른 잎 옆에 끼우는 일이다.
// 나무는 그대로 JSON이라 새 판으로 다시 켤 때 넘긴다 (App의 `Kept`). 시험: scripts/tile-tree-test.ts

/** 칸 하나: 그 안에 든 탭의 열쇠 (탭 하나는 한 칸에만 있다: 키퍼 자리는 크기가 하나라 두 칸에 같이 못 띄운다) */
export type Leaf = { key: string };
/** 가르는 선: `at` = 앞(왼쪽 · 위) 칸이 쓰는 몫 */
export type Cut = { dir: "x" | "y"; at: number; a: Tree; b: Tree };
export type Tree = Leaf | Cut;
/** 칸이 둘 이상인 탭. `on` = 그 탭에서 마지막으로 보던 칸, `zoom` = 그 칸을 크게 보는 중 */
export type Group = { id: string; tree: Tree; on: string; zoom?: boolean };
export type Side = "left" | "right" | "top" | "bottom" | "center";
/** 끌어 놓을 곳: 어느 칸의 어느 쪽 · 탭 줄 (제 탭으로) · 탭이 하나도 없는 화면 */
export type Target = { at: "tile"; key: string; side: Side } | { at: "strip" } | { at: "stage" };
/** 탭의 차례와 묶음. 한 묶음의 탭들은 차례에서 늘 붙어 있다 */
export type Line = { keys: string[]; groups: Group[] };
/** 탭 줄의 한 자리: 보통 탭(`id` = 그 탭의 열쇠)이거나 여러 칸 탭(`id` = 묶음 번호) */
export type Unit = { id: string; keys: string[]; group?: Group };
export type Rect = { x: number; y: number; w: number; h: number };
/** 칸 사이의 선. `path` = 뿌리에서 내려온 길 ("ab" = a의 b): 선에는 따로 번호를 매기지 않는다 */
export type Bar = { path: string; dir: "x" | "y"; at: number; rect: Rect; full: Rect };

/** 칸 사이 */
export const GAP = 8;
/** 선을 끌 수 있는 데까지 */
export const MIN_AT = 0.15;
/** 이보다 작은 반쪽으로는 나누지 않는다 */
const MIN_W = 180;
const MIN_H = 110;

export const isLeaf = (n: Tree): n is Leaf => "key" in n;
export const keysOf = (n: Tree): string[] => (isLeaf(n) ? [n.key] : [...keysOf(n.a), ...keysOf(n.b)]);

export const groupOf = (groups: Group[], key: string) => groups.find((g) => keysOf(g.tree).includes(key));

/** 칸 하나를 뺀다: 옆 칸이 그 자리를 다 쓴다. 남는 게 없으면 null */
export function drop(n: Tree, key: string): Tree | null {
  if (isLeaf(n)) return n.key === key ? null : n;
  const a = drop(n.a, key);
  const b = drop(n.b, key);
  if (!a) return b;
  if (!b) return a;
  return a === n.a && b === n.b ? n : { ...n, a, b };
}

/** 그런 칸만 남긴다. 하나도 없으면 null */
export function only(n: Tree, keep: (key: string) => boolean): Tree | null {
  let left: Tree | null = n;
  for (const key of keysOf(n)) if (left && !keep(key)) left = drop(left, key);
  return left;
}

/** 같은 칸들이 같은 모양으로 놓여 있나 (크기는 안 본다) */
const alike = (a: Tree, b: Tree): boolean =>
  isLeaf(a) || isLeaf(b) ? isLeaf(a) && isLeaf(b) && a.key === b.key : a.dir === b.dir && alike(a.a, b.a) && alike(a.b, b.b);

/** 칸 `at`의 한쪽에 `add`(칸 하나나 나무째)를 끼운다 */
export function insert(n: Tree, at: string, add: Tree, side: Exclude<Side, "center">): Tree {
  if (isLeaf(n)) {
    if (n.key !== at) return n;
    const first = side === "left" || side === "top";
    return { dir: side === "left" || side === "right" ? "x" : "y", at: 0.5, a: first ? add : n, b: first ? n : add };
  }
  return { ...n, a: insert(n.a, at, add, side), b: insert(n.b, at, add, side) };
}

/** 두 칸을 맞바꾼다 */
export function swap(n: Tree, p: string, q: string): Tree {
  if (isLeaf(n)) return n.key === p ? { key: q } : n.key === q ? { key: p } : n;
  return { ...n, a: swap(n.a, p, q), b: swap(n.b, p, q) };
}

/** 칸 `at`의 자리에 `add`를 넣는다 */
export function put(n: Tree, at: string, add: Tree): Tree {
  if (isLeaf(n)) return n.key === at ? add : n;
  return { ...n, a: put(n.a, at, add), b: put(n.b, at, add) };
}

/** 선 하나의 몫을 바꾼다 */
export function setAt(n: Tree, path: string, at: number): Tree {
  if (isLeaf(n)) return n;
  if (!path) return { ...n, at: Math.min(1 - MIN_AT, Math.max(MIN_AT, at)) };
  const [head, rest] = [path[0] as "a" | "b", path.slice(1)];
  return { ...n, [head]: setAt(n[head], rest, at) };
}

/** 칸 `key`를 닫으면 포커스를 받을 칸: 그 자리를 넘겨받는 쪽에서 닿아 있던 칸 */
export function heir(n: Tree, key: string): string | null {
  if (isLeaf(n)) return null;
  const near = (t: Tree, last: boolean): string => (isLeaf(t) ? t.key : near(t.dir === n.dir && last ? t.b : t.a, last));
  if (isLeaf(n.a) && n.a.key === key) return near(n.b, false);
  if (isLeaf(n.b) && n.b.key === key) return near(n.a, true);
  return heir(keysOf(n.a).includes(key) ? n.a : n.b, key);
}

/** 칸마다의 자리 (정수 px: 소수면 글자가 번진다)와 칸 사이의 선들 */
export function place(tree: Tree, box: Rect): { rects: Map<string, Rect>; bars: Bar[] } {
  const rects = new Map<string, Rect>();
  const bars: Bar[] = [];
  const go = (n: Tree, r: Rect, path: string) => {
    if (isLeaf(n)) return void rects.set(n.key, r);
    if (n.dir === "x") {
      const w = Math.max(0, Math.round((r.w - GAP) * n.at));
      bars.push({ path, dir: "x", at: n.at, rect: { x: r.x + w, y: r.y, w: GAP, h: r.h }, full: r });
      go(n.a, { ...r, w }, path + "a");
      go(n.b, { ...r, x: r.x + w + GAP, w: Math.max(0, r.w - w - GAP) }, path + "b");
    } else {
      const h = Math.max(0, Math.round((r.h - GAP) * n.at));
      bars.push({ path, dir: "y", at: n.at, rect: { x: r.x, y: r.y + h, w: r.w, h: GAP }, full: r });
      go(n.a, { ...r, h }, path + "a");
      go(n.b, { ...r, y: r.y + h + GAP, h: Math.max(0, r.h - h - GAP) }, path + "b");
    }
  };
  go(tree, box, "");
  return { rects, bars };
}

/** 그 자리가 이 칸 위인가. 칸 사이의 틈은 가까운 칸으로 친다 */
export const over = (r: Rect, x: number, y: number) =>
  x >= r.x - GAP / 2 && x < r.x + r.w + GAP / 2 && y >= r.y - GAP / 2 && y < r.y + r.h + GAP / 2;

/** 칸 위의 어디인가: 가장자리에서 28% 안이면 그쪽, 아니면 가운데 */
export function sideAt(r: Rect, x: number, y: number): Side {
  const fx = (x - r.x) / Math.max(1, r.w);
  const fy = (y - r.y) / Math.max(1, r.h);
  const d = [fx, 1 - fx, fy, 1 - fy];
  const m = Math.min(...d);
  return m > 0.28 ? "center" : (["left", "right", "top", "bottom"] as const)[d.indexOf(m)];
}

/** 그쪽에 놓으면 차지할 자리 (가운데면 칸 전체) */
export function half(r: Rect, side: Side): Rect {
  const w = (r.w - GAP) / 2;
  const h = (r.h - GAP) / 2;
  if (side === "left") return { ...r, w };
  if (side === "right") return { ...r, x: r.x + w + GAP, w };
  if (side === "top") return { ...r, h };
  if (side === "bottom") return { ...r, y: r.y + h + GAP, h };
  return r;
}

/** 그쪽으로 나눠도 두 칸이 쓸 만한가 */
export function fits(r: Rect, side: Side): boolean {
  if (side === "center") return true;
  const { w, h } = half(r, side);
  return side === "left" || side === "right" ? w >= MIN_W : h >= MIN_H;
}

/** 없는 탭이 든 칸을 빼고, 칸이 하나만 남은 것은 보통 탭으로 돌린다. 바뀐 게 없으면 받은 그대로 */
export function tidy(groups: Group[], alive: (key: string) => boolean): Group[] {
  let changed = false;
  const next: Group[] = [];
  for (const g of groups) {
    let tree: Tree | null = g.tree;
    let on = g.on;
    for (const key of keysOf(g.tree)) {
      if (alive(key) || !tree) continue;
      if (on === key) on = heir(tree, key) ?? on;
      tree = drop(tree, key);
    }
    if (tree === g.tree && !isLeaf(tree)) {
      next.push(g);
      continue;
    }
    changed = true;
    if (tree && !isLeaf(tree)) next.push({ id: g.id, tree, on: keysOf(tree).includes(on) ? on : keysOf(tree)[0] });
  }
  return changed ? next : groups;
}

/** 새 묶음의 번호. 되살린 묶음의 번호와 겹치지 않게 지금 있는 것을 보고 정한다 */
export function groupId(groups: Group[]): string {
  let n = 1;
  while (groups.some((g) => g.id === `split:${n}`)) n++;
  return `split:${n}`;
}

/** 탭 줄에 놓이는 것들. 묶음은 그 첫 탭의 자리에 하나로 */
export function unitsOf({ keys, groups }: Line): Unit[] {
  const units: Unit[] = [];
  const seen = new Set<string>();
  for (const key of keys) {
    const group = groupOf(groups, key);
    if (!group) units.push({ id: key, keys: [key] });
    else if (!seen.has(group.id)) {
      seen.add(group.id);
      units.push({ id: group.id, keys: keysOf(group.tree), group });
    }
  }
  return units;
}

/** `block`을 `anchor`가 처음 나오던 자리에 한 줄로 모은다 */
export function gather(keys: string[], block: string[], anchor: string[]): string[] {
  const at = keys.findIndex((k) => anchor.includes(k));
  const rest = (ks: string[]) => ks.filter((k) => !block.includes(k));
  return at < 0 ? [...rest(keys), ...block] : [...rest(keys.slice(0, at)), ...block, ...rest(keys.slice(at))];
}

/**
 * 끌어 놓은 뒤의 차례 · 묶음과 보게 될 칸. `whole`이면 여러 칸 탭을 나무째 옮긴다 (탭 줄에서 끌 때).
 * 왼쪽 목록에서 끌어 온, 아직 안 열린 것은 `keys`에 새로 들어간다
 */
export function landed(line: Line, key: string, whole: boolean, to: Target): Line & { on: string } {
  const { keys, groups } = line;
  const from = groupOf(groups, key);
  const without = (gone: string[]) => tidy(groups, (k) => !gone.includes(k));
  if (to.at === "stage") return { groups, keys: keys.includes(key) ? keys : [...keys, key], on: key };
  if (to.at === "strip") {
    if (!from) return { groups, keys: keys.includes(key) ? keys : [...keys, key], on: key };
    const left = keysOf(from.tree).filter((k) => k !== key);
    return { groups: without([key]), keys: gather(keys, [...left, key], left), on: key };
  }
  const home = groupOf(groups, to.key);
  const center = to.side === "center";
  // 한 칸짜리 탭의 가운데: 그 탭으로 가는 것과 같다
  if (center && !home) return { groups, keys: keys.includes(key) ? keys : gather(keys, [to.key, key], [to.key]), on: key };
  // 같은 탭 안에서 가운데: 두 칸을 맞바꾼다
  if (center && home === from) {
    const tree = swap(home!.tree, key, to.key);
    return { groups: groups.map((g) => (g === home ? { id: g.id, tree, on: key } : g)), keys: gather(keys, keysOf(tree), keysOf(tree)), on: key };
  }
  const moving: Tree = whole && from ? from.tree : { key };
  const base = home ? only(home.tree, (k) => !keysOf(moving).includes(k))! : { key: to.key };
  const tree = to.side === "center" ? put(base, to.key, moving) : insert(base, to.key, moving, to.side);
  const group: Group = { id: home?.id ?? groupId(groups), tree, on: key };
  // 가운데에 넣으면 있던 칸은 바로 뒤에 제 탭으로
  const block = center ? [...keysOf(tree), to.key] : keysOf(tree);
  return {
    groups: [...without([...keysOf(moving), ...(home ? keysOf(home.tree) : [])]), group],
    keys: gather(keys, block, home ? keysOf(home.tree) : [to.key]),
    on: key,
  };
}

/** 보던 `key`를 닫으면 볼 것: 여러 칸 탭이면 그 자리를 넘겨받는 칸, 아니면 오른쪽 탭 (없으면 마지막 탭, 여러 칸 탭이면 거기서 보던 칸) */
export function nextOf({ keys, groups }: Line, key: string): string | null {
  const home = groupOf(groups, key);
  if (home) return heir(home.tree, key);
  const rest = keys.filter((k) => k !== key);
  const near = rest[Math.min(keys.indexOf(key), rest.length - 1)];
  return near === undefined ? null : (groupOf(groups, near)?.on ?? near);
}

/**
 * 닫은 칸들(`back`)을 되살릴 나무. 같이 있던 나머지가 그때 모양 그대로 한 탭이면 거기에 도로 끼우고(`home`), 그사이 흩어졌으면
 * 닫은 것끼리만 묶는다
 */
export function rejoin(was: Tree, back: string[], line: Line): { tree: Tree; home?: Group } {
  const whole = only(was, (k) => back.includes(k) || line.keys.includes(k))!;
  const rest = only(whole, (k) => !back.includes(k));
  const home = rest ? groupOf(line.groups, keysOf(rest)[0]) : undefined;
  if (!rest || (home ? alike(rest, home.tree) : isLeaf(rest))) return { tree: whole, home };
  return { tree: only(was, (k) => back.includes(k))! };
}

/**
 * 보이는 것마다 담을 그릇(React key)을 정한다: 계속 보이는 것은 쓰던 그릇 그대로, 새로 보이는 것은 비게 된 그릇부터.
 * 그래서 칸을 옮기거나 나눠도 대화창(xterm · WebGL)을 부수고 새로 만들지 않고, 에이전트 탭을 바꿔 가며 볼 때도 대화창 하나를 돌려쓴다.
 */
export function seat(was: ReadonlyMap<string, string>, keys: string[], prefix: string): Map<string, string> {
  const next = new Map<string, string>();
  for (const [hold, key] of was) if (keys.includes(key)) next.set(hold, key);
  const kept = new Set(next.values());
  const free = [...was.keys()].filter((h) => !next.has(h));
  for (const key of keys) {
    if (kept.has(key)) continue;
    let hold = free.shift();
    for (let n = 1; !hold; n++) if (!next.has(prefix + n)) hold = prefix + n;
    next.set(hold, key);
  }
  return next;
}
