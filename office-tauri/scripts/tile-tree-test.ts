// 칸 나누기의 셈(`src/tileTree.ts`) 시험: 나누기 · 옮기기 · 맞바꾸기 · 닫기 · 자리 재기 · 그릇 돌려쓰기.
//   cd office-tauri && node --experimental-strip-types --no-warnings scripts/tile-tree-test.ts
import { strict as assert } from "node:assert";
import {
  drop, fits, GAP, groupId, half, heir, insert, isLeaf, keysOf, landed, nextOf, only, over, place, put, rejoin, seat, setAt, sideAt, swap, tidy,
  unitsOf, type Group, type Line, type Side, type Tree,
} from "../src/tileTree.ts";

let failed = 0;
function check(name: string, f: () => void) {
  try {
    f();
    console.log(`ok   ${name}`);
  } catch (e) {
    failed++;
    console.log(`FAIL ${name}: ${(e as Error).message}`);
  }
}

const L = (key: string): Tree => ({ key });
const X = (a: Tree, b: Tree, at = 0.5): Tree => ({ dir: "x", at, a, b });
const Y = (a: Tree, b: Tree, at = 0.5): Tree => ({ dir: "y", at, a, b });
/** 나무를 한 줄로: x(a,y(b,c)) */
const show = (n: Tree | null): string => (!n ? "-" : isLeaf(n) ? n.key : `${n.dir}(${show(n.a)},${show(n.b)})`);
const BOX = { x: 0, y: 0, w: 1000, h: 600 };

