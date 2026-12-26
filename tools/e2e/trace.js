// logs own moves around setbacks: require after join
module.exports = (p) => {
  const b = p.bot,
    w = p.c.write.bind(p.c)
  const log = []
  let last
  p.c.write = (n, d) => {
    if (/position|look|teleport|entity_action|input|flying/.test(n)) {
      log.push(
        `> ${n} ${d.x?.toFixed(4)} ${d.y?.toFixed(4)} ${d.z?.toFixed(4)} yaw ${d.yaw?.toFixed(1)} ${JSON.stringify(d.flags?.onGround ?? d.onGround ?? d.teleportId ?? d.actionId ?? d.inputs)} d ${last && d.x !== undefined ? Math.hypot(d.x - last.x, d.z - last.z).toFixed(4) + ' ' + (d.y - last.y).toFixed(4) : ''} v ${b.entity.velocity.toString()}`,
      )
      if (d.x !== undefined) last = { x: d.x, y: d.y, z: d.z }
    }
    return w(n, d)
  }
  let pend = 0
  for (const n of ['position', 'entity_velocity', 'entity_effect'])
    p.c.on(n, (d) => {
      if (d.entityId && d.entityId !== b.entity.id) return
      log.push(`< ${n} ${JSON.stringify(d).slice(0, 140)}`)
      if (n === 'position') {
        const i = log.length
        setTimeout(
          () =>
            console.log(
              '--- setback\n' + log.slice(Math.max(0, i - (+process.env.N || 9)), i + 4).join('\n'),
            ),
          400,
        )
      }
    })
}
