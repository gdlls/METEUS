// Party vs party: two parties of two on PvP; leader A challenges leader C, C declines once, then
// accepts; the four fight as two teams (no hits inside a team), the losing party is killed by the
// console, the winners get the result. node versus.js <host> <port>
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
const cmd = text => execFileSync('python', [path.join(repo, 'tools', 'run.py'), 'cmd', 'pvp-1', text], { encoding: 'utf-8', env })

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', fakeHost: 'pvp.meteus.xgs.kr' })
    bot.lines = []
    bot.titles = []
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('set_title_text', p => bot.titles.push(JSON.stringify(p.text)))
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', r => reject(new Error('kicked ' + JSON.stringify(r))))
    bot.once('error', reject)
  })
}
async function expect (bot, text, from, ms = 6000) {
  const start = Date.now()
  while (Date.now() - start < ms) {
    if (bot.lines.slice(from).some(l => l.includes(text))) return true
    await sleep(100)
  }
  return false
}
async function step (name, bot, action, text) {
  const from = bot.lines.length
  await action()
  const ok = await expect(bot, text, from)
  check(ok, name + (ok ? '' : ` (expected "${text}"; last ${JSON.stringify(bot.lines.slice(-2))})`))
}

;(async () => {
  const [a, b, c, d] = [await join('VsA'), await join('VsB'), await join('VsC'), await join('VsD')]
  await sleep(1500)
  for (const x of [a, b, c, d]) x.chat('/party leave')
  await sleep(800)
  await step('party 1 created', a, () => a.chat('/party create one'), '파티를 생성')
  await step('party 1 joined', a, () => b.chat('/party join VsA one'), 'VsB님이 파티에 참가')
  await step('party 2 created', c, () => c.chat('/party create two'), '파티를 생성')
  await step('party 2 joined', c, () => d.chat('/party join VsC two'), 'VsD님이 파티에 참가')
  await sleep(500)
  await step('a member cannot challenge', b, () => b.chat('/partyfight challenge VsC sword'), '파티장만')
  await step('a leader cannot challenge a member', a, () => a.chat('/partyfight challenge VsD sword'), '파티장이 아닙니다')
  await step('challenge reaches the other leader', c, () => a.chat('/partyfight challenge VsC sword'), '파티 대 파티 도전')
  await step('decline is reported', a, () => c.chat('/partyfight deny VsA'), '거절')
  await step('a declined challenge is gone', c, () => c.chat('/partyfight accept VsA'), '없거나 만료')
  a.chat('/partyfight challenge VsC sword')
  await sleep(700)
  const from = [a, b, c, d].map(x => x.lines.length)
  c.chat('/partyfight accept VsA')
  await sleep(2000)
  const cards = [a, b, c, d].map((x, i) => x.lines.slice(from[i]).find(l => l.includes('파티 대 파티')) || '')
  check(cards.every(Boolean), 'all four get the battle card')
  check(cards[0].includes('레드') && cards[1].includes('레드') && cards[2].includes('블루') && cards[3].includes('블루'),
    'each party is one team (challenger red, challenged blue)')
  await sleep(4000) // 3-2-1
  // Team rule: a teammate hit does nothing.
  const before = d.health
  const mate = c.players.VsD?.entity
  if (mate) {
    await c.lookAt(mate.position.offset(0, 1.6, 0), true)
    c.attack(mate)
    await sleep(800)
  }
  check(mate && d.health === before, `teammates cannot hurt each other (VsD ${before} -> ${d.health})`)
  cmd('kill VsA')
  cmd('kill VsB')
  const ended = await expect(c, '파티 대결 종료', from[2], 8000)
  check(ended && c.lines.slice(from[2]).some(l => l.includes('VsC') && l.includes('VsD') && l.includes('승리')), 'party 2 wins')
  await sleep(1200)
  check(c.titles.some(t => t.includes('승') && t.includes('리')) && a.titles.some(t => t.includes('패배')), 'victory and defeat titles')
  results.forEach(r => console.log(r))
  for (const x of [a, b, c, d]) { x.chat('/party leave') }
  await sleep(500)
  for (const x of [a, b, c, d]) x.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 120000)
