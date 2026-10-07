// Combo (McDuels Combo on 1.21.11): two bots queue ranked Combo and fight. While fighting: no attack
// cooldown, 4-tick hit invulnerability, the Combo knockback lift, and Grim's movement checks off (reach
// stays on); after the duel everything is back to normal. node combo.js <host> <port>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port] = process.argv.slice(2)
const repo = path.resolve(__dirname, '..', '..')
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const env = { ...process.env, PYTHONIOENCODING: 'utf-8', MSYS_NO_PATHCONV: '1' }
const console_ = text => execFileSync('python', [path.join(repo, 'tools', 'run.py'), 'cmd', 'pvp-1', text], { encoding: 'utf-8', env })

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', fakeHost: 'pvp.meteus.xgs.kr' })
    bot.lines = []
    bot.lifts = []
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('entity_velocity', p => {
      if (bot.entity && p.entityId === bot.entity.id) bot.lifts.push(p.velocity ? p.velocity.y : p.velocityY / 8000)
    })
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
      if (d < 3.2) bot.attack(enemy)
    }
    await sleep(150) // much faster than the vanilla cooldown
  }
  bot.clearControlStates()
}

;(async () => {
  const a = await join('ComboA')
  const b = await join('ComboB')
  await sleep(1500)
  check(console_('meteuscore anticheat ComboA').includes('attackSpeed=4.0'), 'hub: normal attack speed')
  a.chat('/queue combo')
  await sleep(800)
  b.chat('/queue combo')
  await sleep(1500)
  check(a.lines.some(l => l.includes('Combo')), 'duel card names the Combo kit')
  const inv = a.inventory.slots.slice(36, 45).map(s => s?.name)
  check(inv[0] === 'diamond_sword' && inv[1] === 'enchanted_golden_apple' && inv.filter(n => n === 'potion').length === 4,
    `Combo kit (${inv})`)
  await sleep(3500)
  const during = console_('meteuscore anticheat ComboA')
  check(during.includes('exempt=true') && during.includes('simulation=true') && during.includes('reach=false'),
    `movement checks off, reach on (${during.trim()})`)
  check(during.includes('attackSpeed=1024.0') && during.includes('noDamageTicks=4'), 'no attack cooldown, short hit invulnerability')
  let over = false
  const done = () => over || a.lines.concat(b.lines).some(l => l.includes('듀얼에서 승리'))
  await Promise.race([Promise.all([fight(a, 'ComboB', done), fight(b, 'ComboA', done)]), sleep(60000)])
  over = true
  const lifts = a.lifts.concat(b.lifts)
  check(lifts.some(y => Math.abs(y - 0.45) < 0.02), `knockback lift 0.45 seen (${lifts.slice(0, 6).map(y => y.toFixed(2))})`)
  check(a.lines.concat(b.lines).some(l => l.includes('듀얼에서 승리')), 'the duel ends')
  await sleep(4500) // back in the hub
  const after = console_('meteuscore anticheat ComboA')
  check(after.includes('exempt=false') && after.includes('attackSpeed=4.0') && after.includes('noDamageTicks=20'), `back to normal (${after.trim()})`)
  results.forEach(r => console.log(r))
  a.quit(); b.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
