// Cosmetics (PvP cosmetics on every server): the menu, buying with coins (rank discount), equip and
// unequip, rank-locked entries, free kill message styles; checks the database after each step.
// node cosmetics.js <host> <port> <name> [fakeHost]
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port, name, fakeHost] = process.argv.slice(2)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()
const who = `(select uuid from net.player where name='${name}')`
psql(`delete from net.cosmetic_owned where uuid=${who}; delete from net.cosmetic_equipped where uuid=${who}; delete from net.coin_ledger where uuid=${who} and reason='cosmetic'`)

const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', ...(fakeHost ? { fakeHost } : {}) })
const lines = []
bot.on('message', m => lines.push(m.toString()))
function click (slot) {
  const w = bot.currentWindow
  bot._client.write('window_click', { windowId: w.id, stateId: w.stateId ?? 0, slot, mouseButton: 0, mode: 0, changedSlots: [], cursorItem: undefined })
}
const nextWindow = () => new Promise(resolve => bot.once('windowOpen', w => setTimeout(() => resolve(w), 300)))
const title = w => JSON.stringify(w.title)
async function said (text, ms = 4000) {
  const from = lines.length
  const start = Date.now()
  while (Date.now() - start < ms) {
    if (lines.slice(from).some(l => l.includes(text))) return true
    await sleep(100)
  }
  return false
}
async function clickAndSee (slot, text) {
  const from = lines.length
  const opened = nextWindow()
  click(slot)
  const start = Date.now()
  while (Date.now() - start < 4000 && !lines.slice(from).some(l => l.includes(text))) await sleep(100)
  const ok = lines.slice(from).some(l => l.includes(text))
  return { ok, window: ok ? await Promise.race([opened, sleep(3000).then(() => null)]) : null }
}

bot.once('spawn', async () => {
  await sleep(2000)
  psql(`insert into net.wallet (uuid, coins) select uuid, 1000 from net.player where name='${name}' on conflict (uuid) do update set coins = 1000`)
  let opened = nextWindow()
  bot.chat('/cosmetics')
  let w = await opened
  check(title(w).includes('치장품'), `menu opens (${title(w)})`)
  check(w.slots[10]?.name === 'blaze_powder' && w.slots[22]?.name === 'name_tag', `categories (${w.slots[10]?.name}, ${w.slots[22]?.name})`)
  opened = nextWindow()
  click(10)
  w = await opened
  check(title(w).includes('이동 파티클') && w.slots[10]?.name === 'red_dye', `trail category (${title(w)}, first ${w.slots[10]?.name})`)
  check(w.slots[33]?.name === 'gray_dye', `rank-locked trail shown locked (${w.slots[33]?.name})`)

  let r = await clickAndSee(10, '구매하고 장착')
  check(r.ok, 'buying the hearts trail')
  check(psql(`select coins from net.wallet where uuid=${who}`) === '900', 'paid 100 coins')
  check(psql(`select cosmetic from net.cosmetic_equipped where uuid=${who} and type='trail'`) === 'trail_hearts', 'equipped in the database')
  r = await clickAndSee(10, '장착을 해제')
  check(r.ok, 'clicking the equipped trail takes it off')
  r = await clickAndSee(10, '장착했습니다')
  check(r.ok && psql(`select coins from net.wallet where uuid=${who}`) === '900', 'equipping an owned trail costs nothing')
  click(33)
  check(await said('랭크 이상만'), 'a rank-locked trail is refused')

  opened = nextWindow()
  click(45)
  w = await opened
  opened = nextWindow()
  click(22)
  w = await opened
  check(title(w).includes('킬 메시지'), `kill message category (${title(w)})`)
  r = await clickAndSee(11, '장착했습니다')
  check(r.ok && psql(`select cosmetic from net.cosmetic_equipped where uuid=${who} and type='kill_message'`) === 'kill_message_classic',
    'free kill message style equipped')
  opened = nextWindow()
  click(45)
  w = await opened
  opened = nextWindow()
  click(21) // HAT category (GadgetsMenu absorption)
  w = await opened
  check(title(w).includes('모자'), `hat category (${title(w)})`)
  r = await clickAndSee(10, '구매하고 장착')
  check(r.ok && psql(`select cosmetic from net.cosmetic_equipped where uuid=${who} and type='hat'`) === 'gm_hat_hamburger',
    'bought and equipped GadgetsMenu hat')
  bot.closeWindow(bot.currentWindow)
  await sleep(500)
  results.forEach(x => console.log(x))
  bot.quit()
  setTimeout(() => process.exit(results.some(x => x.startsWith('FAIL')) ? 1 : 0), 500)
})
bot.on('kicked', r => { console.log('KICKED', JSON.stringify(r)); process.exit(2) })
setTimeout(() => { results.forEach(x => console.log(x)); console.log('TIMEOUT'); process.exit(4) }, 60000)
