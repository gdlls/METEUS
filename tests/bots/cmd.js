// Join, run chat commands one by one and print every chat line received: node cmd.js <host> <port> <name> <cmd1> [cmd2...]
// Commands are sent 1.5 s apart; the bot leaves 3 s after the last one.
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port, name, ...commands] = process.argv.slice(2)
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: process.env.BOT_VERSION || '1.21.11', auth: 'offline', ...(process.env.BOT_VHOST ? { fakeHost: process.env.BOT_VHOST } : {}) })
const done = code => { try { bot.quit() } catch {} setTimeout(() => process.exit(code), 500) }
bot.on('message', m => console.log('CHAT', m.toString()))
bot.on('kicked', r => { console.log('KICKED', typeof r === 'string' ? r : JSON.stringify(r)); done(2) })
bot.on('error', e => { console.log('ERROR', e.message); done(3) })
bot.once('spawn', async () => {
  console.log('SPAWNED', name)
  // mineflayer keeps sending movement while the proxy moves it between servers (configuration
  // phase), which the proxy rejects; a real client stops. Freeze the bot when it may be moved.
  if (process.env.BOT_FREEZE) bot.physicsEnabled = false
  for (const c of commands) {
    await new Promise(r => setTimeout(r, 1500))
    console.log('SEND', c)
    bot.chat(c)
  }
  setTimeout(() => done(0), 3000)
})
setTimeout(() => { console.log('TIMEOUT'); done(4) }, 60000)