check("가장자리마다 그쪽 반에 들어간다", () => {
  assert.equal(show(insert(L("a"), "a", L("b"), "left")), "x(b,a)");
  assert.equal(show(insert(L("a"), "a", L("b"), "right")), "x(a,b)");
  assert.equal(show(insert(L("a"), "a", L("b"), "top")), "y(b,a)");
  assert.equal(show(insert(L("a"), "a", L("b"), "bottom")), "y(a,b)");
});
check("칸 하나만 다시 나뉘고 나머지는 그대로", () => {
  assert.equal(show(insert(X(L("a"), L("b")), "b", L("c"), "bottom")), "x(a,y(b,c))");
});
check("나무째 끼운다 (여러 칸 탭을 끌어 놓기)", () => {
  assert.equal(show(insert(L("a"), "a", Y(L("b"), L("c")), "right")), "x(a,y(b,c))");
  assert.equal(show(put(X(L("a"), L("d")), "d", Y(L("b"), L("c")))), "x(a,y(b,c))");
});
check("맞바꾸면 모양은 그대로", () => assert.equal(show(swap(X(L("a"), Y(L("b"), L("c"))), "a", "c")), "x(c,y(b,a))"));
check("빼면 옆 칸이 자리를 다 쓴다", () => {
  assert.equal(show(drop(X(L("a"), Y(L("b"), L("c"))), "b")), "x(a,c)");
  assert.equal(show(drop(X(L("a"), Y(L("b"), L("c"))), "a")), "y(b,c)");
  assert.equal(show(drop(L("a"), "a")), "-");
});
check("없는 칸을 빼면 받은 나무 그대로 (다시 그리지 않게)", () => {
  const t = X(L("a"), L("b"));
  assert.equal(drop(t, "z"), t);
});
check("닫으면 자리를 넘겨받는 쪽에서 닿아 있던 칸이 포커스를 받는다", () => {
  const t = X(X(L("a"), L("b")), Y(L("c"), L("d")));
  assert.equal(heir(t, "a"), "b");
  assert.equal(heir(t, "c"), "d");
  // 오른쪽 칸을 닫으면 왼쪽 묶음에서 오른쪽에 있던 칸
  assert.equal(heir(X(X(L("a"), L("b")), L("c")), "c"), "b");
  assert.equal(heir(X(L("c"), X(L("a"), L("b"))), "c"), "a");
  // 위아래로 나뉜 쪽이 넘겨받으면 위 칸
  assert.equal(heir(X(Y(L("a"), L("b")), L("c")), "c"), "a");
  assert.equal(heir(L("a"), "a"), null);
});
check("자리는 정수이고 칸과 틈이 상자를 꼭 채운다", () => {
  const t = X(Y(L("a"), L("b"), 0.37), Y(L("c"), X(L("d"), L("e")), 0.61), 0.43);
  for (const box of [BOX, { x: 0, y: 0, w: 1003, h: 717 }, { x: 0, y: 0, w: 61, h: 33 }]) {
    const { rects, bars } = place(t, box);
    let area = 0;
    for (const r of rects.values()) {
      for (const v of [r.x, r.y, r.w, r.h]) assert.ok(Number.isInteger(v) && v >= 0, `${v}`);
      assert.ok(r.x + r.w <= box.w && r.y + r.h <= box.h);
      area += r.w * r.h;
    }
    for (const b of bars) area += b.rect.w * b.rect.h;
    assert.equal(area, box.w * box.h);
  }
});
check("선의 길로 그 선만 옮긴다", () => {
  const t = X(L("a"), Y(L("b"), L("c")));
  const bars = place(t, BOX).bars;
  assert.deepEqual(bars.map((b) => [b.path, b.dir]), [["", "x"], ["b", "y"]]);
  const moved = place(setAt(t, "b", 0.25), BOX);
  assert.equal(moved.rects.get("b")!.h, Math.round((600 - GAP) * 0.25));
  assert.equal(moved.rects.get("a")!.w, place(t, BOX).rects.get("a")!.w);
});
check("선은 15%에서 멈춘다", () => {
  const at = (v: number) => (setAt(X(L("a"), L("b")), "", v) as { at: number }).at;
  assert.equal(at(0.01), 0.15);
  assert.equal(at(0.99), 0.85);
});
check("놓을 자리: 가장자리 28% 안이면 그쪽, 아니면 가운데", () => {
  assert.equal(sideAt(BOX, 100, 300), "left");
  assert.equal(sideAt(BOX, 900, 300), "right");
  assert.equal(sideAt(BOX, 500, 60), "top");
  assert.equal(sideAt(BOX, 500, 560), "bottom");
  assert.equal(sideAt(BOX, 500, 300), "center");
});
check("틈에 놓아도 가까운 칸으로 친다", () => {
  const { rects } = place(X(L("a"), L("b")), BOX);
  for (let x = 480; x < 520; x++) assert.equal([...rects.values()].filter((r) => over(r, x, 300)).length, 1, `x=${x}`);
});
check("미리 보여 주는 반쪽 = 놓은 뒤의 자리", () => {
  for (const side of ["left", "right", "top", "bottom"] as const) {
    const got = place(insert(L("a"), "a", L("b"), side), BOX).rects.get("b")!;
    const want = half(BOX, side);
    for (const k of ["x", "y", "w", "h"] as const) assert.ok(Math.abs(got[k] - want[k]) <= 1, `${side}.${k}`);
  }
});
check("너무 좁은 칸은 더 나누지 않는다", () => {
  assert.equal(fits({ x: 0, y: 0, w: 300, h: 600 }, "left"), false);
  assert.equal(fits({ x: 0, y: 0, w: 300, h: 600 }, "bottom"), true);
  assert.equal(fits({ x: 0, y: 0, w: 300, h: 150 }, "center"), true);
});
check("없어진 탭은 칸에서 빠지고, 하나 남으면 보통 탭으로", () => {
  const g = { id: "split:1", tree: X(L("a"), Y(L("b"), L("c"))), on: "b" };
  const two = tidy([g], (k) => k !== "b");
  assert.equal(show(two[0].tree), "x(a,c)");
  assert.equal(two[0].on, "c");
  assert.deepEqual(tidy([g], (k) => k === "a"), []);
  const same = [g];
  assert.equal(tidy(same, () => true), same);
  // 저장된 배치가 깨져 칸이 하나뿐이어도
  assert.deepEqual(tidy([{ id: "split:1", tree: L("a"), on: "a" }], () => true), []);
});
check("새 묶음 번호는 되살린 것과 겹치지 않는다", () => {
  assert.equal(groupId([]), "split:1");
  assert.equal(groupId([{ id: "split:1", tree: L("a"), on: "a" }, { id: "split:2", tree: L("b"), on: "b" }]), "split:3");
});
check("그릇: 계속 보이는 것은 그대로, 에이전트를 바꾸면 같은 그릇을 돌려쓴다", () => {
  let s = seat(new Map(), ["k1"], "a");
  assert.deepEqual([...s], [["a1", "k1"]]);
  s = seat(s, ["k2"], "a");
  assert.deepEqual([...s], [["a1", "k2"]]);
  s = seat(s, ["k2", "k3", "k4"], "a");
  assert.deepEqual([...s], [["a1", "k2"], ["a2", "k3"], ["a3", "k4"]]);
  // 자리를 바꿔도 그릇은 그대로
  assert.deepEqual([...seat(s, ["k4", "k2", "k3"], "a")], [...s]);
  s = seat(s, ["k4"], "a");
  assert.deepEqual([...s], [["a3", "k4"]]);
  s = seat(s, ["k4", "k1"], "a");
  assert.deepEqual([...s].sort(), [["a1", "k1"], ["a3", "k4"]]);
  // 여러 칸에서 다른 에이전트 하나로: 있던 그릇 가운데 하나를 돌려쓴다
  assert.equal(seat(s, ["k9"], "a").size, 1);
  assert.ok(["a1", "a3"].includes([...seat(s, ["k9"], "a").keys()][0]));
});
check("되풀이해도 같은 답 (React 개발 빌드는 두 번 그린다)", () => {
  const once = seat(new Map([["a1", "k1"]]), ["k2", "k3"], "a");
  assert.deepEqual([...seat(once, ["k2", "k3"], "a")], [...once]);
});
check("칸이 많아도 모두 남는다", () => {
  let t: Tree = L("t0");
  for (let i = 1; i < 12; i++) t = insert(t, `t${i - 1}`, L(`t${i}`), i % 2 ? "right" : "bottom");
  assert.equal(keysOf(t).length, 12);
  for (let i = 0; i < 11; i++) t = drop(t, `t${i}`)!;
  assert.equal(show(t), "t11");
});


