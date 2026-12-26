// A whole 1v1 BedWars match. bed.js versionA,versionB
const { join, sleep, plain, Vec3, typeName } = require('../lib')
const { snap } = require('../hud')
const { fight, hold } = require('../act')
const { go } = require('../path')
const fs = require('fs')
const items = (p) =>
  p
    .inv()
    .map((i) => i.s + ':' + i.id + (i.n > 1 ? 'x' + i.n : '') + (i.name ? ' ' + i.name : ''))
    .join(', ')
const menu = (w, t = 'MENU') => {
  console.log(t, w.title, w.size)
  for (const i of w.items)
    if (i.name?.trim())
      console.log(
        '    ',
        i.s,
        i.id + (i.n > 1 ? 'x' + i.n : ''),
        i.name,
        i.lore.length ? '/ ' + i.lore.join(' / ') : '',
      )
}
;(async () => {
  const vs = (process.argv[2] || '1.20.4,1.21.11').split(',')
  const ps = []
  for (const [i, v] of vs.entries()) ps.push(await join('Bw' + i + '_' + v.replace(/\./g, ''), v))
  await sleep(800)
  const [a, z] = ps
  for (const p of ps) p.cmd('server bwlobby')
  await sleep(2200)
  for (const p of ps) {
    const d = await p.goClick('1v1')
    await sleep(700)
    const w = p.window()
    const m = w.items.find((i) => /Lighthouse/i.test(i.name))
    await p.bot.clickWindow(m.s, 0, 0).catch(() => {})
    await sleep(1500)
  }
  snap('waiting', a)
  console.log(items(a))
  for (const i of a.inv().filter((i) => i.s >= 36 && !/나가/.test(i.name))) {
    const w = await a.open(() => a.use(i.s - 36), 2500).catch((e) => console.log(i.name, e.message))
    if (w) {
      menu(w)
      a.bot.closeWindow(a.bot.currentWindow)
    }
    await sleep(300)
  }
  await a.until(() => a.bot.game.gameMode === 'survival', 90000, 'start')
  if (process.env.TRACE) ps.forEach((p) => require('../trace')(p))
  await sleep(1500)
  snap('start', a)
  console.log(items(a))
  const T = {
    red: {
      spawn: [-84.4, 65, 26.4],
      bed: [-73, 66, 26],
      shop: [-85.17, 65, 20.33],
      up: [-85.02, 65, 31.7],
      gen: [-87.5, 65, 26.4],
    },
    blue: {
      spawn: [-22.5, 65, 88.3],
      bed: [-23, 66, 75],
      shop: [-28.7, 65, 88.96],
      up: [-17.3, 65, 88.96],
      gen: [-22.5, 65, 91.7],
    },
  }
  const my = (p) =>
    Object.values(T).sort(
      (x, y) =>
        Math.hypot(x.spawn[0] - p.bot.entity.position.x, x.spawn[2] - p.bot.entity.position.z) -
        Math.hypot(y.spawn[0] - p.bot.entity.position.x, y.spawn[2] - p.bot.entity.position.z),
    )
  const [A, B] = my(a)
  const sb = ps.map((p) => p.setbacks.length)
  for (const e of Object.values(a.ents))
    if (
      e.type !== undefined &&
      typeName(a.version, e.type) === 'text_display' &&
      Math.hypot(e.x - A.spawn[0], e.z - A.spawn[2]) < 20
    )
      console.log('  holo', e.x.toFixed(1), e.y.toFixed(2), e.z.toFixed(1), JSON.stringify(plain(e.meta[23])))
  await Promise.all(
    ps.map(async (p) => {
      const m = my(p)[0]
      await go(p, m.gen.map(Math.floor), { near: 0 })
    }),
  )
  await sleep(30000)
  console.log('after 30s at the forge', items(a), '|', items(z))
  const clickNpc = async (p, at) => {
    const gr = await go(p, [Math.floor(at[0]), 65, Math.floor(at[2])], { near: 2 })
    if (!gr.ok) console.log('npc walk', gr, p.bot.entity.position)
    console.log('stand', p.bot.entity.position.toString())
    const n = Object.values(p.ents)
      .filter((o) => o.type !== undefined && /mannequin|^player$|villager/.test(typeName(p.version, o.type)))
      .sort((x, y) => Math.hypot(x.x - at[0], x.z - at[2]) - Math.hypot(y.x - at[0], y.z - at[2]))[0]
    await p.bot.lookAt(new Vec3(n.x, n.y + 1.4, n.z), true)
    console.log('npc', n.id, n.x, n.z, typeName(p.version, n.type))
    return p.open(() => p.click(n.id), 4000)
  }
  let w = await clickNpc(a, A.shop)
  menu(w, 'SHOP')
  const cats = w.items.filter((i) => i.s < 9)
  for (const c of cats.slice(1)) {
    await a.bot.clickWindow(c.s, 0, 0).catch(() => {})
    await sleep(300)
    menu(a.window(), 'CAT ' + c.name)
  }
  const buy = async (p, cat, re, n = 1) => {
    const w = p.window()
    const c = w.items.find((i) => i.s < 9 && cat.test(i.name))
    await Promise.race([p.bot.clickWindow(c.s, 0, 0).catch(() => {}), sleep(400)])
    await sleep(250)
    for (let k = 0; k < n; k++) {
      const it = p.window().items.find((i) => i.s > 17 && re.test(i.name))
      if (!it) {
        console.log('no item', re)
        return
      }
      const l = p.chat.length
      await Promise.race([p.bot.clickWindow(it.s, 0, 0).catch(() => {}), sleep(300)])
      await sleep(250)
      if (k === 0) console.log(p.name, 'buy', it.name, p.chat.slice(l))
    }
  }
  await buy(a, /블록/, /양털/, 2)
  await buy(a, /근접|무기/, /돌 검/, 1)
  console.log(items(a))
  a.bot.closeWindow(a.bot.currentWindow)
  w = await clickNpc(a, A.up)
  menu(w, 'UPGRADES')
  a.bot.closeWindow(a.bot.currentWindow)
  // both keep collecting; then a goes for the bed
  await go(a, A.gen.map(Math.floor))
  await sleep(60000)
  w = await clickNpc(a, A.shop)
  await buy(a, /블록/, /양털/, 6)
  console.log(items(a))
  a.bot.closeWindow(a.bot.currentWindow)
  snap('ready', a)
  const refused = []
  const bed = B.bed
  const r = await go(
    a,
    (x, y, zz) => Math.hypot(x + 0.5 - bed[0] - 0.5, y + 1.6 - bed[1] - 0.3, zz + 0.5 - bed[2] - 0.5) < 3.3,
    { maxDrop: 2, bridge: 2, ms: 240000, re: /wool/, refused, limit: 200000 },
  )
  console.log('to bed', r, refused, a.bot.entity.position.floored())
  const b0 = a.bot.findBlock({ matching: (x) => /_bed$/.test(x.name), maxDistance: 6 })
  const n = a.chat.length
  console.log('bed', b0?.name, b0?.position)
  if (b0) {
    for (let k = 0; k < 4; k++) {
      const t = a.bot.findBlock({ matching: (x) => /_bed$/.test(x.name), maxDistance: 5 })
      if (!t) break
      const c = a.bot.blockAtCursor(5)
      if (c && !/_bed$/.test(c.name) && k < 3) await a.bot.lookAt(t.position.offset(0.5, 0.3, 0.5), true)
      await a.bot.dig(t, true).catch((e) => console.log('dig', e.message))
      await sleep(500)
    }
  }
  console.log(a.chat.slice(n), 'victim', z.chat.slice(-6), z.titles.slice(-3))
  snap('bed gone', z)
  // the victim quits and comes back? bed gone: no way back. first test: fight
  const k = a.chat.length
  const g = await go(
    a,
    (x, y, zz) => {
      const q = z.bot.entity.position
      return Math.hypot(x + 0.5 - q.x, zz + 0.5 - q.z) < 2.5
    },
    { maxDrop: 3, bridge: 2, re: /wool/, ms: 60000 },
  )
  console.log('to player', g.ok, g.why)
  await fight(a, z.name, { ms: 30000, stop: () => a.titles.some((t) => /승리/.test(t)), re: /sword/ })
  await sleep(1500)
  console.log(a.chat.slice(k))
  snap('end', a)
  snap('end loser', z)
  console.log(items(a))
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
      [...new Set(p.actionbars)].slice(0, 12),
    )
  console.log('--chat\n' + a.chat.slice(1).join('\n'))
  process.exit()
})().catch((e) => {
  console.log('FAIL', e.stack)
  process.exit()
})
