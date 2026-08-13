/**
 * RNCP 실전 테스트 봇 — 서버를 실제로 돌리며 안티치트를 검증한다.
 *
 * 사용법: node ac-test.js <mode>
 *   mode = legit  → 정상 이동만 (걷기/달리기/점프/옆걸음) — 오탐 0 목표
 *   mode = hack   → 핵 시뮬레이션 (과속 텔레포트/에어점프) — 탐지 + 롤백 목표
 *
 * 정상 이동은 mineflayer 물리(바닐라 근사)로, 핵은 클라이언트 위치 직접 조작으로
 * 시뮬레이션한다 (실제 핵처럼 클라이언트가 불가능한 위치를 보고하는 구조).
 */
const mineflayer = require('mineflayer');

const HOST = process.env.AC_HOST || '127.0.0.1';
const PORT = parseInt(process.env.AC_PORT || '25577');
const MODE = process.argv[2] || 'legit';
const NAME = (MODE === 'hack' ? 'HACK' : 'LEGIT') + Math.floor(Math.random() * 900 + 100);

let log = (s) => console.log(`[${MODE}] ${s}`);
let sleep = (ms) => new Promise(r => setTimeout(r, ms));

const bot = mineflayer.createBot({
  host: HOST, port: PORT, username: NAME,
  auth: 'offline', version: process.env.AC_VERSION || '1.21.11', // 서버(1.21.11) 패킷 세트
});

let joinedFfa = false;
let forcedMoves = [];

bot.on('kicked', (reason) => { log('KICKED: ' + reason); process.exit(3); });
bot.on('error', (e) => { log('ERROR: ' + e.message); });
bot.on('forcedMove', (pos) => {
  forcedMoves.push(Date.now());
  if (pos) log(`forcedMove(롤백?) → ${pos.x.toFixed(2)},${pos.y.toFixed(2)},${pos.z.toFixed(2)}`);
});
let lastHackMove = null;
setInterval(() => {
  // 주기적으로 서버가 알고 있는 우리 위치와 로컬 핵 위치를 대조
  if (MODE === 'hack' && hackPos && bot.entity.position) {
    log(`poscheck server=(${bot.entity.position.x.toFixed(2)},${bot.entity.position.y.toFixed(2)},${bot.entity.position.z.toFixed(2)}) local=(${hackPos.x.toFixed(2)},${hackPos.y.toFixed(2)},${hackPos.z.toFixed(2)})`);
  }
}, 3000);
bot.on('windowOpen', (window) => {
  const t = window.title && window.title.value && window.title.value.text && window.title.value.text.value;
  log(`windowOpen: ${t}`);
  // FFA 킷 선택 GUI — SWORD 슬롯 11 클릭
  if (t && String(t).includes('킷')) {
    setTimeout(() => {
      try {
        bot.clickWindow(11, 0, 0);
        log('clicked SWORD kit slot 11');
      } catch (e) { log('click error: ' + e.message); }
    }, 800);
  }
});
bot.on('windowClose', () => log('window closed'));
let spawnResolve;
const spawned = new Promise(r => { spawnResolve = r; });
bot.on('spawn', () => {
  log('spawned at ' + bot.entity.position);
  spawnResolve();
  if (MODE === 'hack') {
    // 핵 모드는 mineflayer 물리를 처음부터 끈다 — 실제 핵 클라이언트처럼
    // 자신이 보내는 패킷만 서버가 받게 한다. (정상 모드는 물리 유지)
    bot.physicsEnabled = false;
  }
  setTimeout(() => {
    log('opening /kit');
    bot.chat('/kit');
  }, 2000);
});
bot.on('chat', (username, message) => {
  if (username === bot.username) return;
  log(`chat<${username}> ${message}`);
});

// kit_arena 스폰 (311.5, 65, 497.5) 부근으로 이동했는지 — FFA 진입 판정.
function inKitArena() {
  const p = bot.entity.position;
  return Math.abs(p.x - 311.5) < 200 && Math.abs(p.z - 497.5) < 200;
}

async function waitForFfa(timeoutMs) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeoutMs) {
    if (inKitArena()) return true;
    await sleep(300);
  }
  return false;
}

async function mark(s) { bot.chat('§' + s); log('MARK ' + s); await sleep(1500); }

async function main() {
  await spawned;
  const inFfa = await waitForFfa(25000);
  if (!inFfa) { log('FAIL: FFA 진입 실패'); process.exit(2); }
  joinedFfa = true;
  log('FFA joined at ' + bot.entity.position);
  await sleep(2000);

  if (MODE === 'legit') {
    await runLegit();
  } else {
    await runHack();
  }
  log('DONE');
  await sleep(1500);
  bot.quit();
  process.exit(0);
}

