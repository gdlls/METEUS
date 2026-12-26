const { plain, colored } = require('./lib')
exports.snap = (t, p, f) => {
  console.log(
    `## ${t} [${p.name}] ${p.bot.game.gameMode} hp ${p.bot.health} food ${p.bot.food} ${p.bot.entity.position.floored()}`,
  )
  console.log(
    p
      .sidebar(f || plain)
      .map((l) => '   |' + l)
      .join('\n'),
  )
  const b = Object.values(p.boss)
  if (b.length)
    console.log(
      '   boss',
      b.map((b) => plain(b.title) + ' ' + b.health?.toFixed(2)),
    )
}
exports.watch = (p) => {
  for (const [e, k] of [
    ['titles', 'T'],
    ['actionbars', 'A'],
  ]) {
  }
}
