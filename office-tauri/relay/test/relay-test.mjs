// 중계 서버 시험: 맥 · 폰 흉내를 붙여서 넘기기 · 세션 번호 · 맥 없음 · 남의 맥 · 맥이 안 알려 준 폰 거절 · 다시 붙기를 본다.
//   cd office-tauri/relay && npm run dev   (다른 창에서)
//   RELAY=ws://127.0.0.1:8787 npm test
// Node 22의 WebSocket은 머리를 못 붙여서 undici(wrangler가 끌어오는 것)의 WebSocket으로 붙는다.
// 허락된 맥 목록(ALLOWED_MACS)은 127.0.0.1에서는 안 본다: 올린 서버에서 `RELAY=wss://… npm test`면 맥이 거절되는 것까지만 본다.
import assert from "node:assert/strict";
import { createHash, randomBytes } from "node:crypto";

const base = process.env.RELAY ?? "ws://127.0.0.1:8787";
const sha = (t) => createHash("sha256").update(t).digest("hex");
const hex = (n) => randomBytes(n).toString("hex");
const token = hex(32);
/** 방 = 맥 토큰에서 (맥 relay.rs의 room과 같다) */
const room = sha("skein-room/2" + token).slice(0, 32);
const phoneToken = hex(32);
const code = hex(16);
const pairToken = sha("skein-relay-pair/1" + code);
const { WebSocket: Ws } = await import("undici");