// ── 탭 줄 · 끌어 놓기 · 닫기 · 다시 열기 ──

const G = (id: string, tree: Tree, on = keysOf(tree)[0]): Group => ({ id, tree, on });
/** 탭 줄을 한 줄로: 묶음은 [x(a,b)*b] (별 = 보던 칸) */
const strip = (l: Line) =>
  unitsOf(l)
    .map((u) => (u.group ? `[${show(u.group.tree)}*${u.group.on}]` : u.id))
    .join(" ");
/** 묶음의 탭들이 차례에서 붙어 있고, 빠지거나 겹친 탭이 없나 */
const sound = (l: Line) => {
  assert.equal(new Set(l.keys).size, l.keys.length, `겹침: ${l.keys}`);
  const inside = l.groups.flatMap((g) => keysOf(g.tree));
  assert.equal(new Set(inside).size, inside.length, "한 탭이 두 묶음에");
  for (const g of l.groups) {
    const at = keysOf(g.tree).map((k) => l.keys.indexOf(k));
    assert.ok(!at.includes(-1), "묶음에만 있는 탭");
    assert.equal(Math.max(...at) - Math.min(...at), at.length - 1, `떨어진 묶음: ${l.keys}`);
    assert.ok(keysOf(g.tree).includes(g.on) && !isLeaf(g.tree));
  }
};
const tile = (key: string, side: Side) => ({ at: "tile", key, side }) as const;
const drops = (l: Line, key: string, whole: boolean, to: Parameters<typeof landed>[3]) => {
  const got = landed(l, key, whole, to);
  sound(got);
  assert.equal(got.on, key);
  return strip(got);
};
const PLAIN: Line = { keys: ["a", "b", "c", "d"], groups: [] };
const TWO: Line = { keys: ["a", "b", "c", "d"], groups: [G("split:1", X(L("b"), L("c")))] };
const THREE: Line = { keys: ["a", "b", "c", "d", "e"], groups: [G("split:1", X(L("b"), Y(L("c"), L("d"))), "d")] };

