// S11 (SkyWars): two bots go lobby -> game selector -> SkyWars solo (straight into a match) and wait in
// glass cages. A (VIP) votes OP chests and the Armorer kit, B (no rank) is refused the vote screen. The
// match starts: votes applied, cages open, chests filled, damage off during the PvP timer. A hits B, B
// falls below the quick-death line: A gets the kill and wins. Checks the rewards (coins x VIP), the
// match record, ratings and totals, the spectator, the health under the name, and that both go back to
// the SkyWars lobby and the clone is released. node skywars.js <host> <port>
const path = require('node:path')
const fs = require('node:fs')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const nbt = require(path.join(runtime, 'node_modules', 'prismarine-nbt'))
const [host, port] = process.argv.slice(2)
const repo = path.resolve(__dirname, '..', '..')
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const env = { ...process.env, PYTHONIOENCODING: 'utf-8', MSYS_NO_PATHCONV: '1' }
const cmd = (target, text) => execFileSync('python', [path.join(repo, 'tools', 'run.py'), 'cmd', target, text], { encoding: 'utf-8', env })
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()
const CONFIG_PACKETS = new Set(['settings', 'custom_payload', 'finish_configuration', 'keep_alive', 'pong', 'resource_pack_receive',
  'select_known_packs', 'configuration_acknowledged', 'cookie_response', 'custom_click_action', 'login_acknowledged'])

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
    bot.lines = []
    bot.titles = []
    bot.board = {}
    bot.logins = 0
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('set_title_text', p => bot.titles.push(JSON.stringify(p.text)))
    bot._client.on('login', () => bot.logins++)
    bot._client.on('scoreboard_score', p => { if (p.itemName?.startsWith('l')) bot.board[p.itemName] = JSON.stringify(p.display ?? p.numberFormat ?? p) })
    const write = bot._client.write.bind(bot._client)
    bot._client.write = (packet, params) => {
      if (bot._client.state === 'configuration' && !CONFIG_PACKETS.has(packet)) return
      write(packet, params)
    }
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', r => reject(new Error(name + ' kicked ' + JSON.stringify(r))))
    bot.once('error', reject)
  })
}

function findActions (node, out = []) {
  if (Array.isArray(node)) node.forEach(n => findActions(n, out))
  else if (node && typeof node === 'object') {
    if (typeof node.type === 'string' && node.type.includes('custom')) out.push(node)
    Object.values(node).forEach(v => findActions(v, out))
  }
  return out
}
const varint = n => { const out = []; do { let b = n & 0x7f; n >>>= 7; if (n) b |= 0x80; out.push(b) } while (n); return Buffer.from(out) }
function click (bot, action) {
  const tag = nbt.comp(Object.fromEntries(Object.entries(action.additions ?? {}).map(([k, v]) => [k, Array.isArray(v) ? nbt.intArray(v) : nbt.string(String(v))])))
  const named = nbt.writeUncompressed({ type: 'compound', name: '', value: tag.value }, 'big')
  const anonymous = Buffer.concat([named.subarray(0, 1), named.subarray(3)])
  const id = Buffer.from(action.id, 'utf8')
  bot._client.writeRaw(Buffer.concat([varint(0x41), varint(id.length), id, varint(anonymous.length), anonymous]))
}
function nextDialog (bot, ms = 6000) {
  return new Promise((resolve, reject) => {
    const t = setTimeout(() => reject(new Error('no dialog')), ms)
    bot._client.once('show_dialog', p => {
      clearTimeout(t)
      const raw = p.dialog.data ?? p.dialog
      const simple = raw && raw.type === 'compound' ? nbt.simplify(raw) : raw
      // buttons: the dialog's own buttons in order (the exit button is separate)
      setTimeout(() => resolve({ text: JSON.stringify(simple), actions: findActions(simple),
        buttons: (simple?.actions ?? []).map(b => findActions(b)[0]).filter(Boolean) }), 250)
    })
  })
}
async function until (fn, ms) {
  const start = Date.now()
  while (Date.now() - start < ms) {
    if (fn()) return true
    await sleep(200)
  }
  return false
}
const saw = (bot, text, from = 0) => bot.lines.slice(from).some(l => l.includes(text))
const dimension = name => cmd('skywars-1', `execute as ${name} run data get entity ${name} Dimension`).match(/"minecraft:([a-z0-9_]+)"/)?.[1]
const coins = name => Number(psql(`select coalesce(max(w.coins),0) from net.wallet w join net.player p using (uuid) where p.name='${name}'`))
const counter = (name, stat) => Number(psql(`select coalesce(max(value),0) from net.stat_counter s join net.player p using (uuid) where p.name='${name}' and s.mode='skywars' and s.stat='${stat}'`))

