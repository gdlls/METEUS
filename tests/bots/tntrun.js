// S15 (TNT Run + infinite parkour): two bots go lobby -> game selector -> TNT Run (tntlobby1 on the
// arcade server) and join a match. Countdown, spread out, plates on: the plate under the start point
// falls with its sand and TNT. B leaves the arena box: eliminated (spectator), A wins. Checks the
// record, rating by place, totals, the lobby return and the clone release. Then A starts the infinite
// parkour in tntlobby1, makes a jump (score 1), falls (run over, best score stored).
// node tntrun.js <host> <port>
const path = require('node:path')
const fs = require('node:fs')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const nbt = require(path.join(runtime, 'node_modules', 'prismarine-nbt'))
const { Vec3 } = require(path.join(runtime, 'node_modules', 'vec3'))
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
    bot.bars = []
    bot.logins = 0
    bot.on('message', (m, position) => (position === 'game_info' ? bot.bars : bot.lines).push(m.toString()))
    bot._client.on('action_bar', p => bot.bars.push(JSON.stringify(p.text)))
    bot._client.on('login', () => bot.logins++)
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
      setTimeout(() => resolve({ text: JSON.stringify(simple), actions: findActions(simple) }), 250)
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
const dimension = name => cmd('arcade-1', `execute as ${name} run data get entity ${name} Dimension`).match(/"minecraft:([a-z0-9_]+)"/)?.[1]
const counter = (name, mode, stat) => Number(psql(`select coalesce(max(value),0) from net.stat_counter s join net.player p using (uuid) where p.name='${name}' and s.mode='${mode}' and s.stat='${stat}'`))

async function toTntRun (bot) {
  const d = nextDialog(bot)
  bot.chat('/games')
  const games = await d
  bot.physicsEnabled = false
  const logins = bot.logins
  click(bot, games.actions[5]) // BedWars, SkyWars, PvP, The Bridge, Build Battle, TNT Run (no modes: straight there)
  await until(() => bot.logins > logins, 30000) // a slow host can take ~20 s for the switch
  await sleep(2500)
  bot.physicsEnabled = true
}

