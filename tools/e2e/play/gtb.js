// Build Battle 건축 맞히기: hints, wrong and near guesses, points, the builder's own chat
const { join, sleep, Vec3 } = require('../lib')
const { snap } = require('../hud')
;(async () => {
  const vs = (process.argv[2] || '1.20.4,1.21.11,26.1').split(',')
  const ps = []
  for (const [i, v] of vs.entries()) ps.push(await join('G' + i + '_' + v.replace(/\./g, ''), v))
  await sleep(800)
  const a = ps[0]
  for (const p of ps) p.cmd('server buildbattle-lobby')
  await sleep(2200)
  for (const p of ps) {
    await p.goClick('건축 맞히기')
    await sleep(300)
  }
  const t0 = Date.now()
  const themed = new Set()
  let ended = 0
  while (Date.now() - t0 < 400e3) {
    await sleep(500)
    for (const p of ps) {
      const w = p.window()
      if (w && /주제/.test(w.title))
        await Promise.race([
          p.bot
            .clickWindow(w.items.filter((i) => i.name?.trim())[Math.floor(Math.random() * 3)].s, 0, 0)
            .catch(() => {}),
          sleep(800),
        ])
      const line = p.chat.filter((c) => /당신이 지을 주제/.test(c)).at(-1)
      const th = line && line.match(/주제: (.*?) \(\+/)[1]
      if (th && !themed.has(p.name)) {
        themed.add(p.name)
        console.log('BUILDER', p.name, th)
        const q = p.bot.entity.position.floored()
        const I = require('prismarine-item')(p.bot.registry)
        await Promise.race([
          p.bot.creative.setInventorySlot(36, new I(p.bot.registry.itemsByName.stone.id, 64)).catch(() => {}),
          sleep(1500),
        ])
        p.bot.setQuickBarSlot(0)
        await sleep(300)
        for (let y = 0; y < 3; y++)
          await p.bot
            ._placeBlockWithOptions(p.bot.blockAt(q.offset(1, -1 + y, 0)), new Vec3(0, 1, 0), {
              swingArm: 'right',
              forceLook: true,
            })
            .catch((e) => console.log('place', e.message))
        await sleep(500)
        snap('builder', p)
        p.bot.chat(th)
        await sleep(500)
        console.log(' spoil:', p.chat.slice(-1))
        for (const q2 of ps.filter((x) => x !== p)) {
          const c = q2.chat.length
          q2.bot.chat('무지개')
          await sleep(1200)
          const near = th.length > 2 ? th.slice(0, -1) + '힣' : ''
          if (near) {
            q2.bot.chat(near)
            await sleep(1200)
          }
          if (themed.size === 1 && q2 === ps.at(-1)) {
            await sleep(32000)
            console.log(' hints', q2.actionbars.slice(-3), q2.chat.slice(-4), q2.sidebar())
          }
          q2.bot.chat(th)
          await sleep(1200)
          console.log(' ', q2.name, q2.chat.slice(c), q2.titles.slice(-2))
          snap('guesser', q2)
        }
      }
    }
    if (a.chat.some((c) => /한 판 더/.test(c))) {
      if (!ended) ended = Date.now()
      else if (Date.now() - ended > 1500) break
    }
  }
  console.log(a.chat.slice(-16).join('\n'))
  for (const p of ps) console.log(p.name, p.errors, p.ended, p.setbacks.length)
  process.exit()
})().catch((e) => {
  console.log('FAIL', e.stack)
  process.exit()
})
