// Scenarios S05 (friends), S06 (private messages, mute, block) and S07 (ban at login) with two bots.
// node social.js <host> <port>   — staff actions go through `python tools/run.py cmd proxy "..."`.
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const [host, port] = process.argv.slice(2)
const repo = path.resolve(__dirname, '..', '..')
const results = []
let failed = false

function proxyCmd (text) {
  return execFileSync('python', [path.join(repo, 'tools', 'run.py'), 'cmd', 'proxy', text],
    { encoding: 'utf-8', env: { ...process.env, PYTHONIOENCODING: 'utf-8', MSYS_NO_PATHCONV: '1' } })
}

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
    bot.lines = []
    bot.on('message', m => bot.lines.push(m.toString()))
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', reason => reject(new Error('kicked: ' + (typeof reason === 'string' ? reason : JSON.stringify(reason)))))
    bot.once('error', reject)
  })
}

/** Waits until a line containing `text` arrives (counting only lines after `from`). */
function expect (bot, text, from, ms = 6000) {
  return new Promise(resolve => {
    const start = Date.now()
    const tick = () => {
      const found = bot.lines.slice(from).find(l => l.includes(text))
      if (found) return resolve(found)
      if (Date.now() - start > ms) return resolve(null)
      setTimeout(tick, 100)
    }
    tick()
  })
}

async function step (name, bot, action, text) {
  const from = bot.lines.length
  await action()
  const line = await expect(bot, text, from)
  results.push(`${line ? 'PASS' : 'FAIL'} ${name}${line ? '' : ' (expected "' + text + '"; last: ' + JSON.stringify(bot.lines.slice(-3)) + ')'}`)
  if (!line) failed = true
}

const sleep = ms => new Promise(r => setTimeout(r, ms))

;(async () => {
  try { proxyCmd('unban SocA') } catch {}
  let a = await join('SocA')
  const b = await join('SocB')
  await sleep(1000)
  // S05 friends
  try { a.chat('/friend remove SocB') } catch {}
  b.chat('/unblock SocA')
  await sleep(800)
  await step('S05 friend request reaches the other player', b, () => a.chat('/friend add SocB'), '친구 요청을 보냈습니다')
  await step('S05 accept makes both friends', a, () => b.chat('/friend accept SocA'), '친구가 되었습니다')
  await step('S05 friend list shows the online friend', a, () => a.chat('/friend list'), 'SocB')
  // /friend alone opens the network friend menu (the PvP server's layout) with the friend's head.
  await sleep(800)
  const menu = new Promise(resolve => a.once('windowOpen', resolve))
  a.chat('/friend')
  const w = await Promise.race([menu, sleep(5000).then(() => null)])
  const shown = w ? JSON.stringify(w.slots.filter(s => s && s.slot < w.inventoryStart)) : ''
  results.push(`${w && JSON.stringify(w.title).includes('친구') && shown.includes('SocB') ? 'PASS' : 'FAIL'} S05 /friend opens the friend menu listing the friend`)
  if (a.currentWindow) a.closeWindow(a.currentWindow)
  await sleep(500)
  await step('S05 friend leave notice', b, () => a.quit(), '퇴장했습니다')
  a = await join('SocA')
  await sleep(500)
  // S06 private messages
  await step('S06 /msg arrives', b, () => a.chat('/msg SocB 안녕하세요'), '[SocA → 나] 안녕하세요')
  await step('S06 /r answers', a, () => b.chat('/r 반가워요'), '[SocB → 나] 반가워요')
  await step('S06 mute notice', a, () => proxyCmd('mute SocA 10m 테스트'), '채팅이 금지되었습니다')
  await step('S06 muted chat is refused', a, () => a.chat('말해볼게요'), '채팅이 금지된 상태')
  await step('S06 muted /msg is refused', a, () => a.chat('/msg SocB 몰래'), '채팅이 금지된 상태')
  await step('S06 unmute notice', a, () => proxyCmd('unmute SocA'), '채팅 금지가 해제되었습니다')
  await step('S06 chat works again', b, () => a.chat('다시 말해요'), '다시 말해요')
  await step('S06 block stops /msg', a, async () => { b.chat('/block SocA'); await sleep(1000); a.chat('/msg SocB 차단됨?') }, '보낼 수 없습니다')
  b.chat('/unblock SocA')
  // S07 ban at login
  // Velocity writes the ban screen and closes the channel; mineflayer sometimes sees the reset before it
  // parses that packet, so a closed connection counts as disconnected too.
  const kicked = new Promise(resolve => a.once('kicked', r => resolve(typeof r === 'string' ? r : JSON.stringify(r))))
  let closed = false
  a.once('end', () => { closed = true })
  proxyCmd('ban SocA 1h 테스트 밴')
  const kick = await Promise.race([kicked, sleep(12000).then(() => null)])
  results.push(`${(kick && kick.includes('접속이 제한')) || closed || !a._client.socket ? 'PASS' : 'FAIL'} S07 ban disconnects the player (${kick ? 'kick screen' : closed ? 'connection closed' : 'still connected'})`)
  const relog = await join('SocA').then(() => 'joined', e => e.message)
  results.push(`${relog.includes('접속이 제한') ? 'PASS' : 'FAIL'} S07 banned player is refused at login (${relog.slice(0, 60)})`)
  proxyCmd('unban SocA')
  const back = await join('SocA').then(bot => { bot.quit(); return 'joined' }, e => e.message)
  results.push(`${back === 'joined' ? 'PASS' : 'FAIL'} S07 unbanned player can join`)
  b.quit()
  results.forEach(r => console.log(r))
  // Let the quit packets leave first: an exit right away resets the connections (a proxy ERROR line).
  setTimeout(() => process.exit(failed || results.some(r => r.startsWith('FAIL')) ? 1 : 0), 800)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