// 실제 바닐라 클라이언트는 매 틱 ClientInputPacket(player_input)을 이동 패킷과 함께
// 보낸다. mineflayer는 걷기 중엔 이 패킷을 보내지 않아 RNCP 시뮬레이션이 판정을 못 하므로,
// physicsTick (물리 시뮬레이션 직후, 위치 패킷 전송 직전)마다 컨트롤 상태를 반영한
// player_input 을 전송해 실제 클라이언트와 동일한 "입력 → 이동" 순서를 만든다.
// (setInterval 브로드캐스트는 이동 패킷과 비동기라 입력이 늦게 도착해 시뮬레이션이
//  stale 입력으로 판정 → 정상 이동을 오탐하므로 사용하지 않는다.)
function startInputBroadcast() {
  bot.on('physicsTick', () => {
    const c = bot.controlState || {};
    bot._client.write('player_input', {
      inputs: {
        forward: !!c.forward,
        backward: !!c.backward,
        left: !!c.left,
        right: !!c.right,
        jump: !!c.jump,
        shift: !!c.sneak,
        sprint: !!c.sprint,
      },
    });
  });
}

async function runLegit() {
  await mark('MARK_LEGIT_START');
  const inputIv = startInputBroadcast();
  const c = bot.controlState;

  // 1) 걷기 6초
  await mark('MARK_WALK');
  bot.setControlState('forward', true);
  await sleep(6000);
  bot.setControlState('forward', false);

  // 2) 달리기(스프린트) 6초
  await mark('MARK_SPRINT');
  bot.setControlState('forward', true);
  bot.setControlState('sprint', true);
  await sleep(6000);
  bot.setControlState('sprint', false);
  bot.setControlState('forward', false);

  // 3) 점프 달리기 6초 (버니홉류)
  await mark('MARK_JUMP_SPRINT');
  bot.setControlState('forward', true);
  bot.setControlState('sprint', true);
  bot.setControlState('jump', true);
  await sleep(6000);
  bot.setControlState('jump', false);
  bot.setControlState('sprint', false);
  bot.setControlState('forward', false);

  // 4) 좌/우 옆걸음 4초
  await mark('MARK_STRAFE');
  bot.setControlState('left', true);
  await sleep(4000);
  bot.setControlState('left', false);
  bot.setControlState('right', true);
  await sleep(4000);
  bot.setControlState('right', false);

  // 5) 제자리 점프 4초
  await mark('MARK_HOP');
  bot.setControlState('jump', true);
  await sleep(4000);
  bot.setControlState('jump', false);

  await mark('MARK_LEGIT_END');
  clearInterval(inputIv);
}

// 실제 핵 클라이언트처럼 이동 패킷을 직접 전송한다. mineflayer 물리를 거치지 않으므로
// 서버는 "클라이언트가 보고한 위치" 그 자체를 받는다 — 진짜 과속/에어점프/비행과 동일.
// 주의: 시뮬레이션은 입력 이력(ClientInputPacket)을 요구하므로 이동 패킷과 함께
// 입력 패킷도 함께 보낸다 (실제 클라이언트는 둘 다 보낸다).
let hackPos = null;
function sendMovePacket(x, y, z, onGround, sprint) {
  const pos = { x, y, z, yaw: 0, pitch: 0, flags: { onGround, hasHorizontalCollision: false } };
  bot._client.write('position_look', pos);
  // 입력 패킷 — 앞으로 이동 (속도 계산에 필요)
  bot._client.write('player_input', { inputs: { forward: true, sprint: !!sprint } });
  hackPos = pos;
}

async function runHack() {
  // 보이드 낙하로 y가 내려갔을 수 있으니 아레나 지면(FFA 스폰)으로 되돌린 뒤 시작.
  // (311.5, 497.5)는 옛 스키마틱 스폰 — 실제 아레나 스폰은 (305.5, 65, 528.5).
  sendMovePacket(305.5, 65.0, 528.5, true, false);
  await mark('MARK_HACK_START');
  hackPos = { x: 305.5, y: 65.0, z: 528.5 };

  // 실제 핵 클라이언트와 동일: 클라이언트 위치 = 서버가 인정한 위치(롤백 반영) + 조작 이동량.
  // (로컬 위치를 독립 유지하면 서버 롤백을 무시한 >8블록 점프가 되어 텔레포트로 오인된다)
  const hackBase = () => ({ x: bot.entity.position.x, y: bot.entity.position.y, z: bot.entity.position.z });

  // 1) 과속 — 매 틱 2블록씩 수평 이동 (스프린트 ~0.28 b/t 의 7배).
  await mark('MARK_SPEED_HACK');
  for (let i = 0; i < 60; i++) {
    const p = hackBase();
    sendMovePacket(p.x + 2.0, p.y, p.z, false);
    await sleep(50);
  }
  await sleep(1500);

  // 2) 에어점프 — 지면 기준에서 매 틱 1블록씩 상승 (중력 무시)
  await mark('MARK_AIR_JUMP_HACK');
  for (let i = 0; i < 40; i++) {
    const p = hackBase();
    sendMovePacket(p.x, p.y + 1.0, p.z, false);
    await sleep(50);
  }
  await sleep(1500);

  // 3) 비행 호버 — 공중에서 수평 이동만 (낙하 없음)
  await mark('MARK_FLY_HACK');
  for (let i = 0; i < 60; i++) {
    const p = hackBase();
    sendMovePacket(p.x + 1.0, p.y, p.z, false);
    await sleep(50);
  }

  await mark('MARK_HACK_END');
  log('forcedMoves(롤백 감지): ' + forcedMoves.length);
}

setTimeout(() => main().catch((e) => { log('FATAL ' + (e && e.stack || e)); process.exit(1); }), 0);
