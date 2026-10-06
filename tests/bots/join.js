// Minimal join check through the test proxy: node join.js <host> <port> <name> [version]
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port, name, version] = process.argv.slice(2)
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: version || '1.21.11', auth: 'offline' })
const done = (code, msg) => { console.log(msg); try { bot.quit() } catch {} setTimeout(() => process.exit(code), 500) }
bot.once('spawn', () => {
  setTimeout(() => done(0, `SPAWNED ${name} at ${bot.entity.position} dim=${bot.game.dimension} gamemode=${bot.game.gameMode}`), 1500)
})
bot.on('kicked', reason => done(2, `KICKED ${JSON.stringify(reason)}`))
bot.on('error', err => done(3, `ERROR ${err.message}`))
setTimeout(() => done(4, 'TIMEOUT'), 30000)
