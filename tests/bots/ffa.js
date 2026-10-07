// FFA: two bots pick Sword, stand together, challenge by hitting, hit back to start, fight to the end.
// node ffa.js <host> <port>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port] = process.argv.slice(2)
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', fakeHost: 'pvp.meteus.xgs.kr' })
    bot.lines = []
    bot.titles = []
    bot.on('message', m => bot.lines.push(m.toString()))
    bot.on('title', t => bot.titles.push(typeof t === 'string' ? t : JSON.stringify(t)))
    bot._client.on('set_title_text', p => bot.titles.push(JSON.stringify(p.text)))
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', r => reject(new Error('kicked ' + JSON.stringify(r))))
    bot.once('error', reject)
  })
}

async function fight (bot, enemyName, until) {
  while (!until()) {
    const enemy = bot.players[enemyName]?.entity
    if (enemy) {
      await bot.lookAt(enemy.position.offset(0, 1.6, 0), true)
      const d = bot.entity.position.distanceTo(enemy.position)
      bot.setControlState('forward', d > 2.5)
      bot.setControlState('sprint', d > 4)
      if (d < 3.2) bot.attack(enemy)
    }
    await sleep(550)
  }
  bot.clearControlStates()
}

const rcon = c => execFileSync('python', [path.join(__dirname, '..', '..', 'tools', 'run.py'), 'cmd', 'pvp-1', c],
  { encoding: 'utf-8', env: { ...process.env, PYTHONIOENCODING: 'utf-8' } })

;(async () => {
  const a = await join('FfaA')
  const b = await join('FfaB')
  await sleep(1500)
  a.chat('/ffa sword')
  b.chat('/ffa sword')
  await sleep(1500)
  check(a.lines.some(l => l.includes('FFA에 입장')), 'kit choice moves to the FFA area')
  rcon('execute in minecraft:pvp_kit_arena run tp FfaA 311.5 65 497.5 0 0')
  rcon('execute in minecraft:pvp_kit_arena run tp FfaB 311.5 65 499.5 180 0')
  await sleep(1500)
  let enemy = a.players.FfaB?.entity
  if (enemy) { await a.lookAt(enemy.position.offset(0, 1.6, 0), true); a.attack(enemy) }
  await sleep(1000)
  check(b.lines.some(l => l.includes('결투를 신청')), 'first hit is a challenge')
  enemy = b.players.FfaA?.entity
  if (enemy) { await b.lookAt(enemy.position.offset(0, 1.6, 0), true); b.attack(enemy) }
  await sleep(4500)
  check(a.titles.some(t => t.includes('FIGHT')), 'hitting back starts the fight (3-2-1)')
  let over = false
  const done = () => over || a.lines.concat(b.lines).some(l => l.includes('처치했습니다'))
  await Promise.race([Promise.all([fight(a, 'FfaB', done), fight(b, 'FfaA', done)]), sleep(60000)])
  over = true
  await sleep(2500)
  const winner = a.lines.some(l => l.includes('처치했습니다')) ? a : b
  const loser = winner === a ? b : a
  check(winner.lines.some(l => l.includes('처치했습니다')) && loser.lines.some(l => l.includes('패배')), `result messages (${winner.username} won)`)
  check(Math.abs(winner.entity.position.x - 311.5) < 3 && Math.abs(loser.entity.position.x - 584.5) < 3,
    `winner back in FFA, loser in hub (${winner.entity.position.x.toFixed(1)}, ${loser.entity.position.x.toFixed(1)})`)
  results.forEach(r => console.log(r))
  a.quit(); b.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