check("탭 줄: 묶음은 한 자리", () => {
  assert.equal(strip(PLAIN), "a b c d");
  assert.equal(strip(THREE), "a [x(b,y(c,d))*d] e");
});
check("탭을 끌어 보던 탭 옆에 놓으면 여러 칸 탭이 된다", () => {
  assert.equal(drops(PLAIN, "d", true, tile("b", "right")), "a [x(b,d)*d] c");
  assert.equal(drops(PLAIN, "a", true, tile("c", "top")), "b [y(a,c)*a] d");
  assert.equal(drops(TWO, "a", true, tile("c", "bottom")), "[x(b,y(c,a))*a] d");
});
check("목록에서 끌어 온 것은 새로 열린다", () => {
  assert.equal(drops(PLAIN, "n", false, tile("b", "left")), "a [x(n,b)*n] c d");
  assert.equal(drops(TWO, "n", false, tile("b", "center")), "a [x(n,c)*n] b d");
  assert.equal(drops({ keys: [], groups: [] }, "n", false, { at: "stage" }), "n");
});
check("한 칸짜리 탭의 가운데는 그 탭으로 가는 것", () => {
  assert.equal(drops(PLAIN, "n", false, tile("b", "center")), "a b n c d");
  assert.equal(drops(PLAIN, "d", true, tile("b", "center")), "a b c d");
});
check("칸을 끌어 옮기고 맞바꾼다", () => {
  assert.equal(drops(THREE, "b", false, tile("c", "center")), "a [x(c,y(b,d))*b] e");
  assert.equal(drops(THREE, "b", false, tile("d", "right")), "a [y(c,x(d,b))*b] e");
  // 두 칸뿐일 때 하나를 다른 쪽으로
  assert.equal(drops(TWO, "c", false, tile("b", "top")), "a [y(c,b)*c] d");
});
check("다른 묶음에 있던 칸을 목록에서 끌어 오면 거기서 빠진다", () => {
  const both: Line = { keys: ["a", "b", "c", "d"], groups: [G("split:1", X(L("a"), L("b"))), G("split:2", X(L("c"), L("d")))] };
  assert.equal(drops(both, "b", false, tile("c", "left")), "a [x(x(b,c),d)*b]");
  assert.equal(drops(both, "a", true, tile("d", "bottom")), "[x(c,y(d,x(a,b)))*a]");
  assert.equal(drops(both, "a", true, tile("d", "center")), "[x(c,x(a,b))*a] d");
});
check("탭 줄에 놓으면 바로 뒤에 제 탭으로", () => {
  assert.equal(drops(THREE, "b", false, { at: "strip" }), "a [y(c,d)*d] b e");
  assert.equal(drops(TWO, "b", false, { at: "strip" }), "a c b d");
  // 왼쪽 목록에서 온 아직 안 열린 것은 맨 끝에 새 탭으로
  assert.equal(drops(THREE, "z", false, { at: "strip" }), "a [x(b,y(c,d))*d] e z");
});
check("닫으면 볼 것", () => {
  assert.equal(nextOf(PLAIN, "b"), "c");
  assert.equal(nextOf(PLAIN, "d"), "c");
  assert.equal(nextOf({ keys: ["a"], groups: [] }, "a"), null);
  // 오른쪽이 여러 칸 탭이면 거기서 보던 칸
  assert.equal(nextOf(THREE, "a"), "d");
  assert.equal(nextOf(THREE, "e"), "d");
  assert.equal(nextOf(THREE, "c"), "d");
});
check("닫은 칸을 다시 열면 있던 자리로", () => {
  const was = THREE.groups[0].tree;
  const left: Line = { keys: ["a", "b", "d", "e"], groups: tidy(THREE.groups, (k) => k !== "c") };
  const got = rejoin(was, ["c"], left);
  assert.equal(show(got.tree), show(was));
  assert.equal(got.home?.id, "split:1");
  // 두 칸에서 하나를 닫아 보통 탭이 됐어도
  const one = rejoin(TWO.groups[0].tree, ["c"], { keys: ["a", "b", "d"], groups: [] });
  assert.equal(show(one.tree), "x(b,c)");
  assert.equal(one.home, undefined);
});
check("그사이 배치를 바꿨으면 제 탭으로 연다", () => {
  const was = THREE.groups[0].tree;
  const moved: Line = { keys: ["a", "b", "d", "e"], groups: [G("split:1", Y(L("d"), L("b")))] };
  assert.equal(show(rejoin(was, ["c"], moved).tree), "c");
  const apart: Line = { keys: ["a", "b", "d", "e"], groups: [] };
  assert.equal(show(rejoin(was, ["c"], apart).tree), "c");
  // 남은 하나가 다른 묶음에 들어갔어도
  const other: Line = { keys: ["a", "b"], groups: [G("split:1", X(L("a"), L("b")))] };
  assert.equal(show(rejoin(TWO.groups[0].tree, ["c"], other).tree), "c");
});
check("통째로 닫은 여러 칸 탭: 되살릴 수 있는 칸만으로", () => {
  const was = THREE.groups[0].tree;
  assert.equal(show(rejoin(was, ["b", "c", "d"], { keys: ["a", "e"], groups: [] }).tree), show(was));
  assert.equal(show(rejoin(was, ["b", "d"], { keys: ["a", "e"], groups: [] }).tree), "x(b,d)");
  // 저장 안 한 파일이라 남은 칸이 있으면 거기에
  assert.equal(show(rejoin(was, ["b", "c"], { keys: ["a", "d", "e"], groups: [] }).tree), show(was));
});
check("아무렇게나 끌어도 탭을 잃거나 겹치지 않는다", () => {
  let seed = 7;
  const pick = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
  let l: Line = { keys: ["t0", "t1", "t2"], groups: [] };
  let fresh = 3;
  for (let i = 0; i < 4000; i++) {
    const units = unitsOf(l);
    const from = units[pick(units.length)];
    const act = pick(10);
    const key = act < 3 && l.keys.length < 14 ? `t${fresh++}` : from.keys[pick(from.keys.length)];
    if (act === 9 && l.keys.length > 2) {
      const next = nextOf(l, key);
      const keys = l.keys.filter((k) => k !== key);
      l = { keys, groups: tidy(l.groups, (k) => keys.includes(k)) };
      assert.ok(next && keys.includes(next));
      sound(l);
      continue;
    }
    const to = l.keys[pick(l.keys.length)];
    const whole = act > 5;
    // 화면이 막는 것: 제 자리, 탭째 끌 때 제 칸들
    if (to === key || (whole && from.keys.includes(to) && from.keys.includes(key))) continue;
    const want = new Set([...l.keys, key]);
    const got = landed(l, key, whole, act === 8 ? { at: "strip" } : tile(to, (["left", "right", "top", "bottom", "center"] as const)[pick(5)]));
    if (act === 8 && !l.keys.includes(key)) continue;
    sound(got);
    assert.deepEqual(new Set(got.keys), want, `${i}`);
    l = got;
  }
  assert.ok(only(L("a"), () => false) === null);
});

if (failed) process.exit(1);
