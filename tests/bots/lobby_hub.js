// Two stage /lobby on the PvP server: a player who is in an FFA arena gets sent back to the PvP hub by
// that server (the proxy does not move them), and only the next /lobby - now that they stand in the hub -
// moves them to the METEUS lobby. The proxy asks the server through the control link ("lobby.decide"),
// so this checks both halves of the route and that neither one re-logs the player.
// node lobby_hub.js <host> <port>
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port] = process.argv.slice(2)
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))

// Same guard as routing.js: while the proxy re-configures the client for another server the bot must
// not talk (mineflayer otherwise sends play-state packets and Velocity drops the connection).
const CONFIG_PACKETS = new Set(['settings', 'custom_payload', 'finish_configuration', 'keep_alive', 'pong', 'resource_pack_receive',
  'select_known_packs', 'configuration_acknowledged', 'cookie_response', 'custom_click_action', 'login_acknowledged'])

function join (name, fakeHost) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({
      host, port: Number(port), username: name, version: '1.21.11', auth: 'offline',
      ...(fakeHost ? { fakeHost } : {})
    })
    bot.lines = []
    bot.logins = 0
    bot.on('message', m => bot.lines.push(m.toString()))
    const write = bot._client.write.bind(bot._client)
    bot._client.write = (packet, data) => {
      if (bot._client.state === 'configuration' && !CONFIG_PACKETS.has(packet)) return
      return write(packet, data)
    }
    bot._client.on('login', () => { bot.logins++ })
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

const hubItem = bot => bot.inventory.slots[36]?.name
const away = (bot, from) => bot.entity.position.distanceTo(from) > 30
// The PvP plugin's lobby gives no items; its spawn is fixed.
const PVP_LOBBY = { x: 10.5, y: 101, z: -90 }
const inPvpLobby = bot => Math.hypot(bot.entity.position.x - PVP_LOBBY.x, bot.entity.position.z - PVP_LOBBY.z) < 8 && Math.abs(bot.entity.position.y - PVP_LOBBY.y) < 6

;(async () => {
  // Forced host -> pvp-1 straight into the PvP lobby.
  const a = await join('HubA', 'pvp.meteus.xgs.kr')
  await sleep(3000)
  a.chat('/agree')
  await sleep(1500)
  if (a.currentWindow) a.closeWindow(a.currentWindow)
  check(inPvpLobby(a), `lands in the PvP lobby (at ${a.entity.position.floored()})`)
  const hub = a.entity.position.clone()

  // Into the practice arena: the player is moved far away from the lobby spawn.
  a.physicsEnabled = true
  a.chat('/ffa')
  const inFfa = await until(() => away(a, hub), 15000)
  check(inFfa, `join FFA (moved ${a.entity.position.distanceTo(hub).toFixed(1)} blocks from the hub)`)

  // Stage 1: /lobby inside the arena returns to the hub and does not move between servers.
  const logins = a.logins
  a.chat('/lobby')
  const back = await until(() => !away(a, hub), 15000)
  check(back && inPvpLobby(a) && a.logins === logins,
    `stage 1: /lobby in an arena returns to the PvP lobby (relogins=${a.logins - logins})`)

  // Stage 2: the same command from the hub hands the player to the proxy, which moves them to the lobby.
  a.chat('/lobby')
  const onLobby = await until(() => a.logins > logins && hubItem(a) === 'book', 20000)
  check(onLobby, `stage 2: /lobby in the hub moves to the lobby (slot0=${hubItem(a)})`)

  a.quit()
  results.forEach(r => console.log(r))
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => {
  results.forEach(r => console.log(r))
  console.log('ERROR', e.message)
  process.exit(3)
})
