// Every way of moving in water; a reset by the server is a fault.
const { join, sleep } = require('../lib')
;(async () => {
  const ps = []
  for (const [i, v] of (process.argv[2] || '1.20.4,1.21.1,1.21.6,1.21.11,26.1').split(',').entries())
    ps.push(await join('Sw' + i, v))
  await sleep(500)
  for (const p of ps) {
    p.cmd('server pvp_lobby')
    await sleep(1500)
    const w = p.window()
    if (w && /규칙/.test(w.title)) {
      await p.bot.clickWindow(11, 0, 0).catch(() => {})
      await sleep(600)
    }
    p.cmd('server pvp_underwater')
  }
  await sleep(3000)
  const steps = [
    ['idle', {}, 0],
    ['forward', { forward: true }, 0],
    ['jump up', { jump: true }, 0],
    ['forward+jump', { forward: true, jump: true }, 0],
    ['sneak down', { sneak: true }, 0],
    ['strafe', { left: true }, 0],
    ['sprint swim level', { forward: true, sprint: true }, 0],
    ['swim down', { forward: true, sprint: true }, -0.8],
    ['swim up', { forward: true, sprint: true }, 0.7],
    ['swim+jump', { forward: true, sprint: true, jump: true }, 0.2],
    ['swim+sneak', { forward: true, sprint: true, sneak: true }, 0],
    ['idle', {}, 0],
    ['back', { back: true }, 0],
    ['swim turn', { forward: true, sprint: true }, -0.3, true],
  ]
  await Promise.all(
    ps.map(async (p) => {
      const b = p.bot
      await b.look(Math.PI * 2 * Math.random(), 0, true)
      const out = []
      for (let round = 0; round < 3; round++)
        for (const [n, c, pitch, turn] of steps) {
          const k = p.setbacks.length
          const q = b.entity.position.clone()
          b.clearControlStates()
          for (const x in c) b.setControlState(x, true)
          await b.look(b.entity.yaw + Math.random() * 2 - 1, pitch, true)
          const e = Date.now() + 2500
          while (Date.now() < e) {
            if (turn) await b.look(b.entity.yaw + 0.1, pitch, true)
            await sleep(50)
          }
          const d = b.entity.position.minus(q)
          const s = p.setbacks.length - k
          out.push(
            n +
              (s ? ' !!' + s : '') +
              ' ' +
              [d.x, d.y, d.z].map((v) => v.toFixed(1)).join('/') +
              (b._swim ? ' S' : '') +
              (b.entity.isInWater ? '' : ' dry'),
          )
        }
      b.clearControlStates()
      console.log(p.version, 'setbacks', p.setbacks.length, '\n   ', out.join('\n    '))
    }),
  )
  process.exit()
})().catch((e) => {
  console.log('FAIL', e.stack)
  process.exit()
})
