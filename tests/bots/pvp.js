// S08 (PvP server, plugin 'meteus'): two players arrive through pvp.meteus.xgs.kr.
//  - the rules window opens, /agree accepts them (stored for the PvP server and the network)
//  - chat lines follow the network style "name: message" (grey name for players)
//  - practice hub (/ffa): hitting each other starts a fight, which ends with a kill in the kill log
//  - creeper kit: a placed TNT becomes exactly one primed TNT and one TNT is used (Creper)
// node pvp.js <host> <port>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const { Vec3 } = require(path.join(runtime, 'node_modules', 'vec3'))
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
    bot.bars = []
    bot.titles = []
    bot.chats = []
    bot.windows = []
    bot.on('message', m => bot.lines.push(m.toString()))
    bot.on('actionBar', m => bot.bars.push(m.toString()))
    bot._client.on('system_chat', p => { if (p.isActionBar) bot.bars.push(JSON.stringify(p.content)) })
    bot._client.on('action_bar', p => bot.bars.push(JSON.stringify(p.text)))
    bot._client.on('set_action_bar_text', p => bot.bars.push(JSON.stringify(p.text)))
    bot._client.on('set_title_text', p => bot.titles.push(JSON.stringify(p.text)))
    bot._client.on('player_chat', p => bot.chats.push(JSON.stringify(p.unsignedChatContent ?? p.plainMessage)))
    bot.on('windowOpen', w => bot.windows.push(JSON.stringify(w.title)))
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', r => reject(new Error(name + ' kicked ' + JSON.stringify(r))))
    bot.once('error', reject)
  })
}

async function until (fn, ms = 10000) {
  const end = Date.now() + ms
  while (Date.now() < end) {
    if (fn()) return true
    await sleep(150)
  }
  return false
}

/** Walks up to the enemy (within reach), then hits once. */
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
      bot.setControlState('sprint', d > 3.5)
      if (d < 3.2) bot.attack(enemy)
    }
    await sleep(500)
  }
  bot.clearControlStates()
}

const count = (bot, name) => bot.inventory.items().filter(i => i.name === name).reduce((n, i) => n + i.count, 0)
const inHub = bot => Math.abs(bot.entity.position.x) < 40 && Math.abs(bot.entity.position.z) < 40 && bot.entity.position.y < 10

