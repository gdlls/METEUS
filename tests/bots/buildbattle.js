// S13 (Build Battle): two bots go lobby -> game selector -> Build Battle (nice lobby on arcade-1).
// Part 1 (Solo): join solo1, countdown -> theme vote -> build (place blocks, floor change via option/NPC,
// time/weather/particles, plot boundary check) -> plot voting (vote 6 points, report build -> staff
// /reports accept) -> winner announced, match & rating & stats recorded, return to nice lobby, clone released.
// Part 2 (Guess The Build): join gtb1, round 1 builder chooses theme, guesser guesses in chat, round 2,
// match ends, GTB match & rating recorded, clone released.
// node buildbattle.js <host> <port>
const path = require('node:path')
const fs = require('node:fs')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const nbt = require(path.join(runtime, 'node_modules', 'prismarine-nbt'))
const [host, port] = process.argv.slice(2)
const repo = path.resolve(__dirname, '..', '..')
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const env = { ...process.env, PYTHONIOENCODING: 'utf-8', MSYS_NO_PATHCONV: '1' }
const cmd = (target, text) => execFileSync('python', [path.join(repo, 'tools', 'run.py'), 'cmd', target, text], { encoding: 'utf-8', env })
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()
const CONFIG_PACKETS = new Set(['settings', 'custom_payload', 'finish_configuration', 'keep_alive', 'pong', 'resource_pack_receive',
  'select_known_packs', 'configuration_acknowledged', 'cookie_response', 'custom_click_action', 'login_acknowledged'])

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
    bot.lines = []
    bot.bars = []
    bot.titles = []
    bot.logins = 0
    bot.on('message', (m, position) => (position === 'game_info' ? bot.bars : bot.lines).push(m.toString()))
    bot._client.on('action_bar', p => bot.bars.push(JSON.stringify(p.text)))
    bot._client.on('set_title_text', p => bot.titles.push(JSON.stringify(p.text)))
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
function findActions (node, out = []) {
  if (Array.isArray(node)) node.forEach(n => findActions(n, out))
  else if (node && typeof node === 'object') {
    if (typeof node.type === 'string' && node.type.includes('custom')) out.push(node)
    Object.values(node).forEach(v => findActions(v, out))
  }
  return out
}
const varint = n => { const out = []; do { let b = n & 0x7f; n >>>= 7; if (n) b |= 0x80; out.push(b) } while (n); return Buffer.from(out) }
function click (bot, action) {
  const tag = nbt.comp(Object.fromEntries(Object.entries(action.additions ?? {}).map(([k, v]) => [k, Array.isArray(v) ? nbt.intArray(v) : nbt.string(String(v))])))
  const named = nbt.writeUncompressed({ type: 'compound', name: '', value: tag.value }, 'big')
  const anonymous = Buffer.concat([named.subarray(0, 1), named.subarray(3)])
  const id = Buffer.from(action.id, 'utf8')
  bot._client.writeRaw(Buffer.concat([varint(0x41), varint(id.length), id, varint(anonymous.length), anonymous]))
}
function nextDialog (bot, ms = 6000) {
  return new Promise((resolve, reject) => {
    const t = setTimeout(() => reject(new Error('no dialog')), ms)
    bot._client.once('show_dialog', p => {
      clearTimeout(t)
      const raw = p.dialog.data ?? p.dialog
      const simple = raw && raw.type === 'compound' ? nbt.simplify(raw) : raw
      setTimeout(() => resolve({ text: JSON.stringify(simple), actions: findActions(simple),
        buttons: (simple?.actions ?? []).map(b => findActions(b)[0]).filter(Boolean) }), 250)
    })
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
const dimension = name => cmd('arcade-1', `execute as ${name} run data get entity ${name} Dimension`).match(/"minecraft:([a-z0-9_]+)"/)?.[1]
const counter = (name, stat) => Number(psql(`select coalesce(max(value),0) from net.stat_counter s join net.player p using (uuid) where p.name='${name}' and s.mode='buildbattle' and s.stat='${stat}'`))

async function toBuildBattleLobby (bot) {
  let d = nextDialog(bot)
  bot.chat('/games')
  d = await d
  const modes = nextDialog(bot)
  click(bot, d.actions[4]) // BedWars, SkyWars, PvP, The Bridge, Build Battle, TNT Run
  const m = await modes
  bot.physicsEnabled = false
  const logins = bot.logins
  click(bot, m.actions[0]) // hub (nice lobby)
  await until(() => bot.logins > logins, 30000) // a slow host can take ~20 s for the switch
  await sleep(2500)
  bot.physicsEnabled = true
}

;(async () => {
  const matchesBefore = Number(psql("select count(*) from net.match where mode='buildbattle'"))
  const releasedBefore = Number(cmd('arcade-1', 'meteuscore worlds').match(/released=(\d+)/)[1])
  const a = await join('BbA')
  const b = await join('BbB')
  await sleep(1500)
  cmd('proxy', 'rank BbA set vip')
  const winsBefore = counter('BbA', 'wins')

  await toBuildBattleLobby(a)
  await toBuildBattleLobby(b)
  check(dimension('BbA') === 'nice' && dimension('BbB') === 'nice', 'both bots arrived in Build Battle lobby (nice)')
  check(a.inventory.slots.some(s => s?.name === 'compass') && a.inventory.slots.some(s => s?.name === 'chest'), 'nice lobby hotbar')

  // ---- Part 1: Solo Build Battle ----
  const tvA = nextDialog(a, 15000)
  const tvB = nextDialog(b, 15000)
  a.chat('/bb join solo1')
  await sleep(800)
  b.chat('/bb join solo1')
  await sleep(1000)
  const world = dimension('BbA')
  check(world?.startsWith('bb_solo1_') && dimension('BbB') === world, `both in solo1 clone (${world})`)

  // Fast-forward lobby countdown -> THEME_VOTE
  cmd('arcade-1', 'bb timer BbA 1')
  const themeDialog = await tvA
  await tvB
  check(themeDialog.buttons.length === 5, `theme vote dialog opened with 5 themes (${themeDialog.buttons.length})`)
  let fromA = a.lines.length
  click(a, themeDialog.buttons[0])
  check(await until(() => saw(a, '투표했습니다', fromA), 4000), 'BbA voted for a theme')

  // Fast-forward theme vote -> BUILD
  fromA = a.lines.length
  cmd('arcade-1', 'bb timer BbA 1')
  check(await until(() => saw(a, '게임 시작! 주제는', fromA), 5000), 'build phase started with chosen theme')
  await sleep(1000)
  check(a.inventory.slots.some(s => s?.name === 'nether_star'), 'builder has options star in slot 8')

  // Change floor using held block via options dialog (D12 floor change verification)
  cmd('arcade-1', 'item replace entity BbA weapon.mainhand with minecraft:diamond_block')
  await sleep(500)
  let optD = nextDialog(a)
  a.chat('/bb options')
  optD = await optD
  fromA = a.lines.length
  click(a, optD.buttons[0]) // options.floor -> floorFromHand
  check(await until(() => saw(a, '바닥을 바꿨습니다', fromA), 4000), 'plot floor changed to diamond_block')
  const arenaSolo = JSON.parse(fs.readFileSync(path.join(repo, 'content', 'buildbattle', 'arenas', 'solo1.json'), 'utf-8'))
  const plot0 = arenaSolo.plots[0]
  const fx = Math.min(plot0[0][0], plot0[1][0]), fy = Math.min(plot0[0][1], plot0[1][1]), fz = Math.min(plot0[0][2], plot0[1][2])
  const floorCheck = cmd('arcade-1', `execute in minecraft:${world} if block ${fx} ${fy} ${fz} minecraft:diamond_block`)
  check(/passed/i.test(floorCheck), `plot floor block verified in world (${floorCheck.trim()})`)

  // VIP option: add particle to plot
  optD = nextDialog(a)
  a.chat('/bb options')
  optD = await optD
  const partD = nextDialog(a)
  click(a, optD.buttons[4]) // particles
  const pd = await partD
  fromA = a.lines.length
  click(a, pd.buttons[1]) // first particle option
  check(await until(() => saw(a, '파티클을 놓았습니다', fromA), 4000), 'VIP particle placed on plot')

  // Out-of-plot boundary enforcement
  fromA = a.lines.length
  cmd('arcade-1', `execute in minecraft:${world} run tp BbA ${fx - 20} ${fy + 5} ${fz - 20}`)
  check(await until(() => saw(a, '플롯 밖으로 나갈 수 없습니다', fromA), 4000), 'leaving plot teleports builder back inside')

  // Fast-forward BUILD -> PLOT_VOTE (plot 0 = BbA's plot)
  let fromB = b.lines.length
  cmd('arcade-1', 'bb timer BbA 1')
  check(await until(() => saw(b, '작품을 평가하세요', fromB), 5000), 'plot voting started (visiting plot 1)')
  await sleep(800)
  // BbA tries voting on own plot -> refused; BbB votes 6 points (slot 5 = 전설 6점) and reports (slot 8 = book)
  fromA = a.lines.length
  a.setQuickBarSlot(5)
  await sleep(200)
  a.activateItem()
  check(await until(() => saw(a, '자기 작품에는 투표할 수 없습니다', fromA), 4000), 'cannot vote on own plot')
  fromB = b.lines.length
  b.setQuickBarSlot(5)
  await sleep(200)
  b.activateItem()
  check(await until(() => saw(b, '전설', fromB), 4000), 'BbB voted 6 (전설) on BbA plot')

  // BbB clicks report item (slot 8) -> files proxy report against BbA
  const reportsBefore = Number(psql("select count(*) from net.report where status='open'"))
  fromB = b.lines.length
  b.setQuickBarSlot(8)
  await sleep(200)
  b.activateItem()
  check(await until(() => saw(b, '작품을 신고했습니다', fromB) && Number(psql("select count(*) from net.report where status='open'")) > reportsBefore, 5000),
    'report item filed open report in net.report')
  const reportId = psql("select id from net.report where status='open' order by id desc limit 1")
  const handleOut = cmd('proxy', `reports accept ${reportId}`)
  check(handleOut.includes('수락했습니다') && psql(`select status from net.report where id=${reportId}`) === 'accepted',
    `staff /reports accept ${reportId} handled report`)

  // Fast-forward plot 0 vote -> plot 1 (BbB's plot), don't vote (default 3 points) -> fast-forward -> results
  fromA = a.lines.length
  cmd('arcade-1', 'bb timer BbA 1')
  await until(() => saw(a, '작품을 평가하세요', fromA), 5000)
  fromA = a.lines.length
  cmd('arcade-1', 'bb timer BbA 1')
  check(await until(() => saw(a, '1위', fromA) && saw(a, '6점', fromA), 5000), 'Solo results: BbA 1st with 6 points')
  check(a.titles.some(t => t.includes('BbA') || t.includes('우승')), 'winner title shown')

  await until(() => Number(psql("select count(*) from net.match where mode='buildbattle'")) > matchesBefore, 10000)
  const soloRated = psql("select p.name || ':' || r.elo from net.rating r join net.player p using (uuid) where p.name in ('BbA','BbB') and r.mode='buildbattle:solo' order by p.name")
  check(soloRated.split('\n').length === 2, `Solo match & ratings recorded (${soloRated.replace(/\n/g, ' ')})`)
  await sleep(1000)
  check(counter('BbA', 'wins') === winsBefore + 1 && counter('BbA', 'highest_points') >= 6,
    `BbA wins=${counter('BbA', 'wins')}, highest_points=${counter('BbA', 'highest_points')}`)

  // Fast-forward ENDING -> back to nice lobby & clone released
  cmd('arcade-1', 'bb timer BbA 1')
  check(await until(() => dimension('BbA') === 'nice' && dimension('BbB') === 'nice', 10000), 'both back in nice lobby after Solo')
  check(await until(() => Number(cmd('arcade-1', 'meteuscore worlds').match(/released=(\d+)/)[1]) > releasedBefore, 10000), 'solo1 clone released')

  // ---- Part 2: Guess The Build ----
  await sleep(1000)
  const matchesBeforeGtb = Number(psql("select count(*) from net.match where mode='buildbattle'"))
  const releasedBeforeGtb = Number(cmd('arcade-1', 'meteuscore worlds').match(/released=(\d+)/)[1])
  a.chat('/bb join gtb1')
  await sleep(800)
  b.chat('/bb join gtb1')
  await sleep(1000)
  const gtbWorld = dimension('BbA')
  check(gtbWorld?.startsWith('bb_gtb1_') && dimension('BbB') === gtbWorld, `both in gtb1 clone (${gtbWorld})`)

  // Fast-forward lobby countdown -> GTB_DELAY -> Round 1 GTB_SELECT (BbA is builder 1)
  const gtbMenu1 = nextDialog(a, 15000)
  cmd('arcade-1', 'bb timer BbA 1')
  await sleep(1500)
  cmd('arcade-1', 'bb timer BbA 1')
  const gm1 = await gtbMenu1
  check(gm1.buttons.length === 3, 'GTB round 1 theme choice opened for builder BbA')
  fromA = a.lines.length
  click(a, gm1.buttons[2]) // hard (+3 pts)
  await until(() => saw(a, '당신이 지을 주제:', fromA), 5000)
  const line1 = a.lines.slice(fromA).find(l => l.includes('당신이 지을 주제:')) || ''
  const theme1 = line1.match(/주제:\s*(.+?)\s*\(\+\d+점\)/)?.[1]?.trim()
  check(Boolean(theme1), `builder received secret theme (${theme1})`)

  // Builder tries spoiling the answer in chat -> blocked
  fromA = a.lines.length
  a.chat(theme1)
  check(await until(() => saw(a, '정답은 말할 수 없습니다', fromA), 4000), 'builder prevented from spoiling the theme in chat')

  // BbB guesses the theme in chat -> earns points, round finishes
  fromA = a.lines.length
  const gtbMenu2 = nextDialog(b, 18000)
  b.chat(theme1)
  check(await until(() => saw(a, 'BbB 님이 주제를 맞혔습니다', fromA), 5000), 'BbB guessed the theme in round 1')

  // Fast-forward end of round 1 + delay -> Round 2 GTB_SELECT (BbB is builder 2)
  await sleep(1200)
  cmd('arcade-1', 'bb timer BbA 1')
  await sleep(1500)
  cmd('arcade-1', 'bb timer BbA 1')
  const gm2 = await gtbMenu2
  fromB = b.lines.length
  click(b, gm2.buttons[0]) // easy (+1 pt)
  await until(() => saw(b, '당신이 지을 주제:', fromB), 5000)
  // Nobody guesses round 2 -> fast-forward build timer -> GTB results (BbA & BbB both got 3 pts in round 1)
  fromA = a.lines.length
  cmd('arcade-1', 'bb timer BbA 1')
  check(await until(() => saw(a, 'Guess The Build 결과', fromA), 6000), 'GTB results announced after all rounds')
  await until(() => Number(psql("select count(*) from net.match where mode='buildbattle'")) > matchesBeforeGtb, 10000)
  const gtbRated = psql("select p.name || ':' || r.elo from net.rating r join net.player p using (uuid) where p.name in ('BbA','BbB') and r.mode='buildbattle:gtb' order by p.name")
  check(gtbRated.split('\n').length === 2, `GTB match & ratings recorded (${gtbRated.replace(/\n/g, ' ')})`)

  cmd('arcade-1', 'bb timer BbA 1')
  check(await until(() => dimension('BbA') === 'nice' && dimension('BbB') === 'nice', 10000), 'both back in nice lobby after GTB')
  check(await until(() => Number(cmd('arcade-1', 'meteuscore worlds').match(/released=(\d+)/)[1]) > releasedBeforeGtb, 10000), 'gtb1 clone released')

  results.forEach(r => console.log(r))
  for (const bot of [a, b]) bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => { results.forEach(r => console.log(r)); console.log('ERROR', e.message); process.exit(3) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 240000)
