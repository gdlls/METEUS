// S14 (lobby): spawn point, hotbar, NPCs and holograms, menus, an NPC click, launch-free checks.
// node lobby.js <host> <port> <name>
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port, name] = process.argv.slice(2)
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const lines = []
const dialogs = []
const entities = {}
bot.on('message', m => lines.push(m.toString()))
bot._client.on('show_dialog', p => dialogs.push(JSON.stringify(p.dialog.data ?? p.dialog)))
bot._client.on('spawn_entity', p => {
  const type = bot.registry.entities[p.type]?.name
  entities[type] = (entities[type] || 0) + 1
})
const sleep = ms => new Promise(r => setTimeout(r, ms))
bot.on('kicked', r => { console.log('KICKED', JSON.stringify(r)); process.exit(2) })
bot.on('error', e => { console.log('ERROR', e.message); process.exit(3) })

bot.once('spawn', async () => {
  bot.physicsEnabled = false
  await sleep(3000)
  const p = bot.entity.position
  check(Math.abs(p.x - 0.37) < 1 && Math.abs(p.z - 0.5) < 1 && Math.abs(p.y - 64) < 1.5, `spawn at lobby2 spawn (${p.x.toFixed(1)}, ${p.y.toFixed(1)}, ${p.z.toFixed(1)})`)
  const slots = [36, 40, 44].map(s => bot.inventory.slots[s]?.name)
  check(slots[0] === 'book' && slots[1] === 'nether_star' && ['lime_dye', 'gray_dye'].includes(slots[2]), `hotbar menu/games/hider = ${slots}`)
  check((entities.mannequin || 0) >= 12, `12 NPC mannequins (seen ${entities.mannequin || 0})`)
  check((entities.text_display || 0) >= 6, `holograms (seen ${entities.text_display || 0} text displays)`)
  check(lines.some(l => l.includes('환영합니다')), 'welcome message')

  let before = dialogs.length
  bot.chat('/games')
  await sleep(1500)
  check(dialogs.length > before && dialogs.at(-1).includes('게임'), 'game selector dialog')
  before = dialogs.length
  bot.chat('/menu')
  await sleep(1500)
  check(dialogs.length > before && dialogs.at(-1).includes('설정'), 'main menu dialog')
  before = dialogs.length
  bot.chat('/help')
  await sleep(1500)
  check(dialogs.length > before && dialogs.at(-1).includes('/lobby'), 'help dialog')

  // Click the bedwars NPC (left click = attack): no bedwars server runs, so the lobby says so.
  const npc = Object.values(bot.entities).find(e => e.name === 'mannequin' && Math.abs(e.position.x - 0.5) < 0.6 && Math.abs(e.position.z + 39.5) < 0.6)
  if (npc) {
    // A bot cannot walk there reliably; the server console moves it in front of the NPC.
    // Physics must run to answer the teleport (the server ignores interactions until it is confirmed).
    // Physics answers the teleport; it is stopped right after (mineflayer falls through the slab ring).
    bot.physicsEnabled = true
    const moved = new Promise(resolve => bot.once('forcedMove', resolve))
    require('node:child_process').execFileSync('python', [path.join(__dirname, '..', '..', 'tools', 'run.py'), 'cmd', 'lobby-1',
      `execute in minecraft:lobby2 run tp ${name} 0.5 64 -38.3 180 0`], { env: { ...process.env, PYTHONIOENCODING: 'utf-8' } })
    await moved
    await sleep(150) // a few movement packets so the anticheat sees the teleport finished
    bot.physicsEnabled = false
    await sleep(500)
    bot.lookAt(npc.position.offset(0, 1.6, 0), true)
    await sleep(300)
    const from = lines.length
    bot.attack(npc)
    await sleep(600)
    bot.activateEntity(npc)
    await sleep(1500)
    check(lines.slice(from).some(l => l.includes('배드워즈') && (l.includes('준비되지') || l.includes('이동'))), 'bedwars NPC click answers ' + JSON.stringify(lines.slice(from)))
  } else {
    check(false, 'bedwars NPC found near (0.5, -39.5)')
  }
  const from = lines.length
  bot.chat('/pl')
  await sleep(1000)
  check(!lines.slice(from).some(l => l.includes('Meteus')), '/pl does not list plugins')
  results.forEach(r => console.log(r))
  bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 60000)
