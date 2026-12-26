// The Bridge 1v1: kit and team menus, bridging, goals until one side has won. bridge.js versionA,versionB
const ARENAS = require('path').join(process.env.CONTENT || __dirname + '/../../../content', 'bridge/arenas/')
const { join, sleep, plain, Vec3 } = require('../lib')
const { snap } = require('../hud')
const { travel, fight, hold } = require('../act')
const fs = require('fs')
const { go } = require('../path')
;(async () => {
  const vs = (process.argv[2] || '1.20.4,26.1').split(',')
  const ps = []
  for (const [i, v] of vs.entries()) ps.push(await join('Br' + i + '_' + v.replace(/\./g, ''), v))
  await sleep(800)
  for (const p of ps) p.cmd('server bridge-lobby')
  await sleep(2000)
  const mode = vs.length > 4 ? '4v4' : vs.length > 2 ? '2v2' : '1v1'
  for (const p of ps) {
    await p.goClick(mode)
    await sleep(500)
  }
  const [a, z] = ps
  await sleep(1500)
  snap('waiting', a)
  const map = a
    .sidebar()
    .find((l) => /맵:/.test(l))
    .slice(3)
    .trim()
  console.log(
    a
      .inv()
      .map((i) => i.s + ':' + i.id + ' ' + i.name)
      .join(', '),
  )
  for (const s of a.inv().filter((i) => i.name && /키트|팀/.test(i.name))) {
    const w = await a.open(() => a.use(s.s - 36)).catch((e) => console.log(e.message))
    if (w) {
      console.log(
        'MENU',
        w.title,
        w.items
          .map((i) => i.id + ' ' + i.name + (i.lore.length ? ' / ' + i.lore.join(' / ') : ''))
          .join(' ; '),
      )
      a.bot.closeWindow(a.bot.currentWindow)
      await sleep(300)
    }
  }
  await a.until(() => a.bot.game.gameMode === 'survival', 90000, 'start')
  await sleep(1000)
  snap('cage', a)
  console.log(
    a
      .inv()
      .map((i) => i.s + ':' + i.id + 'x' + i.n + ' ' + (i.name || ''))
      .join(', '),
  )
  const def = fs
    .readdirSync(ARENAS)
    .map((f) => JSON.parse(fs.readFileSync(ARENAS + f)))
    .find((d) => map.startsWith(d.name) || d.name === map)
  console.log(
    'map',
    map,
    def?.id,
    def.bases.map((b) => [b.color, b.portal, b.respawn]),
  )
  if (process.env.TRACE) ps.forEach((p) => require('../trace')(p))
  await a.until(() => a.chat.some((c) => /점수를 얻으세요/.test(c)), 20000, 'open')
  await sleep(1200)
  snap('play', a)
  const mine = (p) =>
    def.bases
      .map((b) => ({
        b,
        d: Math.hypot(b.respawn.x - p.bot.entity.position.x, b.respawn.z - p.bot.entity.position.z),
      }))
      .sort((x, y) => x.d - y.d)
  const over = () => a.chat.some((c) => /^승리|무승부|한 판 더/.test(c))
  const sb0 = ps.map((p) => p.setbacks.length)
  // 1: they meet in the middle and fight
  const goal = mine(a)[1].b
  const portal = (b) => [
    (b.portal[0][0] + b.portal[1][0]) / 2 + 0.5,
    (b.portal[0][2] + b.portal[1][2]) / 2 + 0.5,
  ]
  console.log(
    'eat/bow',
    await (async () => {
      const o = {}
      if (await hold(z, /^bow$/)) {
        await z.bot.lookAt(a.bot.entity.position.offset(0, 8, 0), true)
        z.bot.activateItem()
        await sleep(1100)
        z.bot.deactivateItem()
        await sleep(400)
        o.ab = z.actionbars.slice(-2)
        o.arrows = z
          .inv()
          .filter((i) => /arrow/.test(i.id))
          .map((i) => i.n)
      }
      return o
    })(),
  )
  const mid = [def.middle.x, def.middle.z]
  const r = await Promise.all(
    [a, z].map((p) =>
      go(p, [Math.floor(mid[0]), def.middle.y, Math.floor(mid[1])], { maxDrop: 14, bridge: 4, near: 1 }),
    ),
  )
  console.log('mid', r, a.bot.entity.position.floored(), z.bot.entity.position.floored())
  const k = a.chat.length
  const hits = await fight(a, z.name, { ms: 20000, stop: () => a.chat.slice(k).some((c) => /처치/.test(c)) })
  await sleep(400)
  console.log('hits', hits, a.chat.slice(k))
  snap('after kill', a)
  snap('victim', z)
  for (let g = 0; g < 6 && !over(); g++) {
    const n = a.chat.length
    await sleep(500)
    const [x, zz] = portal(goal)
    const r = await go(a, [Math.floor(x), goal.portal[0][1], Math.floor(zz)], {
      maxDrop: 20,
      bridge: 4,
      sprint: true,
      ms: 80000,
      near: 1,
      stop: () => over() || a.chat.slice(n).some((c) => /뛰어들었습니다/.test(c)),
    })
    await sleep(700)
    console.log(
      'run',
      g,
      r,
      a.chat.slice(n).filter((c) => !/초 후/.test(c)),
    )
    snap('score', a)
    await a
      .until(() => over() || (a.titles.length && !/라운드 리셋/.test(a.titles.at(-1))), 15000, 'reset')
      .catch(() => {})
    await sleep(6500)
  }
  await sleep(1500)
  snap('end', a)
  console.log(
    a
      .inv()
      .map((i) => i.s + ':' + i.id + ' ' + (i.name || ''))
      .join(', '),
  )
  await sleep(9000)
  snap('after', a)
  for (const [i, p] of ps.entries())
    console.log(
      p.name,
      'setbacks',
      p.setbacks.length - sb0[i],
      'errors',
      p.errors,
      'titles',
      [...new Set(p.titles)].join(' | '),
      'ab',
      [...new Set(p.actionbars)].slice(-6),
    )
  console.log('--chat\n' + a.chat.slice(1).join('\n'))
  process.exit()
})().catch((e) => {
  console.log('FAIL', e.stack)
  process.exit()
})