;(async () => {
  const before = Number(psql("select count(*) from net.match where mode='tntrun'"))
  const releasedBefore = Number(cmd('arcade-1', 'meteuscore worlds').match(/released=(\d+)/)[1])
  const a = await join('TrA')
  const b = await join('TrB')
  await sleep(1500)
  const winsBefore = counter('TrA', 'tntrun', 'wins')
  await toTntRun(a)
  await toTntRun(b)
  check(dimension('TrA') === 'tntlobby1' && dimension('TrB') === 'tntlobby1', 'both bots in the TNT Run lobby (tntlobby1)')
  check(a.inventory.slots.some(s => s?.name === 'compass') && a.inventory.slots.some(s => s?.name === 'book'), 'lobby hotbar (play, stats)')
  a.chat('/tntrun join')
  await sleep(800)
  b.chat('/tntrun join')
  await sleep(1500)
  const world = dimension('TrA')
  check(world?.startsWith('tr_') && dimension('TrB') === world, `both in the same TNT Run clone (${world})`)
  const arenaId = world.replace(/^tr_/, '').replace(/_\d+$/, '')
  const arena = JSON.parse(fs.readFileSync(path.join(repo, 'content', 'tntrun', 'arenas', `${arenaId}.json`), 'utf-8'))

  const spread = await until(() => saw(a, '흩어지세요'), 40000)
  check(spread, 'lobby countdown (30 s) then spread out at the start point')
  const started = await until(() => saw(a, '발판이 1초 후'), 15000)
  check(started, 'plate countdown')
  await sleep(1500)
  check(a.inventory.slots.some(it => it?.name === 'feather' && it?.count === 3), 'runner received 3 double-jump feathers')
  // The plate under the start point falls (with its sand and TNT) a moment after the start.
  const s = arena.start
  const block = () => cmd('arcade-1', `execute in minecraft:${world} if block ${Math.floor(s.x)} ${Math.floor(s.y)} ${Math.floor(s.z)} minecraft:air`)
  const fell = await until(() => /passed/i.test(block()), 6000)
  check(fell, `start plate fell (${block().trim()})`)

  // B leaves the arena box: out, A wins.
  let from = a.lines.length
  cmd('arcade-1', `execute in minecraft:${world} run tp TrB ${arena.box[0][0] + 30} ${s.y} ${arena.box[0][2] + 30}`)
  const out = await until(() => saw(a, 'TrB 님 탈락', from), 8000)
  check(out, 'B out of the arena box is eliminated')
  const won = await until(() => saw(a, '이겼습니다', from), 5000)
  check(won, 'A wins as the last runner')
  await until(() => Number(psql("select count(*) from net.match where mode='tntrun'")) > before, 10000)
  const rated = psql("select p.name || ':' || r.elo from net.rating r join net.player p using (uuid) where p.name in ('TrA','TrB') and r.mode='tntrun' order by p.name")
  check(rated.split('\n').length === 2, `match recorded, ratings ${rated.replace(/\n/g, ' ')}`)
  check(counter('TrA', 'tntrun', 'wins') === winsBefore + 1, `A's wins +1 (${counter('TrA', 'tntrun', 'wins')})`)
  const home = await until(() => dimension('TrA') === 'tntlobby1' && dimension('TrB') === 'tntlobby1', 20000)
  check(home, 'both back in tntlobby1 after the end time')
  check(await until(() => Number(cmd('arcade-1', 'meteuscore worlds').match(/released=(\d+)/)[1]) > releasedBefore, 10000), 'match clone released')

  // Infinite parkour (ajParkour area "tnt1" in tntlobby1).
  await sleep(1000)
  from = a.lines.length
  const bestBefore = counter('TrA', 'parkour', 'endless')
  a.chat('/parkour endless tnt1')
  check(await until(() => saw(a, '무한 파쿠르 시작', from), 5000), 'infinite parkour started')
  await sleep(1500)
  check(a.inventory.slots.some(s => s?.name === 'chest') && a.inventory.slots.some(s => s?.name === 'red_bed'), 'parkour items (block selector, quit)')
  // The jump blocks come from the palette in content (every group: wool, cherry, copper, deep dark, ...).
  const endless = JSON.parse(fs.readFileSync(path.join(repo, 'content', 'parkour-endless.json'), 'utf-8'))
  const paletteBlocks = new Set(endless.palette.flatMap(e => e.blocks.map(b => b.toLowerCase())))
  const palette = { test: name => paletteBlocks.has(name) }
  // ajParkour's next block: 2-3 blocks away along x or z, at most one up or down from the block under the bot.
  // The bot came back to tntlobby1 a moment ago and its chunks may still be arriving (75 a second): look again
  // until the column holding the next block has loaded, as a player would see it appear.
  const findNext = () => {
    const under = a.entity.position.floored().offset(0, -1, 0)
    return a.findBlocks({ matching: bl => palette.test(bl.name), maxDistance: 6, count: 40 })
      .map(p => new Vec3(p.x, p.y, p.z))
      .filter(p => (p.x === under.x) !== (p.z === under.z) && Math.abs(p.x - under.x) + Math.abs(p.z - under.z) <= 3 &&
        Math.abs(p.x - under.x) + Math.abs(p.z - under.z) >= 2 && Math.abs(p.y - under.y) <= 1)
      .sort((p, q) => p.distanceTo(under) - q.distanceTo(under))[0]
  }
  let next = findNext()
  for (let waited = 0; !next && waited < 6000; waited += 250) {
    await sleep(250)
    next = findNext()
  }
  if (!next) {
    // what the client has around it, to tell a missing chunk from a missing block
    const pos = a.entity.position.floored()
    const near = a.findBlocks({ matching: bl => palette.test(bl.name), maxDistance: 10, count: 60 }).map(p => `${p.x},${p.y},${p.z}`)
    const under = a.blockAt(pos.offset(0, -1, 0))
    console.log(`DIAG bot at ${pos} under=${under ? under.name : 'unloaded'} palette blocks within 10: ${near.join(' ') || 'none'}`)
    console.log('DIAG server: ' + cmd('arcade-1', `execute in minecraft:tntlobby1 run data get entity TrA Pos`).trim())
  }
  check(next, `next jump block shown (${next})`)
  if (next) cmd('arcade-1', `execute in minecraft:tntlobby1 run tp TrA ${next.x + 0.5} ${next.y + 1.3} ${next.z + 0.5}`)
  check(await until(() => a.bars.some(l => l.includes('점수') && l.includes('"1"')), 4000), `jump scored (${a.bars.slice(-1)[0]?.slice(0, 120)})`)
  from = a.lines.length
  cmd('arcade-1', `execute in minecraft:tntlobby1 run tp TrA ~ ~-6 ~`)
  check(await until(() => saw(a, '떨어졌습니다', from), 5000), 'falling ends the run')
  await sleep(1500)
  check(counter('TrA', 'parkour', 'endless') >= Math.max(1, bestBefore), `best score stored (${counter('TrA', 'parkour', 'endless')})`)
  check(a.inventory.slots.some(s => s?.name === 'compass'), 'lobby hotbar given back after the run')
  results.forEach(r => console.log(r))
  for (const bot of [a, b]) bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 200000)
