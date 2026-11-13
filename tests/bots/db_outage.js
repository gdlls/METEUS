// S19 (Database outage on the PvP server): two players fight in the practice hub; PostgreSQL is stopped
// while they fight and the fight ends during the outage. pvp-1 stays up and the players stay connected;
// once PostgreSQL is back, the PvP plugin's pending stats (kills/deaths, flushed every 5 s and kept dirty
// while the database is away) reach pvp.player_stats without loss.
// node db_outage.js <host> <port>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port] = process.argv.slice(2)
const pgCtl = path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'pg_ctl.exe')
const pgData = path.join(process.env.USERPROFILE, 'meteus-runtime', 'pgdata')
const pgLog = path.join(process.env.USERPROFILE, 'meteus-runtime', 'logs', 'postgresql.log')
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()
const pgStart = () => { try { execFileSync(pgCtl, ['start', '-D', pgData, '-l', pgLog, '-w', '-t', '30'], { stdio: 'ignore' }) } catch {} }

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', fakeHost: 'pvp.meteus.xgs.kr' })
    bot.lines = []
    bot.bars = []
    bot.kicked = false
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('action_bar', p => bot.bars.push(JSON.stringify(p.text)))
    bot._client.on('set_action_bar_text', p => bot.bars.push(JSON.stringify(p.text)))
    bot.on('end', () => { bot.kicked = true })
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', r => reject(new Error(name + ' kicked ' + JSON.stringify(r))))
    bot.once('error', reject)
  })
}

async function until (fn, ms = 10000) {
  const end = Date.now() + ms
  while (Date.now() < end) {
    if (fn()) return true
    await sleep(200)
  }
  return false
}

async function hit (bot, enemyName) {
  const end = Date.now() + 8000
  while (Date.now() < end) {
    const enemy = bot.players[enemyName]?.entity
    if (!enemy) { await sleep(200); continue }
    await bot.lookAt(enemy.position.offset(0, 1.6, 0), true)
    if (bot.entity.position.distanceTo(enemy.position) < 2.8) {
      bot.clearControlStates()
      bot.attack(enemy)
      return true
    }
    bot.setControlState('forward', true)
    await sleep(150)
  }
  bot.clearControlStates()
  return false
}

async function fight (bot, enemyName, over) {
  while (!over()) {
    const enemy = bot.players[enemyName]?.entity
    if (enemy) {
      await bot.lookAt(enemy.position.offset(0, 1.6, 0), true)
      const d = bot.entity.position.distanceTo(enemy.position)
      bot.setControlState('forward', d > 2.5)
      if (d < 3.2) bot.attack(enemy)
    }
    await sleep(500)
  }
  bot.clearControlStates()
}

const stats = () => psql("select coalesce(sum(kills),0) || '/' || coalesce(sum(deaths),0) from pvp.player_stats where name in ('DbA','DbB')")

;(async () => {
  const a = await join('DbA')
  const b = await join('DbB')
  await sleep(2500)
  for (const bot of [a, b]) bot.chat('/agree')
  await sleep(1500)
  for (const bot of [a, b]) if (bot.currentWindow) bot.closeWindow(bot.currentWindow)
  a.chat('/ffa')
  await sleep(500)
  b.chat('/ffa')
  await sleep(2500)
  await sleep(6000) // the join-time stats rows are written
  const before = stats()
  const [killsBefore] = before.split('/').map(Number)

  await hit(a, 'DbB')
  await sleep(600)
  await hit(b, 'DbA')
  check(await until(() => a.bars.concat(b.bars).some(l => l.includes('전투 시작')), 5000), 'practice fight starts')

  // PostgreSQL goes away mid-fight.
  execFileSync(pgCtl, ['stop', '-D', pgData, '-m', 'fast', '-w', '-t', '30'], { stdio: 'ignore' })
  const killLine = () => a.lines.concat(b.lines).find(l => l.includes('살해') || l.includes('처치'))
  await Promise.race([Promise.all([fight(a, 'DbB', () => !!killLine()), fight(b, 'DbA', () => !!killLine())]), sleep(60000)])
  check(!!killLine(), `the fight ends during the outage (${killLine()})`)
  await sleep(7000) // at least one stats flush fails while the database is down
  a.chat('/ffa')
  await sleep(1500)
  check(!a.kicked && !b.kicked && a.entity && b.entity, 'pvp-1 stays up and both players stay connected')

  // Back: the pending stats are written.
  pgStart()
  const recovered = await until(() => {
    try { return Number(stats().split('/')[0]) > killsBefore } catch { return false }
  }, 30000)
  check(recovered, `the kill reaches pvp.player_stats once PostgreSQL is back (${before} -> ${stats()})`)

  for (const bot of [a, b]) bot.quit()
  results.forEach(r => console.log(r))
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => {
  pgStart()
  results.forEach(r => console.log(r))
  console.log('ERROR', e.message)
  process.exit(3)
})
setTimeout(() => {
  pgStart()
  results.forEach(r => console.log(r))
  console.log('TIMEOUT')
  process.exit(4)
}, 150000)
