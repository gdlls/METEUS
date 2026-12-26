// TNT Run until one player is left. tnt.js versions
const { join, sleep, plain, colored, Vec3 } = require('../lib')
const { snap, watch } = require('../hud')
;(async () => {
  const vs = (process.argv[2] || '1.20.4,1.21.4,1.21.11,26.1').split(',')
  const ps = []
  for (const [i, v] of vs.entries()) ps.push(await join('Tnt' + i + '_' + v.replace(/\./g, ''), v))
  await sleep(1000)
  for (const p of ps) {
    p.cmd('server tntrun-lobby')
  }
  await sleep(2000)
  for (const p of ps) {
    await p.goClick('TNT 런')
    await sleep(400)
  }
  const a = ps[0]
  watch(a)
  await sleep(1500)
  snap('waiting', ps[1])
  console.log(
    'inv',
    a.inv().map((i) => i.s + ':' + i.id + ' ' + i.name),
  )
  await a.until(() => a.titles.some((t) => /달려라/.test(t)), 60000, 'start')
  snap('start', ps[1])
  console.log(
    'inv',
    a.inv().map((i) => i.s + ':' + i.id + ' ' + i.name),
  )
  const homes = ps.map((p) => p.bot.entity.position.clone())
  if (process.env.TRACE) ps.slice(1).forEach((p) => require('../trace')(p))
  const sbs = ps.map((p) => p.setbacks.length)
  let done = false
  const run = async (p, i) => {
    let yaw = i * 1.6
    while (!done && !p.ended && p.bot.game.gameMode !== 'spectator' && !p.out) {
      const b = p.bot
      const q = b.entity.position
      if (q.distanceTo(homes[i]) > 200) break
      const ahead = b.blockAt(q.offset(-Math.sin(yaw) * 2, -1, -Math.cos(yaw) * 2))
      if (!ahead || ahead.boundingBox !== 'block') yaw += 0.9 + Math.random()
      await b.look(yaw, 0, true)
      b.setControlState('forward', true)
      b.setControlState('sprint', true)
      b.setControlState('jump', i % 2 === 0 && Math.random() < 0.3)
      if (i === 1 && q.y < homes[i].y - 1 && !p.dj) {
        p.dj = 1
        b.setQuickBarSlot(0)
        b.activateItem()
      }
      await sleep(60)
      if (p.titles.some((t) => /탈락|승리/.test(t))) p.out = 1
    }
    p.bot.clearControlStates()
    console.log(
      p.name,
      'done at',
      p.bot.entity.position.floored(),
      p.bot.game.gameMode,
      'y start',
      homes[i].y,
    )
  }
  run(ps[3], 3)
  run(ps[1], 1)
  run(ps[2], 2)
  await sleep(3000)
  snap('playing', ps[1])
  await a
    .until(() => a.chat.some((c) => /승리|끝났/.test(c)), 240000, 'end')
    .catch((e) => console.log(e.message))
  done = true
  await sleep(1500)
  snap('end', ps[1])
  console.log(
    'inv end',
    a.inv().map((i) => i.s + ':' + i.id + ' ' + i.name),
  )
  await sleep(6500)
  snap('after', ps[1])
  for (const [i, p] of ps.entries())
    console.log(
      p.name,
      'setbacks',
      p.setbacks.length - sbs[i],
      p.setbacks
        .slice(sbs[i])
        .map((s) => [s.x, s.y, s.z].map((x) => x.toFixed(1)).join('/'))
        .join(' '),
      'errors',
      p.errors,
      'titles',
      p.titles.slice(2).join(' | '),
      'ab',
      p.actionbars.slice(-3),
    )
  console.log('--chat', ps[0].name + '\n' + a.chat.slice(1).join('\n'))
  process.exit()
})().catch((e) => {
  console.log('FAIL', e.stack)
  process.exit()
})
