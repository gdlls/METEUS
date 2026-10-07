// S09: the kit layout editor lets nothing out. Tries every click kind on the editor, saves a
// layout, closes with an item on the cursor and checks the inventory and the stored layout.
// node kiteditor.js <host> <port> <name>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port, name] = process.argv.slice(2)
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', fakeHost: 'pvp.meteus.xgs.kr' })
const sleep = ms => new Promise(r => setTimeout(r, ms))
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()
const lines = []
bot.on('message', m => lines.push(m.toString()))
const names = () => bot.inventory.slots.slice(9, 45).map(s => s?.name).filter(Boolean)
// raw click so mineflayer's local simulation cannot hide what the server decides
function click (slot, button, mode) {
  const w = bot.currentWindow
  bot._client.write('window_click', { windowId: w.id, stateId: w.stateId ?? 0, slot, mouseButton: button, mode, changedSlots: [], cursorItem: undefined })
}
async function openEditor () {
  bot.chat('/kit sword')
  await new Promise(r => bot.once('windowOpen', r))
  await sleep(500)
}
bot.once('spawn', async () => {
  await sleep(2000)
  check(names().length === 5, `hub hotbar before (${names()})`)
  await openEditor()
  const w = bot.currentWindow
  check(w && w.slots.length >= 90, 'editor opened as a 6-row screen')
  check(w.slots[81]?.name === 'diamond_sword', `kit sword in the player inventory (hotbar 0 = ${w.slots[81]?.name})`)
  // shift-click the sword (would move it into the screen)
  click(81, 0, 1); await sleep(400)
  // number key 2 on the helmet icon (would swap it into the hotbar)
  click(10, 1, 2); await sleep(400)
  // Q on the sword, double-click collect, drop from screen
  click(81, 0, 4); await sleep(400)
  click(10, 0, 6); await sleep(400)
  click(10, 0, 4); await sleep(400)
  // allowed: move the sword from hotbar 0 to hotbar 2 (pick + place)
  click(81, 0, 0); await sleep(300)
  click(83, 0, 0); await sleep(300)
  // save
  click(50, 0, 0); await sleep(1500)
  check(lines.some(l => l.includes('레이아웃을 저장')), 'save button stores the layout')
  const stored = psql(`select encode(layout,'hex') from net.kit_layout k join net.player p using (uuid) where p.name='${name}' and kit='sword'`)
  check(stored === '0002', `layout stored as sword slot 0 -> 2 (${stored})`)
  await sleep(500)
  check(names().length === 5 && !names().includes('diamond_helmet'), `after closing only hub items remain (${names()})`)
  // close with the sword on the cursor
  await openEditor()
  click(83, 0, 0); await sleep(300)
  bot.closeWindow(bot.currentWindow); await sleep(1000)
  check(names().length === 5 && names().filter(n => n === 'diamond_sword').length === 1, `closing with an item held keeps nothing extra (${names()})`)
  bot.chat('/kit sword'); await sleep(800)
  click(48, 0, 0); await sleep(800) // reset
  bot.closeWindow(bot.currentWindow); await sleep(800)
  const reset = psql(`select count(*) from net.kit_layout k join net.player p using (uuid) where p.name='${name}'`)
  check(reset === '0', 'reset removes the stored layout')
  results.forEach(r => console.log(r))
  bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 60000)
