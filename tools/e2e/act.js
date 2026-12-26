// things a player does: bridging, fighting, travelling
const { sleep, Vec3 } = require('./lib')
const solid = (b, p) => {
  const x = b.blockAt(p)
  return x && x.boundingBox === 'block'
}
async function hold(p, re) {
  const it =
    p.bot.inventory.items().find((i) => re.test(i.name) && i.slot >= 36) ||
    p.bot.inventory.items().find((i) => re.test(i.name))
  if (!it) return false
  if (it.slot >= 36) {
    if (p.bot.quickBarSlot !== it.slot - 36) p.bot.setQuickBarSlot(it.slot - 36)
  } else await p.bot.equip(it, 'hand')
  return true
}
// one step of travel to (x,z): walks on ground, bridges backwards over gaps with blocks matching `re`
async function travel(p, x, z, { re = /terracotta|wool/, ms = 60000, stop = () => false, drop = 0 } = {}) {
  const b = p.bot
  const end = Date.now() + ms
  let placed = 0,
    fails = 0,
    last = null,
    stuck = 0
  while (Date.now() < end && !p.ended && !stop()) {
    const q = b.entity.position
    const dx = x - q.x,
      dz = z - q.z
    const d = Math.hypot(dx, dz)
    if (d < 0.6) break
    // along the longer axis first keeps bridges straight
    const ax = Math.abs(dx) > Math.abs(dz) || Math.abs(dz) < 0.3 ? [Math.sign(dx), 0] : [0, Math.sign(dz)]
    const fx = q.x + ax[0] * 0.7,
      fz = q.z + ax[1] * 0.7
    const feet = Math.floor(q.y + 0.01)
    const ahead = new Vec3(Math.floor(fx), feet - 1, Math.floor(fz))
    let ok = solid(b, ahead) || solid(b, ahead.offset(0, -1, 0)) || solid(b, ahead.offset(0, 1, 0))
    if (!ok && drop) for (let k = 2; k <= drop && !ok; k++) ok = solid(b, ahead.offset(0, -k, 0))
    const cx = ax[0] ? q.x + ax[0] * 3 : Math.floor(q.x) + 0.5,
      cz = ax[1] ? q.z + ax[1] * 3 : Math.floor(q.z) + 0.5
    if (ok || !b.entity.onGround) {
      await b.lookAt(new Vec3(cx, q.y + 1.6, cz), true)
      const wall = solid(b, ahead.offset(0, 1, 0))
      const wall2 = solid(b, ahead.offset(0, 2, 0))
      if (last && q.distanceTo(last) < 0.02) stuck++
      else stuck = 0
      last = q.clone()
      if ((wall && wall2) || stuck > 12) {
        if (stuck > 4) {
          for (const t of [ahead.offset(0, 2, 0), ahead.offset(0, 1, 0)])
            if (solid(b, t)) {
              b.clearControlStates()
              await b.dig(b.blockAt(t), true).catch((e) => {
                fails++
              })
            }
          stuck = 0
          if (fails > 3) return { placed, why: 'wall ' + ahead }
        }
      }
      b.setControlState('back', false)
      b.setControlState('sneak', false)
      b.setControlState('forward', true)
      b.setControlState('sprint', ok)
      b.setControlState('jump', wall && !wall2)
      await sleep(50)
      continue
    }
    // gap: sneak backwards and place on the block we stand on
    b.setControlState('forward', false)
    b.setControlState('sprint', false)
    b.setControlState('jump', false)
    if (!(await hold(p, re))) {
      b.clearControlStates()
      return { placed, why: 'no blocks' }
    }
    const yaw = Math.atan2(ax[0], ax[1])
    await b.look(yaw, -1.3, true)
    b.setControlState('sneak', true)
    const under = new Vec3(Math.floor(q.x), feet - 1, Math.floor(q.z))
    const base = solid(b, under) ? under : under.offset(-ax[0], 0, -ax[1])
    const edge = ax[0]
      ? ax[0] > 0
        ? q.x - (base.x + 1)
        : base.x - q.x
      : ax[1] > 0
        ? q.z - (base.z + 1)
        : base.z - q.z
    if (edge < 0.02) {
      b.setControlState('back', true)
      await sleep(50)
      continue
    }
    b.setControlState('back', false)
    const r = await b
      ._placeBlockWithOptions(b.blockAt(base), new Vec3(ax[0], 0, ax[1]), {
        swingArm: 'right',
        forceLook: true,
      })
      .then(
        () => true,
        (e) => e.message,
      )
    if (r === true) {
      placed++
      fails = 0
    } else if (++fails > 5) {
      b.clearControlStates()
      return { placed, why: r }
    }
    await b.look(yaw, -1.3, true)
  }
  b.clearControlStates()
  const q = b.entity.position
  return { placed, at: q.floored(), d: Math.hypot(q.x - x, q.z - z) }
}
async function fight(p, name, { ms = 20000, stop = () => false, re = /sword|axe/ } = {}) {
  const b = p.bot
  await hold(p, re)
  const e = Date.now() + ms
  let hits = 0
  while (Date.now() < e && !stop() && !p.ended) {
    const t = b.players[name]?.entity
    if (!t) {
      await sleep(100)
      continue
    }
    const q = b.entity.position,
      d = q.distanceTo(t.position)
    await b.lookAt(t.position.offset(0, 1.4, 0), true)
    b.setControlState('forward', d > 2)
    b.setControlState('sprint', d > 2.5)
    if (d < 2.9) {
      p.click(t.id, true)
      hits++
      await sleep(620)
    } else await sleep(50)
  }
  b.clearControlStates()
  return hits
}
module.exports = { solid, hold, travel, fight }
