// Ranked duels to the end, one kit after the other. pvp.js versionA,versionB kits
const { join, sleep, plain, Vec3 } = require('../lib')
const { snap } = require('../hud')
const { fight, hold } = require('../act')
const { go } = require('../path')
const items = (p) =>
  p
    .inv()
    .map((i) => i.s + ':' + i.id + (i.n > 1 ? 'x' + i.n : '') + (i.name ? ' ' + i.name : ''))
    .join(', ')
;(async () => {
  const vs = (process.argv[2] || '1.20.4,1.21.11').split(',')
  const kits = (process.argv[3] || 'SWORD,AXE,UHC,POT').split(',')
  const ps = []
  for (const [i, v] of vs.entries()) ps.push(await join('Pv' + i + '_' + v.replace(/\./g, ''), v))
  await sleep(800)
  const [a, z] = ps
  for (const p of ps) {
    p.cmd('server pvp_lobby')
    await sleep(1800)
    const w = p.window()
    if (w && /규칙/.test(w.title)) {
      await p.bot.clickWindow(11, 0, 0).catch(() => {})
      await sleep(800)
      console.log(p.name, 'agreed', p.chat.slice(-2), p.window()?.title)
    }
  }
  console.log(items(a))
  if (process.env.TRACE) ps.forEach((p) => require('../trace')(p))
  for (const kit of kits) {
    const c = a.chat.length,
      sb = ps.map((p) => p.setbacks.length)
    console.log('=====', kit)
    for (const p of ps) {
      await p.goClick('랭크전')
      await p.until(() => p.window(), 4000)
      await sleep(200)
      const w = p.window()
      const it = w.items.find((i) => i.name === kit)
      await p.bot.clickWindow(it.s, 0, 0).catch(() => {})
      await sleep(600)
      console.log(p.name, 'queue', p.chat.slice(-1), p.actionbars.slice(-1), p.window()?.title)
      if (p.bot.currentWindow) p.bot.closeWindow(p.bot.currentWindow)
    }
    if (kit === kits[0]) snap('queued', a)
    await a
      .until(() => a.titles.slice(-4).some((t) => /곧 시작/.test(t)), 30000, 'duel')
      .catch((e) => console.log(e.message))
    await sleep(1000)
    snap('duel', a)
    console.log(items(a))
    console.log('titles', a.titles.slice(-6))
    await a.until(() => a.titles.at(-1) && !/^[0-9]+$/.test(a.titles.at(-1)), 15000, 'go').catch(() => {})
    await sleep(5000)
    const t0 = Date.now()
    const ended = () => ps.some((p) => p.chat.slice(p.k || 0).some((c) => / [2-9] : | : [2-9]/.test(c)))
    ps.forEach((p) => {
      p.k = p.chat.length
      p.tk = p.titles.length
    })
    for (let r = 0; r < 14 && !ended(); r++) {
      await go(
        a,
        (x, y, q) => {
          const e = z.bot.entity.position
          return Math.hypot(x + 0.5 - e.x, q + 0.5 - e.z) < 3
        },
        { maxDrop: 3, ms: 20000, sprint: true, stop: ended },
      )
      await fight(a, z.name, { ms: 15000, stop: ended, re: kit === 'AXE' ? /_axe/ : /sword/ })
      await sleep(300)
    }
    console.log('fight took', (Date.now() - t0) / 1000, 'z hp', z.bot.health)
    await sleep(1500)
    snap('end', a)
    console.log(items(a))
    for (let k = 0; k < 10; k++) {
      await sleep(1500)
      console.log(
        'after',
        k,
        a.bot.game.gameMode,
        a.bot.entity.position.floored().toString(),
        a.world?.worldState?.name || a.bot.game.dimension,
        JSON.stringify(a.sidebar()).slice(0, 120),
        a.window()?.title,
        a.actionbars.at(-1),
        items(a).slice(0, 150),
        '|z',
        z.bot.game.gameMode,
        z.bot.entity.position.floored().toString(),
      )
      if (/METEUS/.test(a.sidebar()[0] || '')) break
    }
    await sleep(1500)
    console.log('chat\n' + a.chat.slice(c).join('\n'), '\n-- z\n' + z.chat.slice(-6).join('\n'))
    console.log(
      'titles',
      a.titles.slice(-5),
      z.titles.slice(-5),
      'setbacks',
      ps.map((p, i) => p.setbacks.length - sb[i]),
    )
  }
  for (const p of ps) console.log(p.name, p.errors)
  process.exit()
})().catch((e) => {
  console.log('FAIL', e.stack)
  process.exit()
})
