// S12 (The Bridge): two bots go lobby -> game selector -> The Bridge 1v1 (straight into a match on the
// arcade server). A tries a level-locked kit (refused), takes Light Tank and the red base; the match
// starts (full lobby: 15 s). B hits A and A dies: B gets the kill, A is back at its base with the kit.
// A jumps into B's portal five times: every point resets the round (cages, titles), the fifth wins.
// Checks the record, team rating, totals, the return to tblobby and the clone release.
// node bridge.js <host> <port>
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
    bot.logins = 0
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('set_title_text', p => bot.titles.push(JSON.stringify(p.text)))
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
const dimension = name => cmd('arcade-1', `execute as ${name} run data get entity ${name} Dimension`).match(/"minecraft:([a-z0-9_]+)"/)?.[1]
const counter = (name, stat) => Number(psql(`select coalesce(max(value),0) from net.stat_counter s join net.player p using (uuid) where p.name='${name}' and s.mode='bridge' and s.stat='${stat}'`))

async function toBridge (bot) {
  let d = nextDialog(bot)
  bot.chat('/games')
  d = await d
  const modes = nextDialog(bot)
  click(bot, d.actions[3]) // BedWars, SkyWars, PvP, The Bridge, ...
  const m = await modes
  bot.physicsEnabled = false
  const logins = bot.logins
  click(bot, m.actions[1]) // hub, 1v1, 2v2, 4v4
  await until(() => bot.logins > logins, 30000) // a slow host can take ~20 s for the switch
  await sleep(2500)
  bot.physicsEnabled = true
}

