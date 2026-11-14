// S11 (SkyWars teams): a party of two (A leader, B) and two others join a team match: the party lands in
// one team (same wool cage), the others in another; in the match team chat stays in the team and "!"
// reaches everyone; when C and D are out, A and B win together. node swteam.js <host> <port>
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
const cmd = (target, text) => execFileSync('python', [path.join(repo, 'tools', 'run.py'), 'cmd', target, text], { encoding: 'utf-8', env })
const CONFIG_PACKETS = new Set(['settings', 'custom_payload', 'finish_configuration', 'keep_alive', 'pong', 'resource_pack_receive',
  'select_known_packs', 'configuration_acknowledged', 'cookie_response', 'custom_click_action', 'login_acknowledged'])

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
    bot.lines = []
    bot.logins = 0
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('login', () => bot.logins++)
    const write = bot._client.write.bind(bot._client)
    bot._client.write = (packet, params) => {
      if (bot._client.state === 'configuration' && !CONFIG_PACKETS.has(packet)) return
      write(packet, params)
    }
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', r => reject(new Error(name + ' kicked ' + JSON.stringify(r))))
    bot.once('error', reject)
  })
}
async function until (fn, ms) {
  const start = Date.now()
  while (Date.now() - start < ms) {
    if (fn()) return true
    await sleep(200)
  }
  return false
}
const saw = (bot, text, from = 0) => bot.lines.slice(from).some(l => l.includes(text))
const cage = bot => bot.blockAt(bot.entity.position.offset(0, -0.5, 0))?.name

;(async () => {
  const [a, b, c, d] = [await join('SwTA'), await join('SwTB'), await join('SwTC'), await join('SwTD')]
  await sleep(1500)
  for (const bot of [a, b, c, d]) bot.chat('/party leave')
  await sleep(800)
  a.chat('/party create')
  await sleep(800)
  a.chat('/party invite SwTB')
  await sleep(800)
  b.chat('/party accept SwTA')
  await until(() => saw(a, 'SwTB님이 파티에 참가'), 5000)
  for (const bot of [a, b, c, d]) {
    bot.physicsEnabled = false
    const logins = bot.logins
    cmd('proxy', `send ${bot.username} skywars-1`)
    await until(() => bot.logins > logins, 30000) // a slow host can take ~20 s for the switch
  }
  await sleep(3000)
  for (const bot of [a, b, c, d]) bot.physicsEnabled = true
  a.chat('/sw join team') // the leader brings B
  await sleep(1500)
  c.chat('/sw join team')
  await sleep(800)
  d.chat('/sw join team')
  await sleep(1500)
  const cages = [a, b, c, d].map(cage)
  check(cages[0]?.endsWith('_wool') && cages[0] === cages[1], `party in one team (cages ${cages.join(', ')})`)
  check(cages[2]?.endsWith('_wool') && cages[2] !== cages[0], 'the others in another team')

  const started = await until(() => saw(a, '투표 결과'), 40000)
  check(started, 'team match started')
  await sleep(1000)
  let from = [a, b, c, d].map(x => x.lines.length)
  a.chat('team only')
  await sleep(1500)
  check(saw(b, 'team only', from[1]) && !saw(c, 'team only', from[2]), 'team chat reaches the teammate, not the others')
  from = [a, b, c, d].map(x => x.lines.length)
  await sleep(5500) // the chat cooldown (5 s)
  a.chat('!hello all')
  await sleep(1500)
  // Bots show the signed text; the rendered line ([전체] prefix) is checked in the server log.
  const log = require('node:fs').readFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'network', 'skywars-1', 'logs', 'latest.log'), 'utf-8')
  check(saw(c, 'hello all', from[2]) && saw(d, 'hello all', from[3]) && log.includes('[전체]SwTA: hello all'), '"!" reaches the whole match with [전체]')

  // C and D out: the party wins. The match starts with a 10 s PvP timer during which all damage - and
  // /kill too - is cancelled, so wait it out first; the chats above end only ~9.5 s after the start.
  await sleep(12000)
  const startLine = a.lines.length
  cmd('skywars-1', 'kill SwTC')
  await sleep(500)
  cmd('skywars-1', 'kill SwTD')
  const won = await until(() => a.lines.slice(startLine).some(l => l.includes('승리했습니다') && l.includes('SwTA') && l.includes('SwTB')), 25000)
  check(won, `A and B win together (${a.lines.slice(startLine).find(l => l.includes('승리'))})`)
  results.forEach(r => console.log(r))
  for (const bot of [a, b, c, d]) { bot.chat('/party leave'); bot.quit() }
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 800)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 150000)
