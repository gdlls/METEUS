// One proxy server switch, timed: join the lobby, walk through the routing command, arrive on the
// PvP server. tools/perf.py move counts the database transactions this costs (the plan says zero:
// the profile travels over the control link).
// node move.js <host> <port> <name>
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port, name] = process.argv.slice(2)
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
const sleep = ms => new Promise(r => setTimeout(r, ms))

bot.on('kicked', reason => { console.log('FAIL kicked', JSON.stringify(reason)); process.exit(2) })
bot.on('error', error => { console.log('ERROR', error.message); process.exit(3) })

bot.once('spawn', async () => {
  bot.physicsEnabled = false
  await sleep(3000)
  const lobbyPort = bot._client.socket.remotePort
  const start = Date.now()
  bot.chat('/server pvp')
  // The proxy moves us to another backend: the connection to the old backend ends and a new one
  // starts, so wait for the dimension/world change or for a fresh spawn.
  let moved = false
  const deadline = Date.now() + 45000
  while (Date.now() < deadline) {
    await sleep(250)
    if (bot._client.socket.remotePort !== lobbyPort) { moved = true; break }
  }
  const ms = Date.now() - start
  console.log(`${moved ? 'PASS' : 'FAIL'} moved=${moved} ms=${ms} port=${bot._client.socket.remotePort} from=${lobbyPort}`)
  await sleep(2000)
  bot.quit()
  process.exit(moved ? 0 : 1)
})