;(async () => {
  const before = Number(psql("select count(*) from net.match where mode='bridge'"))
  const releasedBefore = Number(cmd('arcade-1', 'meteuscore worlds').match(/released=(\d+)/)[1])
  const a = await join('TbA')
  const b = await join('TbB')
  await sleep(1500)
  cmd('proxy', 'rank TbA remove vip')
  const winsBefore = counter('TbA', 'wins')
  await toBridge(a)
  await toBridge(b)
  const world = dimension('TbA')
  check(world?.startsWith('tb_') && dimension('TbB') === world, `both bots in the same Bridge clone (${world})`)
  const arenaId = world.replace(/^tb_/, '').replace(/_\d+$/, '')
  const arena = JSON.parse(fs.readFileSync(path.join(repo, 'content', 'bridge', 'arenas',
    fs.readdirSync(path.join(repo, 'content', 'bridge', 'arenas')).find(f => f.replace('.json', '').toLowerCase() === arenaId)), 'utf-8'))
  check(a.inventory.slots.some(s => s?.name === 'nether_star') && a.inventory.slots.some(s => s?.name === 'white_wool'), 'waiting hotbar: kit and team items')

  // Kits: Hardcore needs level 100 -> refused; Light Tank (free) taken.
  let d = nextDialog(a)
  a.chat('/bridge kit')
  d = await d
  let from = a.lines.length
  click(a, d.buttons[6]) // bridge, light_tank, archer, healer, medium_tank, terminator, hardcore
  // Hardcore is level 100, so the refusal holds even when earlier runs left experience in the
  // database (Archer's level 2 is reached by the first re-run of this scenario).
  check(await until(() => saw(a, '잠겨 있습니다', from), 4000), 'level-locked kit refused (Hardcore, level 100)')
  d = nextDialog(a)
  a.chat('/bridge kit')
  d = await d
  from = a.lines.length
  click(a, d.buttons[1])
  check(await until(() => saw(a, '라이트 탱크', from), 4000), 'Light Tank kit chosen')
  // Team: red (the first base).
  a.setQuickBarSlot(1)
  await sleep(300)
  const bases = nextDialog(a)
  a.activateItem()
  const bd = await bases
  from = a.lines.length
  click(a, bd.buttons[0])
  check(await until(() => saw(a, '팀을 골랐습니다', from), 4000), 'base chosen')
  a.deactivateItem()

  const started = await until(() => saw(a, '게임 시작'), 30000)
  check(started, 'match started (full lobby countdown)')
  await sleep(1500)
  const names = a.inventory.slots.filter(Boolean).map(s => s.name)
  const red = arena.bases[0].color.toLowerCase()
  check(names.includes('iron_chestplate') && names.some(n => n.endsWith('_terracotta')) && names.includes('wooden_sword'),
    `Light Tank kit with team blocks (${names.join(',').slice(0, 120)})`)
  check(b.inventory.slots.some(s => s?.name === 'stone_sword') && b.inventory.slots.some(s => s?.name === 'bow'), 'B has the default Bridge kit')
  const maxHealth = cmd('arcade-1', 'attribute TbA minecraft:max_health get').match(/([\d.]+)/g)?.pop()
  check(Number(maxHealth) === 26, `Light Tank health 13 hearts (${maxHealth})`)
  void red

  // B hits A, A dies: kill for B, A back at its base with the kit.
  await sleep(4500) // past the post-cage no-fall time
  cmd('arcade-1', 'tp TbB TbA')
  await sleep(1200)
  if (b.players.TbA?.entity) b.attack(b.players.TbA.entity)
  await sleep(400)
  from = b.lines.length
  cmd('arcade-1', 'kill TbA')
  check(await until(() => saw(b, '처치했습니다', from), 5000), 'B gets the kill (last hit)')
  await sleep(2000)
  check(a.inventory.slots.some(s => s?.name === 'iron_chestplate'), 'A respawned with its kit')

  // A scores five times into B's portal.
  const portal = arena.bases[1].portal
  const px = (portal[0][0] + portal[1][0]) / 2 + 0.5
  const pz = (portal[0][2] + portal[1][2]) / 2 + 0.5
  const py = Math.max(portal[0][1], portal[1][1]) + 0.2
  for (let i = 1; i <= arena.goal; i++) {
    from = a.lines.length
    cmd('arcade-1', `execute in minecraft:${world} run tp TbA ${px} ${py} ${pz}`)
    const scored = await until(() => saw(a, '포털에 뛰어들었습니다', from), 6000)
    check(scored, `point ${i} scored`)
    if (i < arena.goal) {
      await until(() => saw(a, '점수를 얻으세요', from), 9000) // the round reset ends
      await sleep(5200) // the portal cooldown (5 s)
    }
  }
  const won = await until(() => saw(a, '이겼습니다'), 8000)
  check(won, 'red base wins at the goal')
  check(a.titles.some(t => t.includes('승리') || t.includes('승')), 'victory title shown')
  await until(() => Number(psql("select count(*) from net.match where mode='bridge'")) > before, 10000)
  const rated = psql("select p.name || ':' || r.elo from net.rating r join net.player p using (uuid) where p.name in ('TbA','TbB') and r.mode='bridge:1v1' order by p.name")
  check(rated.split('\n').length === 2, `match recorded, ratings ${rated.replace(/\n/g, ' ')}`)
  await sleep(1500)
  check(counter('TbA', 'wins') === winsBefore + 1 && counter('TbA', 'scored') >= 5 && counter('TbB', 'kills') >= 1,
    `totals: A wins ${counter('TbA', 'wins')}, scored ${counter('TbA', 'scored')}, B kills ${counter('TbB', 'kills')}`)
  check(counter('TbA', 'xp') > 0, `experience stored (${counter('TbA', 'xp')})`)
  const home = await until(() => dimension('TbA') === 'tblobby' && dimension('TbB') === 'tblobby', 20000)
  check(home, 'both back in tblobby after the match')
  check(await until(() => Number(cmd('arcade-1', 'meteuscore worlds').match(/released=(\d+)/)[1]) > releasedBefore, 10000), 'match clone released')
  results.forEach(r => console.log(r))
  for (const bot of [a, b]) bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 240000)
