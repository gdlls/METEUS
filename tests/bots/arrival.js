// Lobby NPC -> PvP: the FFA NPC (205) moves the player to the PvP server, which takes the arrival hint
// "pvp:ffa" and puts a player who accepted the rules straight into the open-world arena (/uhc).
// node arrival.js <host> <port> <name>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port, name] = process.argv.slice(2)
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
const CONFIG_PACKETS = new Set(['settings', 'custom_payload', 'finish_configuration', 'keep_alive', 'pong', 'resource_pack_receive',
  'select_known_packs', 'configuration_acknowledged', 'cookie_response', 'custom_click_action', 'login_acknowledged'])
const write = bot._client.write.bind(bot._client)
bot._client.write = (packet, data) => {
  if (bot._client.state === 'configuration' && !CONFIG_PACKETS.has(packet)) return
  return write(packet, data)
}
const sleep = ms => new Promise(r => setTimeout(r, ms))
const dialogs = []
const lines = []
let respawns = 0
let logins = 0
let worldMoves = 0 // world changes on the PvP server (after the server switch)
bot.on('message', m => lines.push(m.toString()))
bot._client.on('show_dialog', p => dialogs.push(JSON.stringify(p.dialog.data ?? p.dialog)))
bot.on('respawn', () => { respawns++; if (logins > 0) worldMoves++ })
bot._client.on('login', () => { logins++ })
bot.on('kicked', r => { console.log('KICKED', JSON.stringify(r)); process.exit(2) })
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()
bot.once('spawn', async () => {
  await sleep(2500)
  // The hint is for players who accepted the PvP rules (first-timers see the rules first).
  psql(`update net.player set rules_agreed_at = now() where name = '${name}'`)
  const moved = new Promise(resolve => bot.once('forcedMove', resolve))
  execFileSync('python', [path.join(__dirname, '..', '..', 'tools', 'run.py'), 'cmd', 'lobby-1',
    `execute in minecraft:lobby2 run tp ${name} -13.3 64 -31.5 90 0`], { env: { ...process.env, PYTHONIOENCODING: 'utf-8' } })
  await moved
  await sleep(150)
  bot.physicsEnabled = false // the proxy is about to move the bot (configuration phase)
  const npc = Object.values(bot.entities).find(e => e.name === 'mannequin' && Math.abs(e.position.x + 14.5) < 0.6 && Math.abs(e.position.z + 31.5) < 0.6)
  if (!npc) { console.log('FAIL FFA NPC not found'); process.exit(1) }
  bot.lookAt(npc.position.offset(0, 1.6, 0), true)
  respawns = 0 // only the moves from here on (the teleport above changed worlds too)
  logins = 0
  worldMoves = 0
  bot.attack(npc)
  // The proxy moves the player (a new login), then the PvP server moves them from its lobby into the
  // open-world arena (another world: a respawn after that login).
  const until = async (fn, ms) => { const end = Date.now() + ms; while (Date.now() < end && !fn()) await sleep(200); return fn() }
  const arrived = await until(() => logins > 0, 12000)
  const ok = arrived && await until(() => worldMoves > 0, 10000)
  console.log(`${lines.some(l => l.includes('이동합니다')) ? 'PASS' : 'FAIL'} lobby says it is sending (${JSON.stringify(lines.slice(-2))})`)
  console.log(`${ok ? 'PASS' : 'FAIL'} the PvP server took the FFA hint: moved into the open-world arena (arrived=${arrived}, at ${bot.entity.position.floored()})`)
  bot.quit()
  setTimeout(() => process.exit(ok ? 0 : 1), 500)
})
setTimeout(() => { console.log('TIMEOUT'); process.exit(4) }, 40000)
