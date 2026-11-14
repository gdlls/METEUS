// BedWars lobby and addons: lobby -> BedWars hub (bwlobby) with its NPCs and top-10 holograms,
// /quests, the Solo NPC's map choice; then two bots in a Doubles game: team selector (choice, balance
// rule), the compass with quick team chat after the start. node bwlobby.js <host> <port>
const path = require('node:path')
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
const lobbyJson = require(path.join(repo, 'content', 'bedwars', 'lobby.json'))
const CONFIG_PACKETS = new Set(['settings', 'custom_payload', 'finish_configuration', 'keep_alive', 'pong', 'resource_pack_receive',
  'select_known_packs', 'configuration_acknowledged', 'cookie_response', 'custom_click_action', 'login_acknowledged'])

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
    bot.lines = []
    bot.logins = 0
    bot.texts = []
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('login', () => bot.logins++)
    bot._client.on('entity_metadata', p => { for (const m of p.metadata || []) if (m.type === 'component' || m.type === 'text_component') bot.texts.push(JSON.stringify(m.value)) })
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
function nextDialog (bot, ms = 12000) {
  return new Promise((resolve, reject) => {
    const t = setTimeout(() => reject(new Error('no dialog')), ms)
    bot._client.once('show_dialog', p => {
      clearTimeout(t)
      const raw = p.dialog.data ?? p.dialog
      const simple = raw && raw.type === 'compound' ? nbt.simplify(raw) : raw
      setTimeout(() => resolve({ text: JSON.stringify(simple), actions: findActions(simple), raw: simple }), 250)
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
async function goLobby (bot) {
  if (bot.inventory.slots[36]?.name === 'book') return
  const logins = bot.logins
  bot.chat('/lobby')
  await until(() => bot.logins > logins && bot.inventory.slots[36]?.name === 'book', 20000)
  await sleep(1500)
}

/** lobby /games -> BedWars -> mode button (0 = hub, 1 solo, 2 doubles ...). */
async function toBedWars (bot, mode) {
  if (bot.inventory.slots[36]?.name !== 'book') {
    await goLobby(bot)
  }
  let d = nextDialog(bot)
  bot.chat('/games')
  d = await d
  const modes = nextDialog(bot)
  click(bot, d.actions[0])
  const m = await modes
  bot.physicsEnabled = false
  const logins = bot.logins
  click(bot, m.actions[mode])
  await until(() => bot.logins > logins, 30000) // a slow host can take ~20 s for the switch
  await sleep(2500)
  bot.physicsEnabled = true
}
/** Button labels of a dialog, in order. */
const labels = d => (d.raw.actions || []).map(a => JSON.stringify(a.label))

;(async () => {
  const x = await join('BwLobX')
  await sleep(1500)
  await toBedWars(x, 0)
  await sleep(2000)
  const mannequins = Object.values(x.entities).filter(e => e.name === 'mannequin').length
  check(mannequins >= lobbyJson.npcs.length, `bwlobby NPCs (${mannequins} mannequins, ${lobbyJson.npcs.length} in content)`)
  check(await until(() => x.texts.some(t => t.includes('최다 승리')) && x.texts.some(t => t.includes('침대 파괴')), 5000),
    'top-10 holograms (wins, beds)')
  let d = nextDialog(x)
  x.chat('/quests')
  d = await d
  check(d.text.includes('오늘의 첫 승리') && d.text.includes('도전'), '/quests shows quests and challenges')

  // The Solo NPC: map choice built from the arenas.
  const solo = lobbyJson.npcs.find(n => n.action.group === 'Solo')
  const moved = new Promise(r => x.once('forcedMove', r))
  cmd('bedwars-1', `execute in minecraft:bwlobby run tp BwLobX ${solo.x - 1.8} ${solo.y} ${solo.z} -90 0`)
  await moved
  await sleep(600)
  x.physicsEnabled = false
  const npc = Object.values(x.entities).find(e => e.name === 'mannequin' && Math.abs(e.position.x - solo.x) < 0.7 && Math.abs(e.position.z - solo.z) < 0.7)
  d = nextDialog(x)
  if (npc) {
    await x.lookAt(npc.position.offset(0, 1.6, 0), true)
    x.attack(npc)
  }
  d = await d.catch(e => ({ text: '', actions: [], raw: {} }))
  x.physicsEnabled = true
  check(d.text.includes('빠른 입장') && d.text.includes('대기 중'), `Solo NPC opens the map choice (${labels(d).length} buttons)`)

  // Doubles: team selector.
  const y = await join('BwLobY')
  await sleep(1000)
  await goLobby(x)
  await toBedWars(x, 2)
  await toBedWars(y, 2)
  check(x.inventory.slots[40]?.name?.endsWith('_wool'), `team selector wool in slot 4 (${x.inventory.slots[40]?.name})`)
  x.setQuickBarSlot(4)
  d = nextDialog(x)
  x.activateItem()
  d = await d
  const blue = labels(d).findIndex(l => l.includes('파랑') || l.includes('Blue') || l.includes('블루'))
  let from = x.lines.length
  click(x, d.actions[blue >= 0 ? blue : 1])
  check(await until(() => x.lines.slice(from).some(l => l.includes('팀을 골랐습니다')), 4000), 'X picks a team')
  await sleep(500)
  y.setQuickBarSlot(4)
  d = nextDialog(y)
  y.activateItem()
  d = await d
  from = y.lines.length
  click(y, d.actions[blue >= 0 ? blue : 1])
  check(await until(() => y.lines.slice(from).some(l => l.includes('다른 팀을 골라')), 4000), 'Y cannot pile onto the same team (balance)')

  // Compass: Doubles needs 4 players to start (original setting), so a 2-player Solo match.
  await Promise.all([goLobby(x), goLobby(y)])
  await toBedWars(x, 1)
  await toBedWars(y, 1)
  const started = await until(() => x.inventory.slots[44]?.name === 'compass', 70000)
  if (!started) console.log('DEBUG inv', JSON.stringify(x.inventory.slots.slice(36, 45).map(s => s?.name)), JSON.stringify(x.lines.slice(-6)), cmd('bedwars-1', 'execute as BwLobX run data get entity BwLobX Dimension').slice(-60))
  check(started, 'match started, compass in slot 8')
  x.setQuickBarSlot(8)
  d = nextDialog(x)
  x.activateItem()
  d = await d
  const comm = nextDialog(x)
  click(x, d.actions[0])
  const c = await comm
  from = x.lines.length
  click(x, c.actions[0])
  check(await until(() => x.lines.slice(from).some(l => l.includes('팀 >')), 4000), 'quick team chat message')
  results.forEach(r => console.log(r))
  x.quit(); y.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 240000)