/** 맥 흉내: 머리에 토큰을 붙여 WebSocket을 연다 */
function mac(tok = token, at = room) {
  return open(new Ws(`${base}/v2/${at}?side=mac`, { headers: { "x-skein-token": tok } }));
}
function phone(tok = phoneToken) {
  return open(new Ws(`${base}/v2/${room}?side=phone`, { headers: tok ? { "x-skein-token": tok } : {} }));
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** 열고, 받은 것을 줄로 모은다 */
function open(ws) {
  ws.binaryType = "arraybuffer";
  const got = [];
  const waiters = [];
  ws.onmessage = (e) => {
    got.push(typeof e.data !== "string" ? new Uint8Array(e.data) : e.data.startsWith("{") ? JSON.parse(e.data) : e.data);
    waiters.splice(0).forEach((w) => w());
  };
  ws.onclose = (e) => {
    ws.closedWith = e.code;
    waiters.splice(0).forEach((w) => w());
  };
  ws.next = async (ms = 3000) => {
    const end = Date.now() + ms;
    while (!got.length) {
      if (ws.closedWith !== undefined) return { closed: ws.closedWith };
      if (Date.now() > end) throw new Error("기다린 메시지가 안 왔어요");
      await new Promise((r) => {
        waiters.push(r);
        setTimeout(r, 100);
      });
    }
    return got.shift();
  };
  return new Promise((ok, no) => {
    ws.onopen = () => ok(ws);
    ws.onerror = (e) => no(new Error(`못 붙었어요: ${e.message ?? e.type}`));
  });
}
/** 맥이 받을 다음 메시지. 예전 세션의 늦은 close {s}는 건너뛴다 (맥은 지금 세션이 아니면 버린다) */
async function macNext(ws, stale) {
  for (;;) {
    const m = await ws.next();
    if (m.t === "close" && stale.includes(m.s)) continue;
    return m;
  }
}
const bin = (...b) => new Uint8Array(b);
const tagged = (s, ...b) => {
  const out = new Uint8Array(4 + b.length);
  new DataView(out.buffer).setUint32(0, s);
  out.set(b, 4);
  return out;
};

// 오직 https: 올린 서버에 http로 오면 거절
if (base.startsWith("wss://")) {
  const plain = await fetch(base.replace("wss://", "http://") + `/v2/${room}?side=phone`, { redirect: "manual" });
  assert.equal(plain.status, 403);
  // 허락된 맥 목록에 없는 맥은 거절 (방은 그 토큰의 방이어도)
  await assert.rejects(mac());
  console.log("올린 서버: http 거절 · 허락 안 된 맥 거절 통과");
  process.exit(0);
}

// 맥이 알려 주기 전에는 어떤 폰도 못 들어온다 (방 이름만 알아서는 안 된다)
await assert.rejects(phone());
await assert.rejects(phone(null));

// 맥이 붙어서 받아 줄 폰을 알린다: 등록한 폰 토큰 하나 + QR 등록 토큰
const m = await mac();
assert.deepEqual(await m.next(), { t: "hello" });
m.send(JSON.stringify({ t: "allow", phones: [sha(phoneToken)], pair: { h: sha(pairToken), left: 60 } }));
await sleep(300);

// 남의 토큰으로는 이 방의 맥이 될 수 없다 (방 이름이 토큰에서 나온다), 토큰 없이도
await assert.rejects(mac(hex(32)));
await assert.rejects(mac(""));
// 자기 토큰의 방에는 붙지만 그건 다른 방이다
const otherToken = hex(32);
const other = await mac(otherToken, sha("skein-room/2" + otherToken).slice(0, 32));
assert.deepEqual(await other.next(), { t: "hello" });
other.close(1000);

// 알려 주지 않은 폰 토큰은 거절
await assert.rejects(phone(hex(32)));

// QR 등록 토큰으로는 들어온다 (등록 중인 새 폰)
let p = await phone(pairToken);
assert.deepEqual(await p.next(), { t: "ok" });
const open0 = await m.next();
assert.equal(open0.t, "open");
p.close(1000);
assert.deepEqual(await m.next(), { t: "close", s: open0.s });

// 등록한 폰이 붙으면 폰은 ok, 맥은 open {s}
p = await phone();
assert.deepEqual(await p.next(), { t: "ok" });
const open1 = await macNext(m, [open0.s]);
assert.equal(open1.t, "open");

// 폰 → 맥 그대로, 맥 → 폰은 세션 번호를 떼고
p.send(bin(1, 2, 3));
assert.deepEqual(await m.next(), bin(1, 2, 3));
m.send(tagged(open1.s, 9, 8));
assert.deepEqual(await p.next(), bin(9, 8));
// 다른 세션 번호로 보낸 것은 버린다
m.send(tagged(open1.s + 1, 7));
m.send(tagged(open1.s, 6));
assert.deepEqual(await p.next(), bin(6));

// ping은 서버가 바로 pong
p.send("ping");
assert.equal(await p.next(), "pong");

// 새 폰이 붙으면 예전 폰은 bye(4000)를 받고 맥은 close {예전 s} → open {새 s}
const p2 = await phone();
assert.equal((await p.next()).code, 4000);
assert.deepEqual(await p2.next(), { t: "ok" });
const msgs = [await m.next(), await m.next()];
assert.deepEqual(msgs[0], { t: "close", s: open1.s });
assert.equal(msgs[1].t, "open");
const s2 = msgs[1].s;

// 맥이 kick하면 그 폰이 닫히고 맥은 close {s}
m.send(JSON.stringify({ t: "kick", s: s2 }));
assert.equal((await p2.next()).code, 4003);
assert.deepEqual(await macNext(m, [open1.s]), { t: "close", s: s2 });

// 폰이 스스로 떠나면 맥에 close
const p3 = await phone();
assert.deepEqual(await p3.next(), { t: "ok" });
const s3 = (await macNext(m, [open1.s, s2])).s;
p3.close(1000);
assert.deepEqual(await macNext(m, [open1.s, s2]), { t: "close", s: s3 });

// 맥이 떠나면 폰도 닫힌다
const p4 = await phone();
assert.deepEqual(await p4.next(), { t: "ok" });
assert.equal((await macNext(m, [open1.s, s2, s3])).t, "open");
m.close(1000);
assert.equal((await p4.next()).code, 4004);

// 맥이 없으면 등록한 폰은 nomac을 받는다 (폰이 닫는다)
await sleep(200);
const p5 = await phone();
assert.deepEqual(await p5.next(), { t: "nomac" });
p5.close(1000);

// 같은 맥 토큰으로는 다시 붙는다. QR 시간이 끝나면 (left 0) 등록 토큰은 더 못 쓴다
const m2 = await mac();
assert.deepEqual(await m2.next(), { t: "hello" });
m2.send(JSON.stringify({ t: "allow", phones: [sha(phoneToken)], pair: null }));
await sleep(300);
await assert.rejects(phone(pairToken));
m2.close(1000);

// 예전 판(v1) 주소는 410, 방 이름이 아니면 404
const http = base.replace("ws", "http");
assert.equal((await fetch(`${http}/v1/${room}?side=phone`)).status, 410);
assert.equal((await fetch(`${http}/v2/nope`)).status, 404);
console.log("중계 서버 시험 통과");
process.exit(0);
