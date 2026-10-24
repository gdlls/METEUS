// Load bot for tools/perf.py: join, stay connected, print the spawn line and keep quiet.
// node hold.js <host> <port> <name> [jitter] [afterMs] [command]
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port, name, jitter, afterMs, command] = process.argv.slice(2)
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
const wiggle = Number(jitter || 0)

bot.on('kicked', reason => { console.log('KICKED', JSON.stringify(reason)); process.exit(2) })
bot.on('error', error => { console.log('ERROR', error.message); process.exit(3) })
bot.on('end', () => { console.log('ENDED'); process.exit(0) })

bot.once('spawn', () => {
  console.log('SPAWNED')
  bot.physicsEnabled = false
  if (wiggle > 0) {
    // A player that actually looks around keeps the entity tracking and movement paths busy.
    const timer = setInterval(() => {
      if (!bot.entity) return clearInterval(timer)
      bot.look(Math.random() * Math.PI * 2, (Math.random() - 0.5) * 0.4, false)
    }, wiggle)
    timer.unref()
  }
  if (command) {
    setTimeout(() => {
      console.log(`RUNNING ${command}`)
      bot.chat(command)
    }, Number(afterMs || 10000))
  }
})

process.on('SIGTERM', () => { try { bot.quit() } catch {} ; process.exit(0) })
process.on('SIGINT', () => { try { bot.quit() } catch {} ; process.exit(0) })
