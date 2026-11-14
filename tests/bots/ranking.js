// Leaderboards: /ranking on a server opens the boards (top 10 with heads, own place), ◀ ▶ move
// between boards, the search box finds a player's line. node ranking.js <host> <port> <name> [fakeHost]
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const nbt = require(path.join(runtime, 'node_modules', 'prismarine-nbt'))
const [host, port, name, fakeHost] = process.argv.slice(2)
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', ...(fakeHost ? { fakeHost } : {}) })
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const { execFileSync } = require('node:child_process')
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()
// The fight wins board is filled from the PvP server's match history once a minute: wait for its leader.
async function winsLeader () {
  for (let i = 0; i < 40; i++) {
    const top = psql("select p.name from net.stat_counter s join net.player p using (uuid) where s.mode = 'pvp' and s.stat = 'duel_wins' order by s.value desc, p.name limit 1")
    if (top) return top
    await sleep(2000)
  }
  return ''
}
// Board order as the server builds it: content/leaderboards.json, then one board per parkour course, then endless parkour.
const content = path.resolve(__dirname, '..', '..', 'content')
const boards = require(path.join(content, 'leaderboards.json')).boards.map(b => b.title)
  .concat(require(path.join(content, 'parkour.json')).courses.map(c => c.name + ' 기록'))
  .concat(['무한 파쿠르 최고 점수'])
const N = boards.length
const WINS = boards.indexOf('PvP 듀얼 승리') + 1

function findActions (node, out = []) {
  if (Array.isArray(node)) node.forEach(n => findActions(n, out))
  else if (node && typeof node === 'object') {
    if (typeof node.type === 'string' && node.type.includes('custom')) out.push(node)
    Object.values(node).forEach(v => findActions(v, out))
  }
  return out
}
const varint = n => { const out = []; do { let b = n & 0x7f; n >>>= 7; if (n) b |= 0x80; out.push(b) } while (n); return Buffer.from(out) }
function click (action, inputs) {
  const tag = nbt.comp(Object.fromEntries(Object.entries({ ...(action.additions ?? {}), ...inputs }).map(([k, v]) => [k, Array.isArray(v) ? nbt.intArray(v) : nbt.string(String(v))])))
  const named = nbt.writeUncompressed({ type: 'compound', name: '', value: tag.value }, 'big')
  const anonymous = Buffer.concat([named.subarray(0, 1), named.subarray(3)])
  const id = Buffer.from(action.id, 'utf8')
  bot._client.writeRaw(Buffer.concat([varint(0x41), varint(id.length), id, varint(anonymous.length), anonymous]))
}
function nextDialog (ms = 6000) {
  return new Promise((resolve, reject) => {
    const t = setTimeout(() => reject(new Error('no dialog')), ms)
    bot._client.once('show_dialog', p => {
      clearTimeout(t)
      const raw = p.dialog.data ?? p.dialog
      const simple = raw && raw.type === 'compound' ? nbt.simplify(raw) : raw
      setTimeout(() => resolve({ text: JSON.stringify(simple), actions: findActions(simple) }), 250) // callbacks register next tick
    })
  })
}

bot.once('spawn', async () => {
  try {
    const leader = await winsLeader()
    await sleep(2000)
    let d = nextDialog()
    bot.chat('/ranking')
    d = await d
    check(d.text.includes('PvP SWORD') && d.text.includes(`(1/${N})`), 'opens at the first PvP board')
    check(d.text.includes('내 순위'), 'shows the viewer\'s place line')
    if (process.env.DEBUG) console.log(JSON.stringify(d.actions), d.text.slice(0, 1500))
    check(d.actions.length >= 3, `prev / search / next buttons (${d.actions.length})`)
    let n = nextDialog()
    click(d.actions[2], { search: '' })
    n = await n
    check(n.text.includes('PvP AXE') && n.text.includes(`(2/${N})`), '▶ moves to the next board')
    let p = nextDialog()
    click(n.actions[0], { search: '' })
    p = await p
    check(p.text.includes('PvP SWORD'), '◀ goes back')
    let last = nextDialog()
    click(p.actions[0], { search: '' })
    let wins = await last
    check(wins.text.includes(boards[N - 1]) && wins.text.includes(`(${N}/${N})`), '◀ wraps to the last board')
    for (let i = N; i > WINS; i--) { // back to the duel wins board (it has entries)
      last = nextDialog()
      click(wins.actions[0], { search: '' })
      wins = await last
    }
    check(wins.text.includes('PvP 듀얼 승리'), `reached the duel wins board (${WINS}/${N})`)
    if (process.env.DEBUG) console.log(wins.text.slice(wins.text.indexOf('body'), wins.text.indexOf('body') + 600))
    check(leader && /"(object|player)":/.test(wins.text) && wins.text.includes(leader), `entries carry player heads (leader ${leader})`)
    const found = nextDialog()
    click(wins.actions[1], { search: leader })
    const f = await found
    check(f.text.includes('검색') && f.text.includes(leader), 'search finds a player\'s line')
  } catch (e) {
    results.push('FAIL ' + e.message)
  }
  results.forEach(r => console.log(r))
  bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})
bot.on('kicked', r => { console.log('KICKED', JSON.stringify(r)); process.exit(2) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 60000)
