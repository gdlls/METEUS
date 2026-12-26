// a whole Build Battle: 3+ builders stay busy, vote on every plot, read the results
const { join, sleep, Vec3 } = require('../lib')
const { snap } = require('../hud')
;(async () => {
  const vs = (process.argv[2] || '1.20.4,1.21.11,26.1').split(',')
  const mode = process.argv[3] || '솔로'
  const ps = []
  for (const [i, v] of vs.entries()) ps.push(await join('F' + i + '_' + v.replace(/\./g, ''), v))
  await sleep(800)
  const a = ps[0]
  for (const p of ps) p.cmd('server buildbattle-lobby')
  await sleep(2200)
  for (const p of ps) {
    await p.goClick(mode)
    await sleep(300)
  }
  const t0 = Date.now()
  let last = '',
    ended = 0,
    n = 0
  while (Date.now() - t0 < 900e3) {
    await sleep(1000)
    n++
    for (const p of ps) {
      const w = p.window()
      if (w && /주제|투표/.test(w.title) && n % 2)
        await Promise.race([
          p.bot.clickWindow(w.items.filter((i) => i.name?.trim())[0].s, 0, 0).catch(() => {}),
          sleep(500),
        ])
      if (n % 25 === 0 && p.bot.game.gameMode === 'creative') {
        const I = require('prismarine-item')(p.bot.registry)
        await Promise.race([
          p.bot.creative.setInventorySlot(36, new I(p.bot.registry.itemsByName.stone.id, 64)).catch(() => {}),
          sleep(800),
        ])
        p.bot.setQuickBarSlot(0)
        const q = p.bot.entity.position.floored()
        await Promise.race([
          p.bot
            ._placeBlockWithOptions(p.bot.blockAt(q.offset(1 + ((n / 25) % 8), -1, 0)), new Vec3(0, 1, 0), {
              swingArm: 'right',
              forceLook: true,
            })
            .catch(() => {}),
          sleep(1500),
        ])
        p.bot.look(Math.random() * 6, 0, true)
      }
    }
    const v = ps.map((p) => p.inv().filter((i) => i.s >= 36 && i.name))
    const st =
      a
        .sidebar()
        .join('|')
        .replace(/[0-9:]+/g, 'N') + a.bot.game.gameMode
    if (st !== last) {
      last = st
      console.log('\n@' + n)
      snap('state', a)
      console.log(v[0].map((i) => i.s + ' ' + i.name).join(', '))
      if (/투표|작품|플롯|평가/.test(st) && a.bot.game.gameMode !== 'creative')
        for (const [i, p] of ps.entries()) {
          const its = v[i].filter((x) => x.s < 44)
          if (its.length > 3) {
            p.use(its[(i + 2) % its.length].s - 36)
            await sleep(250)
            console.log(
              '  vote',
              p.name,
              its[(i + 2) % its.length].name,
              '→',
              p.chat.slice(-1),
              p.actionbars.slice(-1),
            )
          }
        }
    }
    if (a.chat.some((c) => /한 판 더/.test(c))) {
      if (!ended) ended = Date.now()
      else if (Date.now() - ended > 4000) break
    }
  }
  snap('end', a)
  console.log(a.chat.slice(-22).join('\n'))
  for (const p of ps)
    console.log(p.name, p.errors, p.ended, p.setbacks.length, [...new Set(p.titles)].join(' | '))
  process.exit()
})().catch((e) => {
  console.log('FAIL', e.stack)
  process.exit()
})