/** Lobby -> /games -> SkyWars -> solo: the bot ends up waiting in a solo match on the SkyWars server. */
async function toSkyWars (bot) {
  let d = nextDialog(bot)
  bot.chat('/games')
  d = await d
  const modes = nextDialog(bot)
  click(bot, d.actions[1]) // BedWars, SkyWars, ...
  const m = await modes
  bot.physicsEnabled = false
  const logins = bot.logins
  click(bot, m.actions[1]) // hub, solo, team
  await until(() => bot.logins > logins, 30000) // a slow host can take ~20 s for the switch
  await sleep(2500)
  bot.physicsEnabled = true
}

;(async () => {
  const before = Number(psql("select count(*) from net.match where mode='skywars'"))
  const releasedBefore = Number(cmd('skywars-1', 'meteuscore worlds').match(/released=(\d+)/)[1])
  const a = await join('SwA')
  const b = await join('SwB')
  await sleep(1500)
  cmd('proxy', 'rank SwA set vip')
  cmd('proxy', 'rank SwB remove vip')
  await sleep(1500)
  const xpBefore = counter('SwA', 'xp')
  const winsBefore = counter('SwA', 'wins')
  await toSkyWars(a)
  await toSkyWars(b)
  const world = dimension('SwA')
  check(a.logins >= 2 && b.logins >= 2 && world?.startsWith('sw_') && dimension('SwB') === world, `both bots in the same SkyWars clone (${world})`)
  const map = JSON.parse(fs.readFileSync(path.join(repo, 'content', 'skywars', 'maps',
    fs.readdirSync(path.join(repo, 'content', 'skywars', 'maps')).find(f => f.replace('.json', '').toLowerCase() === world.replace(/^sw_/, '').replace(/_\d+$/, '')))))
  await sleep(800)
  const floor = a.blockAt(a.entity.position.offset(0, -0.5, 0))
  check(floor && floor.name.includes('glass'), `A waits in a glass cage (${floor?.name})`)
  check(a.inventory.slots.some(s => s?.name === 'compass') && a.inventory.slots.some(s => s?.name === 'ender_eye'), 'waiting hotbar: vote and kit items')

  // B has no rank: the vote screen is refused.
  let from = b.lines.length
  b.chat('/sw vote')
  check(await until(() => saw(b, 'VIP', from), 4000), 'vote refused without VIP')

  // A votes OP chests and the Armorer kit.
  let d = nextDialog(a)
  a.chat('/sw vote')
  d = await d
  check(d.actions.length >= 5, `vote screen with the five categories (${d.actions.length} buttons)`)
  let o = nextDialog(a)
  click(a, d.actions[0]) // chest
  o = await o
  from = a.lines.length
  const back = nextDialog(a)
  click(a, o.buttons[2]) // basic, normal, op, random
  await back.catch(() => null)
  check(await until(() => saw(a, 'OP', from), 4000), 'A voted OP chests')
  a.setQuickBarSlot(0)
  const kits = nextDialog(a)
  await sleep(300)
  a.activateItem()
  const k = await kits
  from = a.lines.length
  click(a, k.buttons[0]) // armorer
  check(await until(() => saw(a, '투표', from), 4000), 'A voted the Armorer kit')
  a.deactivateItem()

  // The countdown (15 s) and the start.
  const started = await until(() => a.titles.some(t => t.includes('시작')), 40000)
  check(started, 'match started after the countdown')
  await sleep(1500)
  check(saw(a, 'OP') && a.lines.some(l => l.includes('투표 결과') && l.includes('OP')), `votes applied (${a.lines.filter(l => l.includes('투표 결과')).pop()?.slice(0, 140)})`)
  const below = a.blockAt(a.entity.position.offset(0, 2.5, 0))
  check(!below || !below.name.includes('glass'), 'cage opened (no glass roof)')
  check(a.inventory.slots.some(s => s && /chestplate|helmet|leggings|boots/.test(s.name)), `kit given (${a.inventory.slots.filter(Boolean).map(s => s.name).join(',').slice(0, 120)})`)
  const [cx, cy, cz] = map.chests[0]
  const chest = cmd('skywars-1', `execute in minecraft:${world} run data get block ${cx} ${cy} ${cz} Items`)
  check(/id/.test(chest), `chests filled (${chest.trim().slice(0, 100)})`)
  check(Object.values(a.board).some(l => l.includes('남은 플레이어')), 'match board shows players left')

  // PvP timer: A's hit does nothing.
  cmd('skywars-1', 'tp SwA SwB')
  await sleep(1200)
  const target = a.players.SwB?.entity
  if (target) a.attack(target)
  await sleep(600)
  const health = Number(cmd('skywars-1', 'data get entity SwB Health').match(/([\d.]+)f/)?.[1])
  check(health === 20, `no damage during the PvP timer (B health ${health})`)

  // After the timer: A hits B (with a sword, so B cannot heal it back before the check), B falls below the quick-death line; A gets the kill and wins.
  await until(() => saw(a, 'PvP가 켜졌습니다'), 15000)
  cmd('skywars-1', 'item replace entity SwA weapon.mainhand with diamond_sword')
  await sleep(700)
  if (a.players.SwB?.entity) a.attack(a.players.SwB.entity)
  await sleep(150)
  const healthAfter = Number(cmd('skywars-1', 'data get entity SwB Health').match(/([\d.]+)f/)?.[1])
  check(healthAfter < 20, `the hit hurts once PvP is on (B health ${healthAfter})`)
  from = a.lines.length
  cmd('skywars-1', `execute in minecraft:${world} run tp SwB ${map.spectate[0]} -20 ${map.spectate[2]}`)
  const won = await until(() => saw(a, '승리했습니다', from), 15000)
  check(won, `A wins (${a.titles.slice(-2).join(' ').slice(0, 120)})`)
  check(saw(a, 'SwB', from), 'kill message shown')
  await sleep(1500)
  const mode = cmd('skywars-1', 'data get entity SwB playerGameType').match(/: (\d)/)?.[1]
  check(mode === '3', `B watches as a spectator (game type ${mode})`)
  const objective = cmd('skywars-1', 'scoreboard objectives list')
  check(objective.includes('❤'), `health under the name (${objective.trim().slice(0, 80)})`)

  await until(() => Number(psql("select count(*) from net.match where mode='skywars'")) > before, 10000)
  const rated = psql("select p.name || ':' || r.elo || ':' || r.games from net.rating r join net.player p using (uuid) where p.name in ('SwA','SwB') and r.mode='skywars:solo' order by p.name")
  check(Number(psql("select count(*) from net.match where mode='skywars'")) > before && rated.split('\n').length === 2, `match recorded, ratings ${rated.replace(/\n/g, ' ')}`)
  await sleep(1000)
  check(counter('SwA', 'wins') === winsBefore + 1 && counter('SwA', 'xp') === xpBefore + 6, `A's totals: wins +1, xp +6 (kill 1 + win 5) -> ${counter('SwA', 'xp')}`)
  check(saw(a, '+12 코인'), `reward: (1 kill + 5 win) x VIP 2 = 12 coins (${a.lines.filter(l => l.includes('코인')).pop()})`)

  // 15 s after the match both are back in the SkyWars lobby, the clone is released.
  const home = await until(() => dimension('SwA') === 'swlobby7' && dimension('SwB') === 'swlobby7', 30000)
  check(home, 'both back in the SkyWars lobby after the match')
  check(await until(() => Number(cmd('skywars-1', 'meteuscore worlds').match(/released=(\d+)/)[1]) > releasedBefore, 10000), 'match clone released')
  await sleep(1000)
  const names = a.inventory.slots.filter(Boolean).map(s => s.name)
  check(names.includes('compass') && names.includes('red_bed'), `lobby hotbar back (${names.join(',')})`)
  const errors = cmd('skywars-1', 'meteuscore commands')
  check(!errors.includes('Exception'), 'no command errors')
  results.forEach(r => console.log(r))
  for (const bot of [a, b]) bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 240000)
