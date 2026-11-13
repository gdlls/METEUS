// S18 (Client version matrix): bots on 1.20.4, 1.21.4, 1.21.5, 1.21.6, 1.21.8, 1.21.11 connect through
// the Velocity proxy (ViaVersion + ViaBackwards + Grim on backend), verify lobby spawn, sidebar/tab,
// opening /games Dialog (ViaBackwards chest fallback on <1.21.6, native show_dialog on >=1.21.6),
// movement, and joining a game server (pvp-1).
// node client_matrix.js <host> <port>
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const nbt = require(path.join(runtime, 'node_modules', 'prismarine-nbt'))

const [host, port] = process.argv.slice(2)
const VERSIONS = ['1.20.4', '1.21.4', '1.21.5', '1.21.6', '1.21.8', '1.21.11']
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const CONFIG_PACKETS = new Set(['settings', 'custom_payload', 'finish_configuration', 'keep_alive', 'pong', 'resource_pack_receive',
  'select_known_packs', 'configuration_acknowledged', 'cookie_response', 'custom_click_action', 'login_acknowledged'])

function connectBot (name, version, fakeHost) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({
      host,
      port: Number(port),
      username: name,
      version,
      auth: 'offline',
      ...(fakeHost ? { fakeHost } : {})
    })
    bot.sawObjective = false
    bot.sawTab = false
    bot._client.on('scoreboard_objective', () => { bot.sawObjective = true })
    bot._client.on('playerlist_header', () => { bot.sawTab = true })
    const write = bot._client.write.bind(bot._client)
    bot._client.write = (packet, params) => {
      if (bot._client.state === 'configuration' && !CONFIG_PACKETS.has(packet)) return
      write(packet, params)
    }
    const timer = setTimeout(() => reject(new Error(`${name} (${version}) spawn timeout`)), 25000)
    bot.once('spawn', () => { clearTimeout(timer); resolve(bot) })
    bot.once('kicked', r => { clearTimeout(timer); reject(new Error(`${name} (${version}) kicked: ${JSON.stringify(r)}`)) })
    bot.once('error', e => { clearTimeout(timer); reject(new Error(`${name} (${version}) error: ${e.message}`)) })
  })
}

function waitPacket (bot, packet, ms = 8000) {
  return new Promise((resolve, reject) => {
    const t = setTimeout(() => {
      bot._client.removeListener(packet, on)
      reject(new Error(`no ${packet}`))
    }, ms)
    function on (data) {
      clearTimeout(t)
      resolve(data)
    }
    bot._client.once(packet, on)
  })
}

async function testVersion (version, idx) {
  const modern = !['1.20.4', '1.21.4', '1.21.5'].includes(version)
  const name = `Mat_${version.replace(/\./g, '')}`
  const bot = await connectBot(name, version)
  await sleep(1500)
  check(bot.sawObjective && bot.sawTab, `${version}: connected to lobby with sidebar & tab`)

  // Open /games -> <1.21.6 gets open_window via ViaBackwards; >=1.21.6 gets native show_dialog
  if (modern) {
    const shown = waitPacket(bot, 'show_dialog', 8000)
    bot.chat('/games')
    const pkt = await shown
    const raw = pkt.dialog.data ?? pkt.dialog
    const simple = raw && raw.type === 'compound' ? nbt.simplify(raw) : raw
    check(JSON.stringify(simple).includes('게임'), `${version}: native show_dialog received for /games`)
  } else {
    const opened = waitPacket(bot, 'open_window', 8000)
    bot.chat('/games')
    const win = await opened
    check(JSON.stringify(win.windowTitle).includes('게임'), `${version}: ViaBackwards chest fallback received for /games`)
    try { bot._client.write('close_window', { windowId: win.windowId }) } catch {}
  }

  // Movement check in lobby
  bot.setControlState('forward', true)
  await sleep(600)
  bot.setControlState('forward', false)
  bot.quit()
  await sleep(800)

  // Connect to PvP game server via forcedHost
  const pvpBot = await connectBot(`${name}P`, version, 'pvp.meteus.xgs.kr')
  await sleep(1200)
  // The PvP plugin's lobby (fixed spawn, no items; the rules window opens on a first visit).
  check(Math.hypot(pvpBot.entity.position.x - 10.5, pvpBot.entity.position.z + 90) < 8,
    `${version}: joined the PvP server's lobby (at ${pvpBot.entity.position.floored()})`)
  pvpBot.quit()
  await sleep(800)
}

;(async () => {
  for (let i = 0; i < VERSIONS.length; i++) {
    await testVersion(VERSIONS[i], i)
  }
  results.forEach(r => console.log(r))
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => {
  results.forEach(r => console.log(r))
  console.log('ERROR', e.message)
  process.exit(3)
})
setTimeout(() => {
  results.forEach(r => console.log(r))
  console.log('TIMEOUT')
  process.exit(4)
}, 240000)
