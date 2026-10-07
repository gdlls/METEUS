// S08: two bots join PvP (pvp.meteus.xgs.kr), queue for ranked Sword, fight to the end; checks the
// duel card, countdown titles, the result messages, victory/defeat titles and the stored ratings.
// node duel.js <host> <port>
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

;(async () => {
  const a = await join('DuelA')
  const b = await join('DuelB')
  await sleep(1500)
  const eloBefore = psql("select coalesce(max(elo),0) from net.rating r join net.player p using (uuid) where p.name='DuelA' and mode='pvp:sword'")
  a.chat('/queue sword')
  await sleep(800)
  b.chat('/queue sword')
  await sleep(1500)
  check(a.lines.some(l => l.includes('상대: DuelB')) && b.lines.some(l => l.includes('상대: DuelA')), 'duel card shown to both')
  await sleep(3500) // 3-2-1
  check(a.titles.some(t => t.includes('FIGHT')), 'countdown ends with FIGHT!')
  let over = false
  const done = () => over || a.lines.concat(b.lines).some(l => l.includes('듀얼에서 승리'))
  await Promise.race([Promise.all([fight(a, 'DuelB', done), fight(b, 'DuelA', done)]), sleep(60000)])
  over = true
  await sleep(1500)
  const winner = a.lines.some(l => l.includes('듀얼에서 승리')) ? a : b
  const loser = winner === a ? b : a
  check(winner.lines.some(l => l.includes('ELO')) && loser.lines.some(l => l.includes('패배')), `result messages (${winner.username} won)`)
  check(a.lines.concat(b.lines).some(l => l.includes('님에게 살해당했습니다') && l.includes('❤')), 'kill message in the killer style with health')
  check(winner.titles.some(t => t.includes('승') && t.includes('리')) && loser.titles.some(t => t.includes('패배')), 'victory and defeat titles')
  await sleep(4000)
  const rows = psql("select p.name || ':' || r.elo || ':' || r.games from net.rating r join net.player p using (uuid) where p.name in ('DuelA','DuelB') and mode='pvp:sword' order by p.name")
  check(rows.split('\n').length === 2 && !rows.includes(':0:'), `ratings stored ${rows.replace(/\n/g, ' ')} (DuelA before ${eloBefore})`)
  const matches = psql("select count(*) from net.match_player mp join net.player p using (uuid) where p.name='DuelA'")
  check(Number(matches) >= 1, `match recorded (DuelA matches: ${matches})`)
  results.forEach(r => console.log(r))
  if (process.env.DUEL_DEBUG) { console.log('A', JSON.stringify(a.lines.slice(-8))); console.log('B', JSON.stringify(b.lines.slice(-8))); console.log('posA', a.entity.position, 'posB', b.entity.position, 'hp', a.health, b.health) }
  a.quit(); b.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
