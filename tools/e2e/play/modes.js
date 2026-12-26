// every remaining mode through its own lobby NPC: seated together, the waiting screen, start, first look, leave
const { join, sleep } = require('../lib')
const { snap } = require('../hud')
const items = (p) =>
  p
    .inv()
    .map((i) => i.s + ':' + i.id + (i.n > 1 ? 'x' + i.n : '') + (i.name ? ' ' + i.name : ''))
    .join(', ')
const M = {
  'sky-team': ['skywars-lobby', /팀|듀오/, 4],
  'br-2': ['bridge-lobby', /2v2|2:2/, 4],
  'br-4': ['bridge-lobby', /4v4|4:4/, 8],
  'bw-duo': ['bwlobby', /듀오/, 4],
  'bb-duo': ['buildbattle-lobby', /듀오/, 4],
}
;(async () => {
  const V = ['1.20.4', '1.21.4', '1.21.11', '26.1', '1.20.6', '1.21.1', '1.21.6', '1.21.9']
  const [srv, re, n] = M[process.argv[2]]
  const ps = []
  for (let i = 0; i < n; i++) ps.push(await join('M' + i + process.argv[2].replace('-', ''), V[i % 8]))
  await sleep(800)
  for (const p of ps) p.cmd('server ' + srv)
  await sleep(2500)
  const lab = [
    ...new Set(
      Object.values(ps[0].ents)
        .filter((e) => e.meta?.[23] !== undefined)
        .map((e) => require('../lib').plain(e.meta[23]).split('\n')[0]),
    ),
  ]
  const l = lab.find((x) => re.test(x))
  console.log('npcs', lab, '→', l)
  for (const p of ps) {
    await p.goClick(l)
    await sleep(600)
    const w = p.window()
    if (w) {
      const f = w.items.filter((i) => i.name?.trim())
      if (p === ps[0]) console.log(w.title, f.map((i) => i.s + ' ' + i.name).join('; '))
      const m = f.find((i) => /빠른/.test(i.name)) || f[0]
      await Promise.race([p.bot.clickWindow(m.s, 0, 0).catch(() => {}), sleep(600)])
    }
  }
  await sleep(1500)
  const a = ps[0]
  snap('waiting', a)
  console.log(items(a))
  const g0 = a.bot.game.gameMode
  await a
    .until(() => /survival|creative/.test(a.bot.game.gameMode), 110000, 'start')
    .catch((e) => console.log(e.message))
  await sleep(3000)
  for (const p of [a, ps.at(-1)]) {
    snap('start', p)
    console.log(items(p))
    console.log('tab', JSON.stringify(p.tabView().players.map((x) => x.d)))
  }
  console.log(
    ps.map((p) => p.name + ' ' + p.bot.game.gameMode + ' ' + p.bot.entity.position.floored()).join('; '),
  )
  const k = ps[1].chat.length
  ps[0].bot.chat('팀 안녕')
  await sleep(700)
  for (const p of ps)
    console.log(
      ' hears',
      p.name,
      p.chat.filter((c) => /팀 안녕/.test(c)),
    )
  for (const p of ps.slice(1)) {
    p.cmd('lobby')
    await sleep(300)
  }
  await sleep(4000)
  snap('all others left', a)
  console.log(a.chat.slice(-6), a.titles.slice(-3))
  for (const p of ps)
    if (p.errors.length || p.ended || p.setbacks.length > 12)
      console.log(p.name, p.errors, p.ended, p.setbacks.length)
  process.exit()
})().catch((e) => {
  console.log('FAIL', e.stack)
  process.exit()
})
