// Join and report what the server shows: sidebar, tab header/footer, own name tag team, chat.
// node observe.js <host> <port> <name> [cmd...]   (BOT_VERSION env selects the client version)
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port, name, ...commands] = process.argv.slice(2)
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: process.env.BOT_VERSION || '1.21.11', auth: 'offline' })
const plain = c => {
  if (c == null) return ''
  try { return new (require(path.join(runtime, 'node_modules', 'prismarine-chat'))(bot.registry))(typeof c === 'string' ? JSON.parse(c) : c).toString() } catch { return JSON.stringify(c).slice(0, 120) }
}
const nbtText = v => {
  const nbt = require(path.join(runtime, 'node_modules', 'prismarine-nbt'))
  const simple = v && v.type ? nbt.simplify(v) : v
  return plain(simple)
}
const sidebar = { title: null, lines: {} }
let header = '', footer = ''
const teams = {}
bot._client.on('scoreboard_objective', p => { if (p.action !== 1) sidebar.title = nbtText(p.displayText) })
bot._client.on('scoreboard_score', p => { sidebar.lines[p.itemName] = { score: p.value, text: p.display_name ? nbtText(p.display_name) : '' } })
bot._client.on('reset_score', p => { delete sidebar.lines[p.entity_name ?? p.itemName] })
bot._client.on('playerlist_header', p => { header = nbtText(p.header); footer = nbtText(p.footer) })
bot._client.on('teams', p => {
  if (p.mode === 0 || p.mode === 2) teams[p.team] = { ...(teams[p.team] || {}), prefix: nbtText(p.prefix), color: p.color, players: teams[p.team]?.players || [] }
  if ((p.mode === 0 || p.mode === 3) && p.players) teams[p.team] = { ...(teams[p.team] || {}), players: [...(teams[p.team]?.players || []), ...p.players] }
  if (p.mode === 1) delete teams[p.team]
})
bot.on('message', m => console.log('CHAT', m.toString()))
bot._client.on('player_chat', p => console.log('RENDERED', nbtText(p.unsignedChatContent)))
bot._client.on('show_dialog', p => console.log('DIALOG', JSON.stringify(p.dialog.data ?? p.dialog).slice(0, 160)))
bot.on('kicked', r => { console.log('KICKED', typeof r === 'string' ? r : JSON.stringify(r)); process.exit(2) })
bot.on('error', e => { console.log('ERROR', e.message); process.exit(3) })
bot.once('spawn', async () => {
  console.log('SPAWNED', name)
  await new Promise(r => setTimeout(r, 2500))
  console.log('SIDEBAR title=' + sidebar.title)
  Object.values(sidebar.lines).sort((a, b) => b.score - a.score).forEach(l => console.log('SIDEBAR |' + l.text))
  console.log('TAB header=' + JSON.stringify(header))
  console.log('TAB footer=' + JSON.stringify(footer))
  for (const [t, v] of Object.entries(teams)) if (v.players.includes(name)) console.log(`TEAM ${t} prefix=${JSON.stringify(v.prefix)} color=${v.color}`)
  for (const c of commands) {
    console.log('SEND', c)
    bot.chat(c)
    await new Promise(r => setTimeout(r, 1500))
  }
  await new Promise(r => setTimeout(r, 1500))
  try { bot.quit() } catch {}
  setTimeout(() => process.exit(0), 500)
})
setTimeout(() => { console.log('TIMEOUT'); process.exit(4) }, 60000)
