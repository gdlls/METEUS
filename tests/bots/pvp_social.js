// S23 (PvP server on the network): friends, parties and blocks between the PvP plugin and the rest of
// the network. SocP is on the PvP server, SocL in the lobby.
//  - a friend request sent from the PvP friend menu reaches the lobby player (through the proxy)
//  - the proxy's /friend accept makes them friends, and the PvP friend menu shows it
//  - a party made in the lobby is the PvP plugin's party (its menu lists both); leaving there works
//  - a block from the PvP plugin (/ignore) is the network's block (the proxy stops /msg)
// node pvp_social.js <host> <port>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port] = process.argv.slice(2)
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()

function join (name, fakeHost) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', ...(fakeHost ? { fakeHost } : {}) })
    bot.lines = []
    bot.on('message', m => bot.lines.push(m.toString()))
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', r => reject(new Error(name + ' kicked ' + JSON.stringify(r))))
    bot.once('error', reject)
  })
}

async function until (fn, ms = 8000) {
  const end = Date.now() + ms
  while (Date.now() < end) {
    if (fn()) return true
    await sleep(150)
  }
  return false
}

const said = (bot, from, ...words) => bot.lines.slice(from).some(l => words.every(w => l.includes(w)))
const windowText = bot => bot.currentWindow
  ? JSON.stringify(bot.currentWindow.slots.filter(s => s && s.slot < bot.currentWindow.inventoryStart))
  : ''
const heads = bot => bot.currentWindow
  ? bot.currentWindow.slots.filter(s => s && s.slot < bot.currentWindow.inventoryStart && s.name === 'player_head').length
  : 0

async function openScreen (bot, command) {
  if (bot.currentWindow) bot.closeWindow(bot.currentWindow)
  await sleep(300)
  bot.chat(command)
  return until(() => bot.currentWindow, 5000)
}

async function click (bot, slot) {
  await bot.clickWindow(slot, 0, 0)
  await sleep(400)
}

;(async () => {
  const ids = "(select uuid from net.player where name in ('SocL','SocP'))"
  psql(`delete from net.friend where a in ${ids} and b in ${ids}; delete from net.friend_request where from_uuid in ${ids} and to_uuid in ${ids};`
    + ` delete from net.block where blocker in ${ids} and blocked in ${ids}`)
  const l = await join('SocL')
  const p = await join('SocP', 'pvp.meteus.xgs.kr')
  await sleep(2500)
  p.chat('/agree')
  await sleep(1500)
  if (p.currentWindow) p.closeWindow(p.currentWindow)

  // A friend request from the PvP friend menu (add -> type the name) reaches the lobby.
  let from = l.lines.length
  check(await openScreen(p, '/friend'), '/friend (proxy) opens the PvP friend menu')
  await click(p, 4) // add
  await until(() => p.currentWindow, 3000)
  await click(p, 45) // type a name
  await sleep(500)
  p.chat('SocL')
  check(await until(() => said(l, from, 'SocP', '친구'), 6000), `the request from the PvP menu reaches the lobby (${l.lines.at(-1)})`)
  check(psql(`select count(*) from net.friend_request where from_uuid = (select uuid from net.player where name = 'SocP') and to_uuid = (select uuid from net.player where name = 'SocL')`) === '1',
    'the request is in the network table')
  await sleep(1000)

  // Accepted with the proxy's command; the PvP menu then lists the friend.
  from = p.lines.length
  l.chat('/friend accept SocP')
  check(await until(() => said(p, from, 'SocL', '친구'), 6000), 'accepted through the proxy (PvP side told)')
  await sleep(1500)
  check(await openScreen(p, '/friend') && await until(() => windowText(p).includes('SocL'), 3000),
    'the PvP friend menu lists the new friend')
  if (p.currentWindow) p.closeWindow(p.currentWindow)
  await sleep(800)

  // A lobby party is the PvP plugin's party.
  from = p.lines.length
  l.chat('/party invite SocP')
  await until(() => said(p, from, 'SocL'), 5000)
  await sleep(800)
  p.chat('/party accept')
  await sleep(1500)
  check(await openScreen(p, '/party') && await until(() => heads(p) >= 2 && windowText(p).includes('SocL'), 3000),
    `the PvP party menu lists both members (heads=${heads(p)})`)
  from = l.lines.length
  await click(p, 51) // leave
  check(await until(() => said(l, from, 'SocP', '떠났'), 5000), `leaving in the PvP menu leaves the network party (${l.lines.at(-1)})`)
  await sleep(1000)
  l.chat('/party disband')
  await sleep(1000)

  // A block from the PvP plugin is the network's block.
  p.chat('/ignore add SocL')
  check(await until(() => psql(`select count(*) from net.block where blocker = (select uuid from net.player where name = 'SocP')`
    + ` and blocked = (select uuid from net.player where name = 'SocL')`) === '1', 5000), '/ignore on PvP writes the network block')
  await sleep(1500)
  from = p.lines.length
  l.chat('/msg SocP 차단 확인 메시지')
  await sleep(2000)
  check(!said(p, from, '차단 확인 메시지'), 'the proxy keeps the blocked player\'s /msg away')
  p.chat('/ignore remove SocL')
  check(await until(() => psql(`select count(*) from net.block where blocker = (select uuid from net.player where name = 'SocP')`) === '0', 5000),
    '/ignore remove lifts it on the network')
  await sleep(1000)
  l.chat('/friend remove SocP')
  await sleep(1000)

  if (results.some(r => r.startsWith('FAIL'))) {
    console.log('--- SocL:', l.lines.slice(-10).join(' | ').slice(0, 1200))
    console.log('--- SocP:', p.lines.slice(-10).join(' | ').slice(0, 1200))
  }
  for (const bot of [l, p]) bot.quit()
  results.forEach(r => console.log(r))
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => {
  results.forEach(r => console.log(r))
  console.log('ERROR', e.message)
  process.exit(3)
})
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 120000)
