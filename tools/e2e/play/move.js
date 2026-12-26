// Moves like a person on the dev server; every position packet that is not expected is a setback.
const { join, sleep, Vec3 } = require('../lib')
async function run(v) {
  const p = await join('Mv' + v.replace(/\./g, ''), v)
  const b = p.bot
  await sleep(1500)
  const res = {}
  if (process.env.TRACE) require('../trace')(p)
  const seg = async (name, f) => {
    const n = p.setbacks.length,
      a = b.entity.position.clone()
    let r
    try {
      r = await f()
    } catch (e) {
      r = 'ERR ' + e.message
    }
    b.clearControlStates()
    await sleep(250)
    const s = p.setbacks.length - n - (typeof r === 'number' ? r : 0)
    res[name] = s
    console.log(
      `${v.padEnd(8)} ${name.padEnd(14)} setbacks ${s} ${typeof r === 'string' ? r : ''} ${a.floored()} -> ${b.entity.position.floored()} ${s ? JSON.stringify(p.setbacks.slice(n).map((s) => [s.x.toFixed(2), s.y.toFixed(2), s.z.toFixed(2)])) : ''}`,
    )
  }
  const ctl = (o) => {
    for (const k in o) b.setControlState(k, o[k])
  }
  const give = async (i, n = 64) => {
    p.cmd(`give ${i} ${n}`)
    await sleep(250)
    const it = b.inventory.items().find((x) => x.name === i)
    if (!it) throw new Error('no ' + i)
    await b.equip(it, 'hand')
    return it
  }
  const walkTo = async (x, z, o = {}, ms = 8000) => {
    const e = Date.now() + ms
    while (Date.now() < e) {
      const q = b.entity.position
      if (Math.hypot(q.x - x, q.z - z) < 0.35) break
      await b.lookAt(new Vec3(x, q.y + 1.6, z), true)
      ctl({ forward: true, ...o })
      await sleep(50)
    }
    ctl({ forward: false })
  }
  await seg('walk', async () => {
    await walkTo(6, -6)
    await walkTo(-5, -5)
    await walkTo(0.5, 0.5)
  })
  await seg('sprint', async () => {
    for (let i = 0; i < 2; i++) {
      await walkTo(6, -6, { sprint: true })
      await walkTo(-5, -5, { sprint: true })
    }
  })
  await seg('sprint+jump', async () => {
    for (let i = 0; i < 4; i++) {
      await walkTo(6, -6, { sprint: true, jump: true })
      await walkTo(-5, -5, { sprint: true, jump: true })
    }
  })
  await seg('sneak', async () => {
    await walkTo(0, -3, { sneak: true, sprint: false, jump: false })
  })
  await seg('strafe', async () => {
    for (const k of ['left', 'right', 'back', 'forward']) {
      ctl({ [k]: true, jump: true, sprint: true })
      await sleep(1200)
      b.clearControlStates()
    }
    await walkTo(0.5, 0.5, { sprint: false, jump: false })
  })
  if (process.env.ONLY) process.exit()
  p.cmd('gamemode survival')
  await sleep(400)
  const base = () => b.entity.position.floored()
  await seg('tower', async () => {
    await give('white_wool')
    await b.look(0, -Math.PI / 2, true)
    let n = 0
    for (let i = 0; i < 8; i++) {
      const y = b.entity.position.floored().y
      const below = b.blockAt(b.entity.position.floored().offset(0, -1, 0))
      ctl({ jump: true })
      await p.until(() => b.entity.position.y > y + 1.05, 3000, 'rise')
      ctl({ jump: false })
      await b
        ._placeBlockWithOptions(below, new Vec3(0, 1, 0), { swingArm: 'right', forceLook: true })
        .then(() => n++)
        .catch((e) => {
          throw e
        })
      await p.until(() => b.entity.onGround, 2000, 'land')
    }
    return 'placed ' + n
  })
  await seg('bridge', async () => {
    let n = 0
    const start = base()
    await walkTo(start.x + 0.5, start.z + 0.5, { sneak: true, sprint: false, jump: false }, 1500)
    await b.look(0, -1.2, true)
    // yaw 0 = -z ; walk backwards (+z), placing on the face of the block behind
    ctl({ sneak: true, back: true })
    for (let i = 0; i < 10; i++) {
      const want = start.offset(0, -1, i)
      await p.until(
        () => {
          const q = b.entity.position
          return q.z > want.z + 1.05 || q.z > want.z + 1.0
        },
        4000,
        'edge',
      )
      ctl({ back: false })
      const yaw = b.entity.yaw
      await b._placeBlockWithOptions(b.blockAt(want), new Vec3(0, 0, 1), {
        swingArm: 'right',
        forceLook: true,
      })
      await b.look(0, -1.2, true)
      ctl({ back: true })
      n++
    }
    ctl({ back: false })
    await sleep(300)
    ctl({ sneak: false })
    return 'placed ' + n + ' at y ' + b.entity.position.y
  })
  await seg('fall', async () => {
    ctl({ left: true })
    await sleep(700)
    ctl({ left: false })
    await p.until(() => b.entity.onGround, 5000, 'land')
  })
  await seg('dig', async () => {
    const wool = b.findBlock({ matching: (x) => x.name === 'white_wool', maxDistance: 4 })
    if (!wool) return 'no wool near'
    const t = Date.now()
    await b.dig(wool, true)
    await sleep(200)
    return `dug in ${Date.now() - t}ms now ${b.blockAt(wool.position).name}`
  })
  await seg('ladder', async () => {
    await give('stone')
    const q = base()
    const wall = q.offset(2, 0, 0)
    await b.lookAt(wall.offset(0.5, 0, 0.5), true)
    for (let y = 0; y < 4; y++) {
      await b._placeBlockWithOptions(b.blockAt(wall.offset(0, y - 1, 0)), new Vec3(0, 1, 0), {
        swingArm: 'right',
        forceLook: true,
      })
    }
    await give('ladder', 16)
    for (let y = 0; y < 4; y++)
      await b._placeBlockWithOptions(b.blockAt(wall.offset(0, y, 0)), new Vec3(-1, 0, 0), {
        swingArm: 'right',
        forceLook: true,
      })
    const y0 = b.entity.position.y
    await b.lookAt(wall.offset(0.5, 2, 0.5), true)
    ctl({ forward: true })
    await sleep(2600)
    const top = b.entity.position.y
    ctl({ forward: false, sneak: false })
    await sleep(300)
    ctl({ back: true })
    await sleep(500)
    ctl({ back: false })
    await p.until(() => b.entity.onGround, 6000, 'land')
    return `climbed ${(top - y0).toFixed(2)}`
  })
  await seg('eat', async () => {
    await give('golden_apple', 3)
    const h = p.counts.entity_effect || 0
    await b.consume()
    return `effects ${(p.counts.entity_effect || 0) - h} left ${b.heldItem?.count}`
  })
  await seg('eat+walk', async () => {
    await give('golden_apple', 3)
    b.activateItem()
    const q = b.entity.position.clone()
    ctl({ forward: true, sprint: true })
    await sleep(1900)
    return 'dist ' + b.entity.position.distanceTo(q).toFixed(1)
  })
  await seg('bow', async () => {
    await give('arrow')
    await give('bow', 1)
    b.activateItem()
    ctl({ right: true })
    await sleep(1300)
    b.deactivateItem()
    await sleep(300)
    const a = Object.values(p.ents).filter(
      (e) => e.type != null && require('minecraft-data')(v).entities[e.type]?.name === 'arrow',
    ).length
    return 'arrows seen ' + a + ' left ' + b.inventory.count(b.registry.itemsByName.arrow.id)
  })
  await seg('pearl', async () => {
    await give('ender_pearl', 4)
    const q = b.entity.position.clone()
    await b.look(0.4, 0.1, true)
    const n = p.setbacks.length
    b.activateItem()
    await p.until(() => p.setbacks.length > n, 4000, 'pearl teleport')
    await sleep(500)
    p.pd = b.entity.position.distanceTo(q)
    console.log('   pearl dist', p.pd.toFixed(1), 'hp', b.health)
    return 1
  })
  await seg('shield/sword', async () => {
    p.cmd('give iron_sword 1')
    await sleep(200)
    for (let i = 0; i < 5; i++) {
      b.swingArm()
      await sleep(150)
    }
  })
  for (const [e, a] of [
    ['speed', 1],
    ['jump_boost', 1],
    ['slow_falling', 0],
    ['levitation', 1],
    ['slowness', 1],
  ])
    await seg('eff ' + e, async () => {
      p.cmd(`effect ${e} 3 ${a}`)
      await sleep(200)
      await walkTo(b.entity.position.x > 0 ? -5 : 6, -6, { sprint: true, jump: true }, 3500)
      ctl({ jump: false, forward: false })
      await sleep(1500)
      await p.until(() => b.entity.onGround, 8000, 'ground')
    })
  await seg('devfireball', async () => {
    await b.look(b.entity.yaw, -Math.PI / 2 + 0.2, true)
    p.cmd('devfireball 1')
    await sleep(2500)
    return 'hp ' + b.health
  })
  console.log(
    v,
    'errors',
    p.errors,
    'chat',
    p.chat.filter((c) => !/로 바꿨/.test(c)),
    'kick',
    p.kicked,
  )
  p.leave()
  return res
}
const { execSync } = require('child_process')
;(async () => {
  for (const v of process.argv[2].split(',')) {
    execSync('./server.sh stop 25612; PROFILE=dev ./server.sh start 25612', { stdio: 'ignore' })
    await run(v).catch((e) => console.log('FAIL', v, e.message))
    await sleep(500)
  }
  process.exit()
})()