;(async () => {
  // Repeatable: the two players have not accepted the rules yet.
  psql("delete from pvp.rules_accepted where name in ('PvA','PvB'); update net.player set rules_agreed_at = null where name in ('PvA','PvB')")
  const a = await join('PvA')
  const b = await join('PvB')

  // Rules: the window opens on the first visit; /agree accepts.
  check(await until(() => a.windows.some(t => t.includes('규칙')) && b.windows.some(t => t.includes('규칙')), 8000),
    'rules window opens on the first visit')
  a.chat('/agree')
  b.chat('/agree')
  check(await until(() => a.titles.some(t => t.includes('동의 완료')) && b.titles.some(t => t.includes('동의 완료')), 6000),
    'rules accepted (title)')
  await sleep(800)
  check(psql("select count(*) from net.player where name in ('PvA','PvB') and rules_agreed_at is not null") === '2',
    'the network records the agreement (player.rules_agreed_at)')

  // Chat line style.
  a.chat('pvp chat style')
  check(await until(() => b.chats.some(c => c.includes('PvA') && c.includes(': pvp chat style')), 4000),
    `chat line "PvA: pvp chat style" (${b.chats.at(-1)})`)

  // Practice hub: hitting each other starts a fight, a kill is logged.
  const killsBefore = Number(psql("select count(*) from pvp.kill_log where killer_name in ('PvA','PvB')"))
  a.chat('/ffa')
  await sleep(600)
  b.chat('/ffa')
  check(await until(() => inHub(a) && inHub(b) && count(a, 'diamond_sword') + count(a, 'iron_sword') > 0, 8000),
    `both in the practice hub with the default kit (A at ${a.entity.position.floored()})`)
  await sleep(1500)
  await hit(a, 'PvB')
  await sleep(700)
  check(b.bars.some(l => l.includes('맞받아치면')), 'the one hit is told that hitting back starts a fight')
  await hit(b, 'PvA')
  check(await until(() => a.bars.concat(b.bars).some(l => l.includes('전투 시작')), 4000), 'hitting back starts the fight')
  const logged = () => Number(psql("select count(*) from pvp.kill_log where killer_name in ('PvA','PvB')")) > killsBefore
  const killLine = () => a.lines.concat(b.lines).find(l => l.includes('처치') || l.includes('살해'))
  let polls = 0
  const over = () => !!killLine() || (++polls % 6 === 0 && logged())
  await Promise.race([Promise.all([fight(a, 'PvB', over), fight(b, 'PvA', over)]), sleep(70000)])
  check(!!killLine(), `the fight ends with a kill (${killLine()})`)
  check(await until(logged, 5000), 'the kill is in the kill log (pvp.kill_log)')
  await sleep(4000)
  // The loser respawns in the PvP lobby: both go back to the practice hub.
  a.chat('/ffa')
  b.chat('/ffa')
  await until(() => inHub(a) && inHub(b), 8000)
  await sleep(1500)

  // Creeper kit: choose it in the hub, start a fight, place TNT.
  for (const bot of [a, b]) {
    const opened = bot.windows.length
    bot.chat('/킷메뉴')
    if (!await until(() => bot.windows.length > opened && bot.currentWindow, 4000)) continue
    const egg = bot.currentWindow.slots.find(s => s && s.slot < bot.currentWindow.inventoryStart && s.name === 'creeper_spawn_egg')
    if (egg) await bot.clickWindow(egg.slot, 0, 0)
    await sleep(500)
    if (bot.currentWindow) bot.closeWindow(bot.currentWindow)
  }
  const chosen = x => { const last = x.bars.filter(l => l.includes('선택된 킷')).at(-1) || ''; return last.includes('크리퍼') }
  check(await until(() => [a, b].every(chosen), 5000),
    'creeper kit chosen in the hub')
  await sleep(1000)
  await hit(a, 'PvB')
  await sleep(700)
  await hit(b, 'PvA')
  const armed = await until(() => count(a, 'tnt') > 0, 25000)
  check(armed, `creeper fight gives the kit (TNT x${count(a, 'tnt')})`)
  if (armed) {
    // A practice fight starts right away (no countdown), in the isolated cell.
    await sleep(400)
    const tnt = a.inventory.items().find(i => i.name === 'tnt')
    await a.equip(tnt, 'hand')
    const before = count(a, 'tnt')
    // Primed TNT lives one second (fuse 20 ticks): count the spawns, not what is left later.
    let primed = 0
    let left = null // TNT in the inventory shortly after the first prime (before the blast ends the fight)
    const onSpawn = e => {
      if (e.name !== 'tnt') return
      if (primed++ === 0) setTimeout(() => { left = count(a, 'tnt') }, 350)
    }
    a.on('entitySpawn', onSpawn)
    // The creeper kit fights in an isolated cell (thousands of blocks out); right after a boot the cell
    // may still be building, so wait until the player is there before picking a block to place on.
    await until(() => Math.abs(a.entity.position.x) > 500 || Math.abs(a.entity.position.z) > 500, 30000)
    await sleep(500)
    const feet = a.entity.position.floored()
    const ref = [new Vec3(2, -1, 0), new Vec3(-2, -1, 0), new Vec3(0, -1, 2), new Vec3(0, -1, -2)]
      .map(o => a.blockAt(feet.plus(o))).find(bl => bl && bl.boundingBox === 'block' && a.blockAt(bl.position.offset(0, 1, 0))?.name === 'air')
    // The cell may still be counting down (no building until the fight is on): try until a TNT is used.
    for (let tries = 0; ref && tries < 16 && count(a, 'tnt') === before && primed === 0; tries++) {
      await a.lookAt(ref.position.offset(0.5, 1, 0.5), true)
      // The plugin cancels the block and primes a TNT, so mineflayer's wait for the block times out.
      a.placeBlock(ref, new Vec3(0, 1, 0)).catch(() => {})
      await sleep(600)
    }
    await sleep(1200)
    a.removeListener('entitySpawn', onSpawn)
    check(ref && primed === 1, `a placed TNT becomes one primed TNT (primed=${primed}, at ${ref?.position})`)
    check(left === before - 1, `exactly one TNT is used (${before} -> ${left})`)
  }

  if (results.some(r => r.startsWith('FAIL'))) {
    for (const bot of [a, b]) {
      console.log(`--- ${bot.username} chat:`, bot.lines.slice(-12).join(' | ').slice(0, 1500))
      console.log(`--- ${bot.username} bars:`, bot.bars.slice(-6).join(' | ').slice(0, 1200))
      console.log(`--- ${bot.username} titles:`, bot.titles.slice(-6).join(' | ').slice(0, 1200))
    }
  }
  for (const bot of [a, b]) bot.quit()
  results.forEach(r => console.log(r))
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => {
  results.forEach(r => console.log(r))
  console.log('ERROR', e.message)
  process.exit(3)
})
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 170000)
