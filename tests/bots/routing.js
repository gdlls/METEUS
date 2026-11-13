// S01 (sidebar/tab/nametag), S02 (pvp.meteus.xgs.kr forced host), S03 (/server denied, /lobby works),
// S20 (proxy restart -> backend reconnects automatically).
// node routing.js <host> <port>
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
const runPy = (...args) => execFileSync('python', [path.join(repo, 'tools', 'run.py'), ...args], { encoding: 'utf-8', env }).trim()

const CONFIG_PACKETS = new Set(['settings', 'custom_payload', 'finish_configuration', 'keep_alive', 'pong', 'resource_pack_receive',
  'select_known_packs', 'configuration_acknowledged', 'cookie_response', 'custom_click_action', 'login_acknowledged'])

function join (name, fakeHost) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({
      host,
      port: Number(port),
      username: name,
      version: '1.21.11',
      auth: 'offline',
      ...(fakeHost ? { fakeHost } : {})
    })
    bot.lines = []
    bot.sidebarSeen = false
    bot.tabSeen = false
    bot.myTeams = new Set()
    bot.logins = 0
    const write = bot._client.write.bind(bot._client)
    bot._client.write = (packet, data) => {
      if (bot._client.state === 'configuration' && !CONFIG_PACKETS.has(packet)) return
      return write(packet, data)
    }
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('scoreboard_objective', p => {
      if (p.action !== 1 && JSON.stringify(p).toLowerCase().includes('meteus')) {
        bot.sidebarSeen = true
      }
    })
    bot._client.on('playerlist_header', p => {
      if (p && JSON.stringify(p).toLowerCase().includes('meteus')) {
        bot.tabSeen = true
      }
    })
    const onTeam = p => {
      if ((p.mode === 0 || p.mode === 3) && Array.isArray(p.players) && p.players.includes(name)) {
        bot.myTeams.add(p.team)
      }
    }
    bot._client.on('teams', onTeam)
    bot._client.on('scoreboard_team', onTeam)
    bot._client.on('login', () => { bot.logins++; bot.physicsEnabled = false })
    bot.once('spawn', () => { bot.physicsEnabled = false; resolve(bot) })
    bot.once('kicked', r => reject(new Error('kicked: ' + (typeof r === 'string' ? r : JSON.stringify(r)))))
    bot.once('error', reject)
  })
}

async function until (fn, ms = 10000) {
  const end = Date.now() + ms
  while (Date.now() < end) {
    if (fn()) return true
    await sleep(100)
  }
  return false
}

;(async () => {
  // S01: lobby join, sidebar, tab header, nametag team
  const a = await join('RtA')
  await sleep(2500)
  const hasTeam = Boolean(a.teamMap?.[a.username]) || a.myTeams.size > 0
  check(a.sidebarSeen && a.tabSeen && hasTeam,
    `S01: sidebar/tab/nametag team received on lobby (team=${a.teamMap?.[a.username]?.team ?? [...a.myTeams][0]})`)

  // S02: forced host pvp.meteus.xgs.kr -> pvp-1
  const b = await join('RtB', 'pvp.meteus.xgs.kr')
  await sleep(2500)
  const pvpLobby = Math.hypot(b.entity.position.x - 10.5, b.entity.position.z + 90) < 8 // the PvP plugin's lobby spawn
  check(pvpLobby, `S02: forced host pvp.meteus.xgs.kr routed directly to pvp-1 (at ${b.entity.position.floored()})`)

  // S03: regular player /server denied, /lobby moves from pvp-1 to lobby-1
  const loginsBefore = b.logins
  b.chat('/server lobby-1')
  await sleep(1500)
  check(b.logins === loginsBefore && Math.hypot(b.entity.position.x - 10.5, b.entity.position.z + 90) < 8,
    'S03: regular player /server is denied and does not switch servers')

  b.chat('/lobby')
  check(await until(() => b.logins > loginsBefore && b.inventory.slots[36]?.name === 'book', 15000),
    `S03: /lobby moved player from pvp-1 to lobby-1 (slot0=${b.inventory.slots[36]?.name})`)

  a.quit()
  b.quit()
  await sleep(1000)

  // S20: restart only proxy -> backends reconnect automatically
  runPy('stop', '--only', 'proxy')
  await sleep(1000)
  runPy('start', '--profile', 'test', '--only', 'lobby-1,pvp-1', '--bundled')
  await sleep(4000)

  const c = await join('RtC')
  await sleep(2500)
  check(c.inventory.slots[36]?.name === 'book' && c.sidebarSeen,
    'S20: after proxy restart, backend reconnected and routed player to lobby-1')
  c.quit()

  results.forEach(r => console.log(r))
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => {
  results.forEach(r => console.log(r))
  console.log('ERROR', e.message)
  process.exit(3)
})
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 120000)
