// A SkyWars match with looting, kills, ghosts and the player finder. sky.js versions [mode]
const { join, sleep, plain, Vec3 } = require('../lib')
const { snap } = require('../hud')
const { fight, hold } = require('../act')
const { go, find } = require('../path')
const items = (p) =>
  p
    .inv()
    .map((i) => i.s + ':' + i.id + (i.n > 1 ? 'x' + i.n : '') + (i.name ? ' ' + i.name : ''))
    .join(', ')
;(async () => {
  const vs = (process.argv[2] || '1.20.4,1.21.1,1.21.8,26.1').split(',')
  const mode = process.argv[3] || '솔로'
  const ps = []
  for (const [i, v] of vs.entries()) ps.push(await join('Sw' + i + '_' + v.replace(/\./g, ''), v))
  await sleep(800)
  for (const p of ps) p.cmd('server skywars-lobby')
  await sleep(2200)
  for (const p of ps) {
    await p.goClick(mode)
    await sleep(300)
  }
  await sleep(1500)
  const a = ps[0]
  snap('waiting', a)
  console.log(items(a))
  const sb = ps.map((p) => p.setbacks.length)
  for (const s of a.inv().filter((i) => i.name && !/나가/.test(i.name) && i.s >= 36)) {
    const w = await a.open(() => a.use(s.s - 36), 2500).catch((e) => console.log(s.name, e.message))
    if (w) {
      console.log('MENU', w.title)
      for (const i of w.items)
        if (i.name?.trim()) console.log('    ', i.s, i.id, i.name, '/', i.lore.join(' / '))
      const pick = w.items.find((i) => i.name?.trim() && !/닫기|뒤로/.test(i.name))
      const c = a.chat.length
      await a.bot.clickWindow(pick.s, 0, 0).catch(() => {})
      await sleep(500)
      const w2 = a.window()
      console.log(
        '  click',
        pick.name,
        '->',
        w2
          ? w2.title +
              ': ' +
              w2.items
                .filter((i) => i.name?.trim())
                .map((i) => i.name + (i.lore.length ? '(' + i.lore.join('/') + ')' : ''))
                .join(', ')
                .slice(0, 900)
          : 'closed',
        a.chat.slice(c),
      )
      if (w2) {
        const k = w2.items.find((i) => i.name?.trim())
        if (k && w2.title !== w.title) {
          await a.bot.clickWindow(k.s, 0, 0).catch(() => {})
          await sleep(400)
          console.log('  then', a.chat.slice(c))
        }
        if (a.bot.currentWindow) a.bot.closeWindow(a.bot.currentWindow)
      }
      await sleep(300)
    }
  }
  console.log('cage walk')
  a.bot.setControlState('forward', true)
  await sleep(800)
  a.bot.clearControlStates()
  console.log('in cage', a.bot.entity.position)
  await a.until(() => a.bot.game.gameMode === 'survival', 120000, 'start')
  if (process.env.TRACE) ps.forEach((p) => require('../trace')(p))
  await sleep(2500)
  snap('started', a)
  console.log(items(a))
  const loot = async (p) => {
    const b = p.bot
    const chests = b.findBlocks({ matching: (x) => /chest/.test(x.name), maxDistance: 24, count: 12 })
    let got = 0
    for (const c of chests
      .sort((x, y) => x.distanceTo(b.entity.position) - y.distanceTo(b.entity.position))
      .slice(0, 3)) {
      const r = await go(
        p,
        (x, y, z) => Math.hypot(x + 0.5 - c.x - 0.5, y + 1.6 - c.y - 0.5, z + 0.5 - c.z - 0.5) < 3.6,
        { maxDrop: 3, limit: 20000, ms: 15000 },
      )
      if (!r.ok) {
        console.log(p.name, 'chest', c, r.why)
        continue
      }
      const w = await p
        .open(async () => {
          await b.lookAt(c.offset(0.5, 0.5, 0.5), true)
          await b.activateBlock(b.blockAt(c)).catch(() => {})
        }, 3000)
        .catch((e) => console.log(p.name, e.message))
      if (!w) continue
      if (p === a) console.log('chest', c, w.title, w.size, w.items.map((i) => i.id + 'x' + i.n).join(', '))
      for (const i of w.items) {
        await Promise.race([b.clickWindow(i.s, 0, 1).catch(() => {}), sleep(700)])
        got++
        await sleep(60)
      }
      if (b.currentWindow) b.closeWindow(b.currentWindow)
      await sleep(150)
    }
    return got
  }
  console.log('loot', await Promise.all(ps.map(loot)))
  console.log(items(a))
  for (const p of ps) {
    for (const [re, d] of [
      [/helmet/, 'head'],
      [/chestplate/, 'torso'],
      [/leggings/, 'legs'],
      [/boots/, 'feet'],
    ]) {
      const it = p.bot.inventory.items().find((i) => re.test(i.name))
      if (it) await p.bot.equip(it, d).catch((e) => console.log('equip', p.name, e.message))
    }
  }
  snap('looted', a)
  console.log(items(a))
  // the others jump into the void one after another; the last falls to a hit
  for (const p of ps.slice(2)) {
    const q = p.bot.entity.position
    p.bot.setControlState('forward', true)
    p.bot.setControlState('sprint', true)
    p.bot.setControlState('jump', true)
    await p
      .until(() => p.bot.entity.position.y < q.y - 15 || /관전/.test(p.chat.join()), 15000, 'fall')
      .catch((e) => console.log(e.message))
    p.bot.clearControlStates()
    await sleep(1500)
  }
  await sleep(3000)
  snap('two gone', a)
  snap('ghost', ps[2])
  console.log('ghost items', items(ps[2]), ps[2].bot.game.gameMode)
  if (ps[2]) {
    const g = ps[2]
    const w = await g.open(() => g.use(0), 3000).catch((e) => console.log(e.message))
    if (w)
      console.log(
        'MENU',
        w.title,
        w.items.map((i) => i.id + ' ' + i.name + ' ' + i.lore.join('/')),
      )
  }
  const z = ps[1]
  const r = await go(
    a,
    (x, y, zz) => {
      const q = z.bot.entity.position
      return Math.hypot(x + 0.5 - q.x, zz + 0.5 - q.z) < 3 && Math.abs(y - q.y) < 2
    },
    { maxDrop: 3, bridge: 3, ms: 100000, re: /planks|stone|wool|dirt|log|brick/, limit: 90000 },
  )
  console.log('to enemy', r)
  const k = a.chat.length
  const h = await fight(a, z.name, {
    ms: r.ok ? 25000 : 1000,
    stop: () => a.titles.some((t) => /승리/.test(t)),
    re: /sword|axe/,
  })
  console.log('hits', h, a.chat.slice(k), 'enemy hp', z.bot.health)
  if (!a.titles.some((t) => /승리/.test(t))) {
    z.bot.setControlState('forward', true)
    z.bot.setControlState('jump', true)
    z.bot.setControlState('sprint', true)
    await a
      .until(() => a.titles.some((t) => /승리/.test(t)), 40000, 'win')
      .catch((e) => console.log(e.message))
  }
  await sleep(1500)
  snap('end', a)
  await sleep(12000)
  snap('after', a)
  for (const [i, p] of ps.entries())
    console.log(
      p.name,
      'setbacks',
      p.setbacks.length - sb[i],
      p.setbacks
        .slice(sb[i])
        .map((s) => [s.x, s.y, s.z].map((x) => x.toFixed(1)).join('/'))
        .join(' '),
      'errors',
      p.errors,
      'titles',
      [...new Set(p.titles)].join(' | '),
      'ab',
      [...new Set(p.actionbars)].slice(0, 8),
    )
  console.log('--chat\n' + a.chat.slice(1).join('\n'))
  process.exit()
})().catch((e) => {
  console.log('FAIL', e.stack)
  process.exit()
})
