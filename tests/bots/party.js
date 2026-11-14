// S04 (parties): create with a password, join by password, invite/accept, the party Dialog, the
// members following their leader from the lobby to PvP, then a random split party battle of the PvP
// plugin ended by console kills, and disband clearing every server's copy.
// node party.js <host> <port>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port] = process.argv.slice(2)
const repo = path.resolve(__dirname, '..', '..')
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const env = { ...process.env, PYTHONIOENCODING: 'utf-8', MSYS_NO_PATHCONV: '1' }
const CONFIG_PACKETS = new Set(['settings', 'custom_payload', 'finish_configuration', 'keep_alive', 'pong', 'resource_pack_receive',
  'select_known_packs', 'configuration_acknowledged', 'cookie_response', 'custom_click_action', 'login_acknowledged'])
const cmd = (target, text) => execFileSync('python', [path.join(repo, 'tools', 'run.py'), 'cmd', target, text], { encoding: 'utf-8', env })

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
    bot.lines = []
    bot.titles = []
    bot.dialogs = []
    bot.logins = 0
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('set_title_text', p => bot.titles.push(JSON.stringify(p.text)))
    bot._client.on('show_dialog', p => bot.dialogs.push(JSON.stringify(p.dialog.data ?? p.dialog)))
    bot._client.on('login', () => bot.logins++)
    // mineflayer keeps sending position packets even with physics off; while the proxy moves the bot
    // (configuration state) those would be encoded with the wrong ids and Velocity drops the player.
    const write = bot._client.write.bind(bot._client)
    bot._client.write = (packet, params) => {
      if (bot._client.state === 'configuration' && !CONFIG_PACKETS.has(packet)) return
      write(packet, params)
    }
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', r => reject(new Error('kicked ' + JSON.stringify(r))))
    bot.once('error', reject)
  })
}

/** Waits until a line containing `text` arrives after line `from`. */
async function expect (bot, text, from, ms = 6000) {
  const start = Date.now()
  while (Date.now() - start < ms) {
    const found = bot.lines.slice(from).find(l => l.includes(text))
    if (found) return found
    await sleep(100)
  }
  return null
}

async function step (name, bot, action, text, ms) {
  const from = bot.lines.length
  await action()
  const line = await expect(bot, text, from, ms)
  check(line, `${name}${line ? '' : ' (expected "' + text + '"; last: ' + JSON.stringify(bot.lines.slice(-3)) + ')'}`)
  return line
}

async function until (fn, ms) {
  const start = Date.now()
  while (Date.now() - start < ms) {
    if (fn()) return true
    await sleep(150)
  }
  return false
}

;(async () => {
  const a = await join('PartyA')
  const b = await join('PartyB')
  const c = await join('PartyC')
  await sleep(1500)
  for (const bot of [a, b, c]) bot.chat('/party leave')
  await sleep(800)

  // Lobby: the party screen, create with a password, join by password, invite and accept.
  let before = a.dialogs.length
  a.chat('/party')
  check(await until(() => a.dialogs.length > before && a.dialogs.at(-1).includes('파티'), 4000), '/party opens the party Dialog on the lobby (proxy -> open)')
  await step('create with a password', a, () => a.chat('/party create pw123'), '비밀번호가 있는 파티를 생성')
  await step('wrong password is refused', c, () => c.chat('/party join PartyA nope'), '비밀번호가 틀렸습니다')
  await step('join by password', a, () => b.chat('/party join PartyA pw123'), 'PartyB님이 파티에 참가')
  await step('invite reaches the player', c, () => a.chat('/party invite PartyC'), '파티 초대')
  await step('accept the invite', a, () => c.chat('/party accept PartyA'), 'PartyC님이 파티에 참가')
  await step('party list shows members and servers', a, () => a.chat('/party list'), 'PartyC')
  before = a.dialogs.length
  a.chat('/party')
  check(await until(() => a.dialogs.length > before && a.dialogs.at(-1).includes('PartyB') && a.dialogs.at(-1).includes('PartyC'), 4000),
    'party Dialog lists the members (lobby has the party copy)')
  await step('party chat', b, () => a.chat('/pc 안녕 파티'), '안녕 파티')

  // The leader goes to PvP; the members in the lobby follow.
  for (const bot of [a, b, c]) bot.physicsEnabled = false
  const logins = [a, b, c].map(x => x.logins)
  cmd('proxy', 'send PartyA pvp-1')
  const followed = await until(() => [a, b, c].every((x, i) => x.logins > logins[i]), 15000)
  check(followed, 'members follow the leader to PvP')
  check(b.lines.some(l => l.includes('따라 이동')), 'members are told they follow the leader')
  await sleep(3000)
  for (const bot of [a, b, c]) bot.physicsEnabled = true

  // On PvP the party is the PvP plugin's party (its copy of the proxy's): a random split battle.
  for (const bot of [a, b, c]) bot.chat('/agree')
  await sleep(1500)
  for (const bot of [a, b, c]) if (bot.currentWindow) bot.closeWindow(bot.currentWindow)
  let from = [a, b, c].map(x => x.lines.length)
  const titleFrom = [a, b, c].map(x => x.titles.length)
  // The bots stand still in the arena (console kills decide it): without this mineflayer falls through
  // chunks it has not received yet and the plugin counts that as leaving the arena.
  for (const bot of [a, b, c]) bot.physicsEnabled = false
  a.chat('/pb random')
  check(await until(() => [a, b, c].every((x, i) => x.lines.slice(from[i]).some(l => l.includes('랜덤 팀전') && l.includes('시작'))), 8000),
    'random split battle starts for every member (the PvP plugin sees the party)')
  // The first battle after a boot may build its arena first: up to 30 s.
  check(await until(() => [a, b, c].every((x, i) => x.titles.slice(titleFrom[i]).some(t => t.includes('시작!'))), 30000),
    'countdown ends with 시작! for every member')
  const won = (x, i) => x.titles.slice(titleFrom[i]).some(t => t.includes('승리!'))
  const lost = (x, i) => x.titles.slice(titleFrom[i]).some(t => t.includes('패배'))
  const ended = () => [a, b, c].some((x, i) => won(x, i) || lost(x, i))
  for (const x of [c, b]) {
    if (ended()) break
    cmd('pvp-1', `kill ${x.username}`)
    await until(ended, 4000)
  }
  check(ended(), 'the battle ends when a team is out (console kills)')
  if (!ended()) for (const x of [a, b, c]) console.log(`--- ${x.username}:`, x.lines.slice(-8).join(' | ').slice(0, 900), '|| titles', x.titles.slice(-4).join(' ').slice(0, 400))
  await sleep(1000)
  check([a, b, c].some(won) && [a, b, c].some(lost) && [a, b, c].every((x, i) => won(x, i) || lost(x, i)), 'victory / defeat titles')
  await sleep(5000) // back to the lobby
  for (const bot of [a, b, c]) bot.physicsEnabled = true

  // Disband: every server drops its copy.
  await step('disband reaches members', b, () => a.chat('/party disband'), '해체')
  await sleep(500)
  await step('PvP no longer sees the party', a, () => a.chat('/pb random'), '먼저 파티를')
  const errors = cmd('pvp-1', 'meteuscore commands').includes('Exception')
  check(!errors, 'no exception reported by the PvP console')

  results.forEach(r => console.log(r))
  for (const bot of [a, b, c]) bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 180000)
