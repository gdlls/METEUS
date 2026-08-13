/**
 * 실제 아레나 스폰(305.5, 65, 528.5) 주변 블록 조회 — RNCP 시뮬레이션 판정 조건 확인용.
 */
const mineflayer = require('mineflayer');
const HOST = process.env.AC_HOST || '127.0.0.1';
const PORT = parseInt(process.env.AC_PORT || '25577');
const NAME = 'PROBE' + Math.floor(Math.random() * 900 + 100);

const bot = mineflayer.createBot({ host: HOST, port: PORT, username: NAME, auth: 'offline', version: '1.21.11' });
let log = (s) => console.log('[probe] ' + s);
let sleep = (ms) => new Promise(r => setTimeout(r, ms));

bot.on('kicked', (r) => { log('KICKED: ' + r); process.exit(3); });
bot.on('windowOpen', (window) => {
  const t = window.title && window.title.value && window.title.value.text && window.title.value.text.value;
  if (t && String(t).includes('킷')) setTimeout(() => { try { bot.clickWindow(11, 0, 0); } catch (e) {} }, 800);
});
let spawnResolve;
const spawned = new Promise(r => { spawnResolve = r; });
bot.on('spawn', () => { log('spawned at ' + bot.entity.position); spawnResolve(); setTimeout(() => bot.chat('/kit'), 1500); });
bot.on('end', () => process.exit(0));

function inArena() {
  const p = bot.entity.position;
  return Math.abs(p.x - 305.5) < 150 && Math.abs(p.z - 528.5) < 150;
}

async function query() {
  const cx = 305, cz = 528;
  for (let x = cx - 1; x <= cx + 2; x++) {
    for (let z = cz - 1; z <= cz + 2; z++) {
      let line = `(${x},${z}): `;
      for (let y = 62; y <= 68; y++) {
        let b = null;
        try { b = bot.blockAt({ x, y, z }); } catch (e) {}
        const name = b && b.name ? b.name : '?';
        line += `y${y}=${name} `;
      }
      log(line);
    }
  }
}

async function main() {
  await spawned;
  const t0 = Date.now();
  while (Date.now() - t0 < 15000) {
    if (inArena()) {
      await sleep(800);
      log('in arena at ' + bot.entity.position);
      await query();
      log('DONE');
      bot.quit();
      return;
    }
    await sleep(300);
  }
  log('FAIL: not in arena, pos=' + bot.entity.position);
  bot.quit();
}
setTimeout(() => main().catch((e) => { log('FATAL ' + (e && e.stack || e)); process.exit(1); }), 0);
