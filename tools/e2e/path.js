// A small A* walker: steps, jumps, drops, and bridges with blocks when told to.
const { sleep, Vec3 } = require('./lib')
function world(b) {
  const m = new Map()
  return (x, y, z) => {
    const k = x + ',' + y + ',' + z
    let v = m.get(k)
    if (v === undefined) {
      const q = b.blockAt(new Vec3(x, y, z), false)
      v = !q
        ? 3
        : /lava|fire|cactus|magma/.test(q.name)
          ? 4
          : q.boundingBox === 'block'
            ? q.shapes?.some((s) => s[4] > 1)
              ? 5
              : 1
            : /water|ladder|vine/.test(q.name)
              ? 2
              : 0
      m.set(k, v)
    }
    return v
  }
}
const free = (v) => v === 0 || v === 2
function find(b, goal, { maxDrop = 3, bridge = 0, limit = 60000, near = 0, avoid = () => false } = {}) {
  const w = world(b)
  const p = b.entity.position
  const s = [Math.floor(p.x), Math.floor(p.y + 0.2), Math.floor(p.z)]
  const G = typeof goal === 'function' ? goal : null
  const h = (x, y, z) => (G ? 0 : Math.abs(x - goal[0]) + Math.abs(z - goal[2]) + Math.abs(y - goal[1]) * 0.6)
  const open = [[h(...s), 0, s, null, 0]]
  const best = new Map([[s.join(), 0]])
  let n = 0
  const push = (o) => {
    let i = open.length
    open.push(o)
    while (i) {
      const j = (i - 1) >> 1
      if (open[j][0] <= o[0]) break
      open[i] = open[j]
      i = j
    }
    open[i] = o
  }
  const pop = () => {
    const r = open[0],
      l = open.pop()
    if (open.length) {
      let i = 0
      for (;;) {
        let c = 2 * i + 1
        if (c >= open.length) break
        if (c + 1 < open.length && open[c + 1][0] < open[c][0]) c++
        if (open[c][0] >= l[0]) break
        open[i] = open[c]
        i = c
      }
      open[i] = l
    }
    return r
  }
  let closest = null
  while (open.length && n++ < limit) {
    const cur = pop()
    const [, g, [x, y, z], , br] = cur
    if (g > best.get(x + ',' + y + ',' + z)) continue
    if (!closest || cur[0] - g < closest[0] - closest[1]) closest = cur
    if (
      G
        ? G(x, y, z)
        : Math.abs(x - goal[0]) <= near && Math.abs(z - goal[2]) <= near && Math.abs(y - goal[1]) <= 1 + near
    ) {
      const out = []
      for (let c = cur; c; c = c[3]) out.push({ p: c[2], b: c[4] })
      return { path: out.reverse(), n }
    }
    const add = (X, Y, Z, c, bb) => {
      if (avoid(X, Y, Z)) return
      const k = X + ',' + Y + ',' + Z
      const G2 = g + c
      if (best.has(k) && best.get(k) <= G2) return
      best.set(k, G2)
      push([G2 + h(X, Y, Z), G2, [X, Y, Z], cur, bb || 0])
    }
    for (const [dx, dz] of [
      [1, 0],
      [-1, 0],
      [0, 1],
      [0, -1],
    ]) {
      const X = x + dx,
        Z = z + dz
      if (free(w(X, y, Z)) && free(w(X, y + 1, Z))) {
        if (w(X, y - 1, Z) === 1 || w(X, y - 1, Z) === 5 || w(X, y, Z) === 2) add(X, y, Z, 1)
        else {
          let d = 1
          while (d <= maxDrop && free(w(X, y - 1 - d, Z))) d++
          if (d <= maxDrop && w(X, y - 1 - d, Z) === 1) add(X, y - d, Z, 1 + d * 0.5)
          if (bridge && w(x, y - 1, z) !== 2) add(X, y, Z, 1 + bridge, 1)
        }
      } else if (w(X, y, Z) === 1 && free(w(X, y + 1, Z)) && free(w(X, y + 2, Z)) && free(w(x, y + 2, z)))
        add(X, y + 1, Z, 1.6)
    }
    if (w(x, y, z) === 2 && free(w(x, y + 1, z))) add(x, y + 1, z, 1.2)
  }
  return { path: null, n, closest: closest && closest[2] }
}
const { hold } = require('./act')
async function go(p, goal, opt = {}) {
  const b = p.bot
  let placed = 0
  for (let tries = 0; tries < (opt.tries || 6); tries++) {
    if (opt.stop?.()) return { ok: false, why: 'stop', placed }
    const r = find(b, goal, opt)
    if (!r.path) return { ok: false, why: 'no path n=' + r.n + ' closest ' + r.closest, placed }
    const e = Date.now() + (opt.ms || 60000)
    let i = 1,
      slow = 0,
      last = b.entity.position.clone(),
      redo = false
    while (i < r.path.length && Date.now() < e) {
      if (opt.stop?.() || p.ended) {
        b.clearControlStates()
        return { ok: false, why: 'stop', placed }
      }
      const { p: c, b: bb } = r.path[i]
      const q = b.entity.position
      const tx = c[0] + 0.5,
        tz = c[2] + 0.5
      const d = Math.hypot(q.x - tx, q.z - tz)
      if (d < 0.35 && Math.abs(q.y - c[1]) < 1.2 && (b.entity.onGround || c[1] < q.y)) {
        i++
        slow = 0
        continue
      }
      if (bb) {
        const under = new Vec3(c[0], c[1] - 1, c[2])
        const u = b.blockAt(under)
        if (u && u.boundingBox !== 'block') {
          const pr = r.path[i - 1].p
          const from = new Vec3(pr[0], pr[1] - 1, pr[2])
          b.clearControlStates()
          await sleep(60)
          if (!(await hold(p, opt.re || /terracotta|wool|planks|stone/)))
            return { ok: false, why: 'no blocks', placed }
          const ex = c[0] - pr[0],
            ez = c[2] - pr[2]
          await b.look(Math.atan2(ex, ez), -1.3, true)
          b.setControlState('sneak', true)
          b.setControlState('back', true)
          const t = Date.now() + 2500
          while (Date.now() < t) {
            const m = b.entity.position
            const over = ex
              ? ex > 0
                ? m.x - (pr[0] + 1)
                : pr[0] - m.x
              : ez > 0
                ? m.z - (pr[2] + 1)
                : pr[2] - m.z
            if (over > 0.02) break
            await sleep(50)
          }
          b.setControlState('back', false)
          const ok = await b
            ._placeBlockWithOptions(b.blockAt(from), new Vec3(ex, 0, ez), {
              swingArm: 'right',
              forceLook: true,
            })
            .then(
              () => true,
              (x) => x.message,
            )
          if (ok !== true) {
            b.clearControlStates()
            opt.refused?.push([c, ok])
            const bad = c.join()
            const av = opt.avoid || (() => false)
            opt = { ...opt, avoid: (X, Y, Z) => X + ',' + Y + ',' + Z === bad || av(X, Y, Z) }
            redo = true
            break
          }
          placed++
          await b.look(Math.atan2(ex, ez), -1.3, true)
          b.setControlState('back', true)
          await sleep(150)
          b.clearControlStates()
          continue
        }
      }
      await b.lookAt(new Vec3(tx, q.y + 1.6, tz), true)
      b.setControlState('sneak', false)
      b.setControlState('forward', true)
      b.setControlState('sprint', !!opt.sprint && !r.path[i + 1]?.b && d > 1)
      b.setControlState('jump', c[1] > q.y + 0.6 && d < 1.6 && b.entity.onGround)
      await sleep(50)
      if (q.distanceTo(last) < 0.02) slow++
      else slow = 0
      last = q.clone()
      if (slow > 25 || q.y < c[1] - 2.5) {
        redo = true
        break
      }
    }
    b.clearControlStates()
    if (!redo) {
      return { ok: i >= r.path.length, placed, len: r.path.length }
    }
    await sleep(300)
  }
  return { ok: false, why: 'tries', placed }
}
module.exports = { find, go }
