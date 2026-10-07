// S09 (vanilla kit editor): new kit -> palette -> armour slot -> item editor -> enchant -> save; the
// stored kit is rebuilt by the server and closing leaves only the hub items.
// node vanilla.js <host> <port> <name>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const nbt = require(path.join(runtime, 'node_modules', 'prismarine-nbt'))
const [host, port, name] = process.argv.slice(2)
const psql0 = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' })
psql0(`delete from net.custom_kit where uuid = (select uuid from net.player where name='${process.argv[4]}')`) // a fresh start
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', fakeHost: 'pvp.meteus.xgs.kr' })
const sleep = ms => new Promise(r => setTimeout(r, ms))
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()
const dialogs = []
const lines = []
bot.on('message', m => lines.push(m.toString()))
bot._client.on('show_dialog', p => { const raw = p.dialog.data ?? p.dialog; dialogs.push(raw && raw.type === 'compound' ? nbt.simplify(raw) : raw) })
const names = () => bot.inventory.slots.slice(9, 45).map(s => s?.name).filter(Boolean)
const varint = n => { const out = []; do { let b = n & 0x7f; n >>>= 7; if (n) b |= 0x80; out.push(b) } while (n); return Buffer.from(out) }
function customClick (action) {
  const value = Object.fromEntries(Object.entries(action.additions || {}).map(([k, v]) => [k, Array.isArray(v) ? nbt.intArray(v) : nbt.string(String(v))]))
  const named = nbt.writeUncompressed({ type: 'compound', name: '', value }, 'big')
  const anonymous = Buffer.concat([named.subarray(0, 1), named.subarray(3)])
  const id = Buffer.from(action.id, 'utf8')
  bot._client.writeRaw(Buffer.concat([varint(0x41), varint(id.length), id, varint(anonymous.length), anonymous]))
}
function actions (node, out = []) {
  if (Array.isArray(node)) node.forEach(n => actions(n, out))
  else if (node && typeof node === 'object') { if (typeof node.type === 'string' && node.type.includes('custom')) out.push(node); Object.values(node).forEach(v => actions(v, out)) }
  return out
}
function click (slot, button, mode) {
  const w = bot.currentWindow
  bot._client.write('window_click', { windowId: w.id, stateId: w.stateId ?? 0, slot, mouseButton: button, mode, changedSlots: [], cursorItem: undefined })
}
const nextWindow = () => new Promise(r => bot.once('windowOpen', w => setTimeout(() => r(w), 400)))
bot.once('spawn', async () => {
  await sleep(2000)
  bot.chat('/kitedit')
  await sleep(1200)
  const list = dialogs.at(-1)
  const newKit = actions(list)[0]
  check(Boolean(newKit), 'kit list offers a new kit')
  let win = nextWindow()
  await sleep(250)
  customClick(newKit)
  await win
  check(bot.currentWindow?.slots?.[0]?.name === 'netherite_sword', `editor shows the combat palette (${bot.currentWindow?.slots?.[0]?.name})`)
  click(0, 0, 0); await sleep(400) // netherite sword -> inventory
  click(18, 0, 0); await sleep(400) // netherite helmet (palette index 16 sits in slot 18)
  const inv = bot.currentWindow.slots.slice(54, 90).map(s => s?.name)
  check(inv.includes('netherite_sword'), `palette click puts the item in the inventory (${inv.filter(Boolean)})`)
  const helmetSlot = 54 + inv.findIndex(n => n === 'netherite_helmet')
  if (helmetSlot >= 54) { click(helmetSlot, 0, 0); await sleep(300); click(45, 0, 0); await sleep(400) }
  check(bot.currentWindow.slots[45]?.name === 'netherite_helmet', `helmet placed in the helmet slot (${bot.currentWindow.slots[45]?.name})`)
  const swordSlot = 54 + bot.currentWindow.slots.slice(54).findIndex(s => s?.name === 'netherite_sword')
  win = nextWindow()
  click(swordSlot, 0, 1) // shift-click -> item editor
  await win
  check(bot.currentWindow.slots[4]?.name === 'netherite_sword', 'shift-click opens the item editor')
  win = nextWindow(); click(10, 0, 0); await win // enchant screen
  check(bot.currentWindow.slots.length >= 54, 'enchant screen opened')
  win = nextWindow(); click(49, 0, 0); await win // back to item editor
  win = nextWindow(); click(22, 0, 0); await win // back to kit editor
  click(50, 0, 0); await sleep(1200) // save
  check(lines.some(l => l.includes('저장 완료')), 'kit saved')
  const stored = psql(`select k.name || ':' || length(k.contents) from net.custom_kit k join net.player p using (uuid) where p.name='${name}'`)
  check(stored.startsWith('이름 없는 키트'), `stored kit row (${stored})`)
  bot.closeWindow(bot.currentWindow)
  await sleep(1200)
  check(names().length === 5 && !names().includes('netherite_sword'), `after closing only hub items remain (${names()})`)
  results.forEach(r => console.log(r))
  bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 60000)
