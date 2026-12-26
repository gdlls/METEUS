// random walk; node rand.js versions seconds [commands]
const { join, sleep, Vec3 } = require('../lib')
async function run(v, secs, cmds, seed) {
  let s = seed * 7919 + 1
  const rnd = () => (s = (s * 48271) % 2147483647) / 2147483647
  const p = await join('Rn' + v.replace(/\./g, '') + '_' + seed, v)
  const b = p.bot
  await sleep(1200)
  for (const c of (cmds || '').split(';').filter(Boolean)) {
    p.cmd(c)
    await sleep(1500)
  }

  if (process.env.BLOCK) {
    const re = new RegExp(process.env.BLOCK)
    const f = b.findBlocks({ matching: (x) => re.test(x.name), maxDistance: 90, count: 400 })
    if (!f.length) {
      console.log(v, 'no block')
      p.leave()
      return
    }
    const t = f[Math.floor(rnd() * f.length)]
    console.log(v, 'at', b.blockAt(t).name, t, 'of', f.length)
    p.cmd('gamemode creative')
    await sleep(300)
    p.c.write('abilities', { flags: 2, flyingSpeed: 0.05, walkingSpeed: 0.1 })
    await b.creative.flyTo(b.entity.position.offset(0, Math.max(0, t.y + 12 - b.entity.position.y), 0))
    await b.creative.flyTo(new Vec3(t.x + 0.5, b.entity.position.y, t.z + 0.5))
    await b.creative.flyTo(new Vec3(t.x + 0.5, t.y + 1.2, t.z + 0.5))
    b.creative.stopFlying()
    p.cmd('gamemode survival')
    await sleep(500)
  }
  if (process.env.TRACE) require('../trace')(p)
  const home = b.entity.position.clone()
  const sb = p.setbacks.length
  const e = Date.now() + secs * 1000
  let dist = 0,
    last = home
  while (Date.now() < e && !p.ended) {
    const q = b.entity.position
    dist += q.distanceTo(last)
    last = q.clone()
    const far = Math.hypot(q.x - home.x, q.z - home.z) > 18
    const yaw = far ? Math.atan2(q.x - home.x, q.z - home.z) + rnd() * 0.5 : rnd() * 6.28
    await b.look(yaw, rnd() * 1.4 - 0.7, true)
    for (const k of ['forward', 'back', 'left', 'right'])
      b.setControlState(k, k === 'forward' ? rnd() < 0.75 : rnd() < 0.2)
    b.setControlState('jump', rnd() < 0.45)
    b.setControlState('sprint', rnd() < 0.6)
    b.setControlState('sneak', rnd() < 0.12)
    await sleep(100 + rnd() * 900)
  }
  b.clearControlStates()
  console.log(
    `${v} seed ${seed}: ${p.setbacks.length - sb} position packets, dist ${dist.toFixed(0)}, at ${b.entity.position.floored()} ${p.ended || ''}`,
    p.errors,
    p.chat.slice(-2),
  )
  p.leave()
}
;(async () => {
  const vs = process.argv[2].split(',')
  await Promise.all(
    vs.map((v, i) =>
      run(v, +process.argv[3], process.argv[4], i + 1).catch((e) => console.log('FAIL', v, e.message)),
    ),
  )
  process.exit()
})()
