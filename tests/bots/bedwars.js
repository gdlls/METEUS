// S10 (BedWars): two bots go lobby -> game selector -> BedWars 1v1 (straight into a match), the match
// starts, A breaks B's bed, B dies (final kill), A wins. Checks the sidebar, the match record and team
// rating, that the arena is a fresh clone afterwards, then rejoin: B leaves a running match, logs in
// again and is put back. node bedwars.js <host> <port>
const path = require('node:path')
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

/** Lobby -> /games -> BedWars -> 1v1: the bot ends up in a 1v1 match on a BedWars server. */
async function toBedWars (bot, mode = 5) {
  let d = nextDialog(bot)
  bot.chat('/games')
  d = await d
  const modes = nextDialog(bot)
  click(bot, d.actions[0]) // BedWars is the first game
  const m = await modes
  bot.physicsEnabled = false // the proxy is about to move the bot
  const logins = bot.logins
  click(bot, m.actions[mode]) // hub, solo, doubles, 3v3v3v3, 4v4v4v4, 1v1
  await until(() => bot.logins > logins, 30000) // a slow host can take ~20 s for the switch
  await sleep(2500)
  bot.physicsEnabled = true
}

;(async () => {
  const before = Number(psql("select count(*) from net.match where mode='bedwars'"))
  const a = await join('BwA')
  const b = await join('BwB')
  await sleep(1500)
  await toBedWars(a)
  await toBedWars(b)
  check(a.logins >= 2 && b.logins >= 2, 'both bots moved from the lobby to BedWars')
  const started = await until(() => saw(a, '게임') && a.titles.length > 0 && Object.values(a.board).some(l => l.includes('✔')), 40000)
  check(started, `1v1 match started with the PvP-style board (${Object.values(a.board).slice(0, 6).join(' | ').slice(0, 200)})`)
  const world = a.game?.dimension
  // Which arena and team: the clone is bw_<arena>; the bot nearest a team spawn is in that team.
  const arenaName = cmd('bedwars-1', 'execute as BwA run data get entity BwA Dimension').match(/"minecraft:bw_([a-z0-9_]+)"/)?.[1]
  check(arenaName, `match is in an arena clone (bw_${arenaName}, ${world})`)
  const arena = JSON.parse(execFileSync('python', ['-c', 'import yaml,json,sys;print(json.dumps(yaml.safe_load(open(sys.argv[1],encoding="utf-8"))))',
    path.join(repo, 'content', 'bedwars', 'data', 'Arenas', arenaName + '.yml')], { encoding: 'utf-8', env }))
  const teams = Object.entries(arena.Team).map(([name, t]) => ({ name, spawn: t.Spawn.split(',').map(Number), bed: t.Bed.split(',').map(Number) }))
  const near = bot => teams.reduce((best, t) => {
    const d = bot.entity.position.distanceTo(new Vec3(t.spawn[0], t.spawn[1], t.spawn[2]))
    return d < best.d ? { t, d } : best
  }, { d: 1e9 }).t
  // The team spawn teleport lands a moment after the match start packet; retry until both bots are
  // standing at different spawns instead of reading a stale position once.
  await until(() => near(a).name !== near(b).name, 8000)
  const teamA = near(a), teamB = near(b)
  check(teamA && teamB && teamA.name !== teamB.name, `bots in different teams (${teamA?.name}, ${teamB?.name})`)

  // A breaks B's bed.
  const [bx, by, bz] = teamB.bed
  const moved = new Promise(r => a.once('forcedMove', r))
  cmd('bedwars-1', `execute in minecraft:bw_${arenaName} run tp BwA ${bx + 0.5} ${by} ${bz + 2.5}`)
  await moved
  await sleep(800)
  let from = a.lines.length
  const bedBlock = [new Vec3(bx, by, bz), new Vec3(bx + 1, by, bz), new Vec3(bx - 1, by, bz), new Vec3(bx, by, bz + 1), new Vec3(bx, by, bz - 1)]
    .map(p => a.blockAt(p)).find(bl => bl && bl.name.endsWith('_bed'))
  if (bedBlock) {
    await a.lookAt(bedBlock.position.offset(0.5, 0.5, 0.5), true)
    await a.dig(bedBlock, true).catch(e => results.push('INFO dig ' + e.message))
  }
  check(bedBlock && await until(() => saw(a, '침대', from) || saw(b, '침대', 0), 6000), `B's bed broken (${bedBlock?.name})`)
  await sleep(1000)
  check(Object.values(b.board).some(l => l.includes('✘') || l.includes('"1"') || l.includes('1')), 'board shows the lost bed')

  // B dies without a bed: final kill, A wins.
  from = a.lines.length
  cmd('bedwars-1', 'kill BwB')
  const won = await until(() => a.titles.some(t => t.includes('승리') || t.includes('VICTORY')) || saw(a, '승리', from), 15000)
  check(won, `A wins (${a.titles.slice(-2).join(' ').slice(0, 120)})`)
  await until(() => Number(psql("select count(*) from net.match where mode='bedwars'")) > before, 10000)
  const rated = psql("select p.name || ':' || r.elo || ':' || r.games from net.rating r join net.player p using (uuid) where p.name in ('BwA','BwB') and r.mode='bedwars:solo' order by p.name")
  check(Number(psql("select count(*) from net.match where mode='bedwars'")) > before && rated.split('\n').length === 2, `match recorded, team ratings ${rated.replace(/\n/g, ' ')}`)
  const wins = psql("select coalesce(max(value),0) from net.stat_counter s join net.player p using (uuid) where p.name='BwA' and s.mode='bedwars' and s.stat='wins'")
  check(Number(wins) >= 1, `BedWars wins counter stored for A (${wins})`)

  const quest = await until(() => psql("select count(*) from net.quest_progress q join net.player p using (uuid) where p.name='BwA' and q.quest='bw_first_win' and q.completed_at is not null") !== '0', 8000)
  check(quest, 'winning completes the daily first-win quest')

  // After the restart countdown the clone is thrown away and a new one is leased.
  const releasedBefore = Number(cmd('bedwars-1', 'meteuscore worlds').match(/released=(\d+)/)[1])
  const reset = await until(() => Number(cmd('bedwars-1', 'meteuscore worlds').match(/released=(\d+)/)[1]) > releasedBefore, 40000)
  check(reset, 'arena clone released after the match and a fresh one leased')
  await sleep(4000)

  // Rejoin (BedWars ends a 1v1 when one side leaves, so three players in Solo): C leaves while its bed
  // stands, logs in again and is put back into the running match.
  for (const bot of [a, b]) bot.chat('/lobby')
  await sleep(3000)
  const c = await join('BwC')
  await sleep(1000)
  for (const bot of [a, b, c]) await toBedWars(bot, 1)
  const playing = await until(() => Object.values(c.board).some(l => l.includes('✔')), 70000)
  check(playing, 'three-player Solo match started')
  await sleep(2000)
  c.quit()
  await sleep(2500)
  const c2 = await join('BwC')
  const back = await until(() => cmd('bedwars-1', 'execute as BwC run data get entity BwC Dimension').includes('bw_'), 20000)
  check(back, 'C logs in again and is put back into the running match (rejoin)')
  results.forEach(r => console.log(r))
  for (const bot of [a, b, c2]) bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 300000)
