/**
 * RNCP 유형별 핵 탐지 프로브 — 실제 핵 클라이언트처럼 이동 패킷을 직접 전송한다.
 *
 * 사용법: node ac-hack-probe.js <speed|airjump|fly>
 *   speed   → 틱당 x +2.0 (과속)
 *   airjump → 틱당 y +1.0 (중력 무시 상승)
 *   fly     → 공중에서 y 고정 + 틱당 x +1.0 (낙하 없음)
 *
 * 핵심: 각 클레임의 기준을 서버가 보고하는 위치(bot.entity.position)로 사용해
 * >8블록 텔레포트 갭을 만들지 않는다 — 모든 핵 이동이 실제 판정 대상이 된다.
 */
const mineflayer = require('mineflayer');
const HOST = process.env.AC_HOST || '127.0.0.1';
const PORT = parseInt(process.env.AC_PORT || '25577');
const TYPE = process.argv[2] || 'speed';
const NAME = 'HX' + TYPE.toUpperCase().slice(0, 4) + Math.floor(Math.random() * 900 + 100);

const bot = mineflayer.createBot({ host: HOST, port: PORT, username: NAME, auth: 'offline', version: '1.21.11' });
let log = (s) => console.log(`[${TYPE}] ${s}`);
let sleep = (ms) => new Promise(r => setTimeout(r, ms));

let flags = 0;
bot.on('kicked', (r) => { log('KICKED: ' + JSON.stringify(r)); process.exit(3); });
bot.on('forcedMove', (pos) => { flags++; if (pos) log('forcedMove → ' + pos.x.toFixed(2) + ',' + pos.y.toFixed(2) + ',' + pos.z.toFixed(2)); });
bot.on('windowOpen', (window) => {
  const t = window.title && window.title.value && window.title.value.text && window.title.value.text.value;
  if (t && String(t).includes('킷')) setTimeout(() => { try { bot.clickWindow(11, 0, 0); } catch (e) {} }, 800);
});
let spawnResolve;
const spawned = new Promise(r => { spawnResolve = r; });
bot.on('spawn', () => {
  log('spawned at ' + bot.entity.position);
  bot.physicsEnabled = false;
  spawnResolve();
  setTimeout(() => bot.chat('/kit'), 1500);
});
bot.on('end', () => process.exit(0));

function inArena() {
  const p = bot.entity.position;
  return Math.abs(p.x - 311.5) < 150 && Math.abs(p.z - 497.5) < 150;
}

async function main() {
  await spawned;
  const t0 = Date.now();
  while (Date.now() - t0 < 20000) {
    if (inArena()) break;
    await sleep(300);
  }
  if (!inArena()) { log('FAIL: FFA 진입 실패'); process.exit(2); }
  await sleep(1500);
  log('start hack at ' + bot.entity.position);

  // 서버 위치 기준 — 각 틱마다 갱신해 핵 클레임을 만든다.
  const base = () => bot.entity.position;
  const N = 100; // 100틱 = 5초
  for (let i = 0; i < N; i++) {
    const b = base();
    let x = b.x, y = b.y, z = b.z;
    if (TYPE === 'speed') x += 2.0;
    else if (TYPE === 'airjump') y += 1.0;
    else if (TYPE === 'fly') { x += 1.0; } // y 고정
    bot._client.write('position_look', {
      x, y, z, yaw: 0, pitch: 0,
      flags: { onGround: TYPE !== 'speed', hasHorizontalCollision: false },
    });
    bot._client.write('player_input', { inputs: { forward: true, sprint: false } });
    await sleep(50);
  }
  await sleep(1000);
  log('forcedMoves: ' + flags + ', final server pos ' + bot.entity.position);
  log('DONE');
  bot.quit();
}
setTimeout(() => main().catch((e) => { log('FATAL ' + (e && e.stack || e)); process.exit(1); }), 0);
