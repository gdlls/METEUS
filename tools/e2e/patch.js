// Makes mineflayer move like the vanilla client where its physics is looser.
const fs = require('fs')
const ed = (f, rs) => {
  let s = fs.readFileSync(f + '.orig', { flag: 'a+' }).length
    ? fs.readFileSync(f + '.orig', 'utf8')
    : (fs.copyFileSync(f, f + '.orig'), fs.readFileSync(f, 'utf8'))
  for (const [a, b, all] of rs) {
    if (!s.includes(a)) throw new Error('no ' + a + ' in ' + f)
    s = all ? s.split(a).join(b) : s.replace(a, b)
  }
  fs.writeFileSync(f, s)
}
// Shapes.collide ignores overlaps below 1e-7.
ed(
  'node_modules/prismarine-physics/lib/aabb.js',
  ['X', 'Y', 'Z'].flatMap((a) => [
    [
      `other.max${a} > this.min${a} && other.min${a} < this.max${a}`,
      `other.max${a} - 1e-7 > this.min${a} && other.min${a} + 1e-7 < this.max${a}`,
      true,
    ],
    [`other.max${a} <= this.min${a}`, `other.max${a} - 1e-7 <= this.min${a}`],
    [`other.min${a} >= this.max${a}`, `other.min${a} + 1e-7 >= this.max${a}`],
  ]),
)
// Using an item slows to 20 %; no sprinting while sneaking, using or not going forward.
ed('node_modules/prismarine-physics/index.js', [
  [
    `    if (entity.control.sneak) {
      strafe *= physics.sneakSpeed`,
    `    if (entity.usingItem) { strafe *= 0.2; forward *= 0.2 }
    if (entity.control.sneak) {
      strafe *= physics.sneakSpeed`,
  ],
  [
    `    this.control = control`,
    `    this.control = control
    this.usingItem = bot.usingHeldItem`,
  ],
])
ed('node_modules/mineflayer/lib/plugins/physics.js', [
  [
    `physics.simulatePlayer(new PlayerState(bot, controlState), world).apply(bot)`,
    `const want = controlState.sprint
        const cs = controlState; let hit = false
        if (bot.entity.isCollidedHorizontally && bot._lastPos) { const mx = bot.entity.position.x - bot._lastPos.x; const mz = bot.entity.position.z - bot._lastPos.z; const f = cs.forward - cs.back; const r = cs.right - cs.left; const y = bot.entity.yaw; const ix = -Math.sin(y) * f + Math.cos(y) * r; const iz = -Math.cos(y) * f - Math.sin(y) * r; const q = (ix * ix + iz * iz) * (mx * mx + mz * mz); hit = !(q > 1e-10 && Math.acos(Math.min(1, (ix * mx + iz * mz) / Math.sqrt(q))) < 0.13962634) }
        bot._lastPos = bot.entity.position.clone()
        const may = want && controlState.forward && !controlState.back && !controlState.sneak && !bot.usingHeldItem && !hit
        if (may !== bot._sprinting) { bot._sprinting = may; bot._client.write('entity_action', { entityId: bot.entity.id, actionId: may ? 'start_sprinting' : 'stop_sprinting', jumpBoost: 0 }) }
        const inputs = JSON.stringify(controlState)
        if (inputs !== bot._inputs && bot.registry.version['>=']('1.21.2')) { bot._inputs = inputs; bot._client.write('player_input', { inputs: { forward: controlState.forward, backward: controlState.back, left: controlState.left, right: controlState.right, jump: controlState.jump, shift: controlState.sneak, sprint: want } }) }
        const sim = { ...controlState, sprint: may }
        physics.simulatePlayer(new PlayerState(bot, sim), world).apply(bot)`,
  ],
  [
    `} else if (control === 'sprint') {
      bot._client.write('entity_action', {
        entityId: bot.entity.id,
        actionId: state ? 'start_sprinting' : 'stop_sprinting',
        jumpBoost: 0
      })
    }`,
    `}`,
  ],
])
{
  // Entity.collide as in the modern client instead of the 1.8 axis order
  const f = 'node_modules/prismarine-physics/index.js'
  let s = fs.readFileSync(f, 'utf8')
  const a = s.indexOf('    let playerBB = getPlayerBB(pos)\n    const queryBB')
  const z = s.indexOf('    // Update flags\n    setPositionToBB(playerBB, pos)\n')
  if (a < 0 || z < 0) throw new Error('collide')
  s =
    s.slice(0, a) +
    `    const E = 1e-7
    const bb0 = getPlayerBB(pos)
    const clip = (boxes, bb, vx, vy, vz) => {
      const b = bb.clone(); let ry = vy; let rx = vx; let rz = vz
      const Y = () => { if (Math.abs(ry) < E) { ry = 0; return } for (const o of boxes) ry = o.computeOffsetY(b, ry); if (Math.abs(ry) < E) ry = 0; b.offset(0, ry, 0) }
      const X = () => { if (Math.abs(rx) < E) { rx = 0; return } for (const o of boxes) rx = o.computeOffsetX(b, rx); if (Math.abs(rx) < E) rx = 0; b.offset(rx, 0, 0) }
      const Z = () => { if (Math.abs(rz) < E) { rz = 0; return } for (const o of boxes) rz = o.computeOffsetZ(b, rz); if (Math.abs(rz) < E) rz = 0; b.offset(0, 0, rz) }
      Y(); if (Math.abs(vx) < Math.abs(vz)) { Z(); X() } else { X(); Z() }
      return [rx, ry, rz]
    }
    const h2 = v => v[0] * v[0] + v[2] * v[2]
    const near = (dx, dy, dz) => getSurroundingBBs(world, bb0.clone().extend(dx, dy, dz).expand(0.01, 0.01, 0.01))
    let got = clip(near(dx, dy, dz), bb0, dx, dy, dz)
    const landed = got[1] !== dy && dy < 0
    if (physics.stepHeight > 0 && (landed || entity.onGround) && (got[0] !== dx || got[2] !== dz)) {
      const step = physics.stepHeight
      const boxes = getSurroundingBBs(world, bb0.clone().extend(dx, dy, dz).extend(dx, step, dz).expand(0.01, 0.01, 0.01))
      if (physics.modernStep) {
        const from = landed ? bb0.clone().offset(0, got[1], 0) : bb0
        const reach = from.clone().extend(dx, step, dz); if (!landed) reach.extend(0, -1e-5, 0)
        const heights = new Set(); const skip = Math.fround(got[1])
        for (const o of boxes) if (o.intersects(reach)) for (const y of [o.minY, o.maxY]) { const h = Math.fround(y - from.minY); if (h >= 0 && h !== skip && h <= step) heights.add(h) }
        for (const h of [...heights].sort((p, q) => p - q)) { const t = clip(boxes, from, dx, h, dz); if (h2(t) > h2(got)) { t[1] -= bb0.minY - from.minY; got = t; break } }
      } else {
        let t = clip(boxes, bb0, dx, step, dz)
        const up = clip(boxes, bb0.clone().extend(dx, 0, dz), 0, step, 0)
        if (up[1] < step) { const u = clip(boxes, bb0.clone().offset(...up), dx, 0, dz); u[1] += up[1]; if (h2(u) > h2(t)) t = u }
        if (h2(t) > h2(got)) { const d = clip(boxes, bb0.clone().offset(...t), 0, -t[1] + dy, 0); got = [t[0], t[1] + d[1], t[2]] }
      }
    }
    dx = got[0]; dy = got[1]; dz = got[2]
    pos.x += dx; pos.y += dy; pos.z += dz
    const playerBB = bb0.clone().offset(dx, dy, dz)

` +
    s.slice(z).replace('    setPositionToBB(playerBB, pos)\n', '')
  s = s.replace(
    'playerHalfWidth: 0.3,',
    "playerHalfWidth: Math.fround(0.6) / 2, modernStep: mcData.version['>=']('1.21'),",
  )
  fs.writeFileSync(f, s)
}
// 1.21.9+ sends velocities in blocks per tick already.
ed('node_modules/mineflayer/lib/plugins/entities.js', [
  [
    'const notchVel = new Vec3(packet.velocity.x, packet.velocity.y, packet.velocity.z)',
    "const lp = bot.registry.version['>=']('1.21.9') ? 8000 : 1; const notchVel = new Vec3(packet.velocity.x * lp, packet.velocity.y * lp, packet.velocity.z * lp)",
    true,
  ],
  [
    'conv.fromNotchVelocity(new Vec3(packet.velocity.x, packet.velocity.y, packet.velocity.z))',
    "conv.fromNotchVelocity(new Vec3(packet.velocity.x, packet.velocity.y, packet.velocity.z).scaled(bot.registry.version['>=']('1.21.9') ? 8000 : 1))",
  ],
])
{
  // Water as in 1.13+: fluid height, falling adjustment, sprint drag, swimming along the view, the swimming pose
  const f = 'node_modules/prismarine-physics/index.js'
  let s = fs.readFileSync(f, 'utf8')
  const r = (a, b) => {
    if (!s.includes(a)) throw new Error('no ' + a)
    s = s.replace(a, () => b)
  }
  r(
    `  physics.simulatePlayer = (entity, world) => {
    const vel = entity.vel
    const pos = entity.pos
`,
    `  const wet = b => b && (waterIds.includes(b.type) || waterLike.has(b.type) || b.isWaterlogged)
  physics.isWet = (world, x, y, z) => { const b = world.getBlock(new Vec3(Math.floor(x), Math.floor(y), Math.floor(z))); if (!wet(b)) return false; const up = world.getBlock(b.position.offset(0, 1, 0)); return y < b.position.y + (wet(up) ? 1 : (8 - getRenderedDepth(b)) / 9) }
  const waterHeight = (world, bb) => { let h = 0; let any = false; for (const b of getWaterInBB(world, bb)) { const up = world.getBlock(b.position.offset(0, 1, 0)); const top = b.position.y + (wet(up) ? 1 : (8 - getRenderedDepth(b)) / 9); if (top >= bb.minY) { any = true; h = Math.max(h, top - bb.minY) } } return any ? h : -1 }
  const amount = b => !wet(b) ? 0 : waterIds.includes(b.type) ? (b.metadata >= 8 || b.metadata === 0 ? 8 : 8 - b.metadata) : 8
  const at = (world, p, x, y, z) => world.getBlock(p.offset(x, y, z))
  const SIDES = [[0, -1], [1, 0], [0, 1], [-1, 0]]
  const flowOf = (world, b) => { const own = amount(b) / 9; let d = 0; let e = 0; const p = b.position
    for (const [x, z] of SIDES) { const o = at(world, p, x, 0, z); let f = amount(o) / 9; let g = 0; if (f === 0) { if (!o || o.boundingBox === 'empty') { f = amount(at(world, p, x, -1, z)) / 9; if (f > 0) g = own - (f - 8 / 9) } } else g = own - f; d += x * g; e += z * g }
    let v = [d, 0, e]; const norm = () => { const l = Math.hypot(...v); v = l < 1e-5 ? [0, 0, 0] : v.map(c => c / l) }
    const solid = o => o && !wet(o) && !/ice/.test(o.name) && o.shapes?.length === 1 && o.shapes[0].join() === '0,0,0,1,1,1'
    if (waterIds.includes(b.type) && b.metadata >= 8) for (const [x, z] of SIDES) if (solid(at(world, p, x, 0, z)) || solid(at(world, p, x, 1, z))) { norm(); v[1] -= 6; break }
    norm(); return v }
  const current = (world, bb, vel) => { let h = 0; let n = 0; let v = [0, 0, 0]
    for (let x = Math.floor(bb.minX); x < Math.ceil(bb.maxX); x++) for (let y = Math.floor(bb.minY); y < Math.ceil(bb.maxY); y++) for (let z = Math.floor(bb.minZ); z < Math.ceil(bb.maxZ); z++) { const b = world.getBlock(new Vec3(x, y, z)); if (!wet(b)) continue; const top = y + (wet(at(world, b.position, 0, 1, 0)) ? 1 : amount(b) / 9); if (top < bb.minY) continue; h = Math.max(h, top - bb.minY); let f = flowOf(world, b); if (h < 0.4) f = f.map(c => c * h); v = v.map((c, i) => c + f[i]); n++ }
    if (Math.hypot(...v) > 0) { v = v.map(c => c / n * 0.014); const l = Math.hypot(...v); if (Math.abs(vel.x) < 0.003 && Math.abs(vel.z) < 0.003 && l < 0.0045) v = v.map(c => c / l * 0.0045); vel.x += v[0]; vel.y += v[1]; vel.z += v[2] } }
  physics.simulatePlayer = (entity, world) => {
    const vel = entity.vel
    const pos = entity.pos
    physics.playerHeight = entity.swimPose ? Math.fround(0.6) : Math.fround(1.8)
`,
  )
  r(
    `    entity.isInWater = isInWaterApplyCurrent(world, waterBB, vel)`,
    `    const whole = getPlayerBB(pos).contract(0.001, 0.001, 0.001)
    const depth = waterHeight(world, whole)
    entity.isInWater = depth >= 0
    if (entity.isInWater) current(world, whole, vel)`,
  )
  r(
    `      if (entity.isInWater || entity.isInLava) {
        vel.y += 0.04
      }`,
    `      if ((depth > 0 && !(entity.onGround && depth <= 0.4)) || entity.isInLava) {
        vel.y += Math.fround(0.04)
      }`,
  )
  r(
    `    entity.jumpQueued = false
`,
    `    entity.jumpQueued = false
    if (entity.isInWater && entity.control.sneak) vel.y -= Math.fround(0.04)
    if (entity.swimming) {
      const look = Math.sin(entity.pitch); const e = look < -0.2 ? 0.085 : 0.06
      if (look <= 0 || entity.control.jump || wet(world.getBlock(new Vec3(Math.floor(pos.x), Math.floor(pos.y + 1 - 0.1), Math.floor(pos.z))))) vel.y += (look - vel.y) * e
    }
`,
  )
  r(
    `    if (entity.control.sneak) {
      strafe *= physics.sneakSpeed`,
    `    if (entity.control.sneak && !entity.swimming) {
      strafe *= physics.sneakSpeed`,
  )
  r(
    `      const inertia = entity.isInWater ? physics.waterInertia : physics.lavaInertia
      let horizontalInertia = inertia`,
    `      const falling = vel.y <= 0
      const inertia = entity.isInWater ? physics.waterInertia : physics.lavaInertia
      let horizontalInertia = entity.isInWater && entity.control.sprint ? Math.fround(0.9) : inertia`,
  )
  r(
    `acceleration += (0.7 - acceleration) * strider / 3`,
    `acceleration += (entity.speedAttr - acceleration) * strider / 3`,
  )
  r(
    `      vel.y -= (entity.isInWater ? physics.waterGravity : physics.lavaGravity) * gravityMultiplier
`,
    `      if (entity.isInWater) { const g = physics.gravity * gravityMultiplier; if (!entity.control.sprint) vel.y = falling && Math.abs(vel.y - 0.005) >= 0.003 && Math.abs(vel.y - g / 16) < 0.003 ? -0.003 : vel.y - g / 16 } else vel.y -= physics.lavaGravity * gravityMultiplier
`,
  )
  r(
    `    this.usingItem = bot.usingHeldItem`,
    `    this.usingItem = bot.usingHeldItem
    this.swimming = bot._swim; this.swimPose = bot._swimPose
    { const at = Object.entries(bot.entity.attributes || {}).find(([k]) => /movement.?speed/i.test(k))?.[1]; this.speedAttr = (at?.value ?? 0.1) * (control.sprint ? 1.3 : 1) }`,
  )
  r(
    `      this.depthStrider = getEnchantmentLevel(mcData, 'depth_strider', enchantments)`,
    `      this.depthStrider = getEnchantmentLevel(mcData, 'depth_strider', Array.isArray(enchantments) ? enchantments : (enchantments?.enchantments || []).map(e => ({ id: e.id, lvl: e.level })))`,
  )
  r(`if (boots && boots.nbt) {`, `if (boots && boots.nbt && !boots.components?.length) {`)
  r(
    `      this.depthStrider = 0`,
    `      const en = boots?.components?.find(c => c.type === 'enchantments')?.data.enchantments || []
      this.depthStrider = getEnchantmentLevel(mcData, 'depth_strider', en.map(e => ({ id: e.id, lvl: e.level })))
    }
    { const at = Object.entries(bot.entity.attributes || {}).find(([k]) => /water_movement_efficiency/.test(k))?.[1]; if (at) this.depthStrider = 3 * at.modifiers.reduce((v, m) => v + m.amount, at.value)`,
  )
  r(
    `getWaterInBB(world, pBB).length === 0`,
    `(() => { const freeBB = pBB.clone().contract(1e-9, 1e-9, 1e-9); for (let x = Math.floor(freeBB.minX); x < Math.ceil(freeBB.maxX); x++) for (let y = Math.floor(freeBB.minY); y < Math.ceil(freeBB.maxY); y++) for (let z = Math.floor(freeBB.minZ); z < Math.ceil(freeBB.maxZ); z++) { const b = world.getBlock(new Vec3(x, y, z)); if (b && (waterIds.includes(b.type) || waterLike.has(b.type) || b.isWaterlogged)) return false } return true })()`,
  )
  fs.writeFileSync(f, s)
  const g = 'node_modules/mineflayer/lib/plugins/physics.js'
  s = fs.readFileSync(g, 'utf8')
  r(
    `        const may = want && controlState.forward && !controlState.back && !controlState.sneak && !bot.usingHeldItem && !hit
`,
    `        const inW = bot.entity.isInWater; const P = bot.entity.position; const eye = inW && physics.isWet(world, P.x, P.y + (bot._swimPose ? 0.4 : 1.62), P.z)
        bot._swim = bot._swim ? !!(bot._sprinting && inW) : !!(bot._sprinting && eye && physics.isWet(world, P.x, P.y, P.z))
        const go = want && controlState.forward && !controlState.back
        const may = bot._swim ? go : go && !controlState.sneak && !bot.usingHeldItem && !hit && (!inW || eye)
`,
  )
  r(
    `physics.simulatePlayer(new PlayerState(bot, sim), world).apply(bot)`,
    `physics.simulatePlayer(new PlayerState(bot, sim), world).apply(bot); bot._swimPose = bot._swim`,
  )
  fs.writeFileSync(g, s)
}
