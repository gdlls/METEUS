// S14 (lobby parkour): start plate -> checkpoints in order -> end plate, timer on the action bar,
// parkour items, best time stored, teleporting fails a run, the quit item gives the hotbar back.
// The bot glides between plates in short steps (no walking AI); test network only (Grim exempt).
// node parkour.js <host> <port> <name>
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const { Vec3 } = require(path.join(runtime, 'node_modules', 'vec3'))
const [host, port, name] = process.argv.slice(2)
const repo = path.resolve(__dirname, '..', '..')
const course = require(path.join(repo, 'content', 'parkour.json')).courses.find(c => c.id === 'hub')
const sleep = ms => new Promise(r => setTimeout(r, ms))
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const env = { ...process.env, PYTHONIOENCODING: 'utf-8', MSYS_NO_PATHCONV: '1' }
const cmd = text => execFileSync('python', [path.join(repo, 'tools', 'run.py'), 'cmd', 'lobby-1', text], { encoding: 'utf-8', env })
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()

const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline' })
const lines = []
const seen = {}
bot._client.on('packet', (d, meta) => { seen[meta.name] = (seen[meta.name] || 0) + 1 })
if (process.env.DEBUG) bot.on('forcedMove', () => console.log('forced', bot.entity.position))
const bars = []
bot.on('message', (m, position) => (position === 'game_info' ? bars : lines).push(m.toString()))
bot._client.on('system_chat', p => { if (p.isActionBar) bars.push(JSON.stringify(p.content)) })
bot._client.on('action_bar', p => bars.push(JSON.stringify(p.text)))
async function said (text, from, ms = 4000) {
  const start = Date.now()
  while (Date.now() - start < ms) {
    if (lines.slice(from).some(l => l.includes(text))) return true
    await sleep(100)
  }
  return false
}
// Glide to a plate in steps of at most 4 blocks (the server accepts each as a normal move): up above
// both points, across, then down onto the plate (a straight line would cut through blocks).
let forced = 0
bot.on('forcedMove', () => forced++)
/** Straight steps to `target`; false when the server pushed the bot back (something in the way). */
async function glideTo (target) {
  const before = forced
  for (;;) {
    if (forced !== before) return false
    const d = target.minus(bot.entity.position)
    const len = d.norm()
    if (len < 0.05) return true
    bot.entity.position = len <= 4 ? target : bot.entity.position.plus(d.scaled(4 / len))
    await sleep(50)
  }
}
async function glide (p) {
  bot.physicsEnabled = false
  let top = Math.max(bot.entity.position.y, p.y) + 5
  for (let tries = 0; tries < 6; tries++, top += 6) {
    await sleep(100)
    if (!await glideTo(new Vec3(bot.entity.position.x, top, bot.entity.position.z))) continue
    if (!await glideTo(new Vec3(p.x + 0.5, top, p.z + 0.5))) continue
    if (await glideTo(new Vec3(p.x + 0.5, p.y + 0.6, p.z + 0.5))) break
  }
  bot.physicsEnabled = true
  const start = Date.now()
  await sleep(200)
  while (!bot.entity.onGround && Date.now() - start < 2500) await sleep(50)
  await sleep(300)
  if (process.env.DEBUG) console.log('landed', p, bot.entity.position, bot.entity.onGround, bot.blockAt(bot.entity.position)?.name)
}
function useSlot (slot) {
  bot.setQuickBarSlot(slot)
  bot.activateItem()
}

bot.once('spawn', async () => {
  try {
    await sleep(2500)
    psql(`delete from net.parkour_best where uuid=(select uuid from net.player where name='${name}')`)
    const moved = new Promise(r => bot.once('forcedMove', r))
    cmd(`execute in minecraft:lobby2 run tp ${name} ${course.start.x + 0.5} ${course.start.y + 1} ${course.start.z + 2.5}`)
    await moved
    await sleep(500)
    let from = lines.length
    await glide(course.start)
    check(await said('파쿠르를 시작', from), 'start plate starts the run')
    const slots = [40, 41, 42].map(s => bot.inventory.slots[s]?.name)
    check(slots.join() === 'light_weighted_pressure_plate,oak_door,red_bed', `parkour items in slots 4-6 (${slots})`)
    await sleep(500)
    if (process.env.DEBUG) console.log('bars', bars.slice(-2), JSON.stringify(seen))
    check(bars.some(b => b.includes('파쿠르') && b.includes('체크포인트')), 'timer on the action bar')
    for (let i = 0; i < course.checkpoints.length; i++) {
      from = lines.length
      await glide(course.checkpoints[i])
      check(await said(`#${i + 1}`, from), `checkpoint ${i + 1}`)
    }
    from = lines.length
    await glide(course.end)
    check(await said('완주했습니다', from), 'end plate finishes the course')
    await sleep(1000)
    const best = psql(`select millis from net.parkour_best b join net.player p using (uuid) where p.name='${name}' and course='hub'`)
    check(Number(best) > 0, `best time stored (${best} ms)`)
    check(bot.inventory.slots[36]?.name === 'book', `lobby hotbar back after finishing (${bot.inventory.slots[36]?.name})`)

    // A second run: teleporting fails it.
    const back = new Promise(r => bot.once('forcedMove', r))
    cmd(`execute in minecraft:lobby2 run tp ${name} ${course.start.x + 0.5} ${course.start.y + 1} ${course.start.z + 2.5}`)
    await back
    await sleep(500)
    from = lines.length
    await glide(course.start)
    check(await said('파쿠르를 시작', from), 'second run starts')
    from = lines.length
    cmd(`execute in minecraft:lobby2 run tp ${name} 0.5 64 0.5`)
    check(await said('순간이동', from), 'teleporting fails the run')

    // Third run: the quit item (needs a second click).
    const again = new Promise(r => bot.once('forcedMove', r))
    cmd(`execute in minecraft:lobby2 run tp ${name} ${course.start.x + 0.5} ${course.start.y + 1} ${course.start.z + 2.5}`)
    await again
    await sleep(500)
    await glide(course.start)
    from = lines.length
    useSlot(6)
    check(await said('한 번 더', from), 'quit item asks for a second click')
    from = lines.length
    useSlot(6)
    check(await said('그만뒀습니다', from), 'second click quits')
    await sleep(500)
    await sleep(1000)
    if (process.env.DEBUG) console.log('slots', JSON.stringify(bot.inventory.slots.slice(36, 45).map(s => s?.name)), cmd(`data get entity ${name} Inventory`).slice(0, 600))
    check(bot.inventory.slots[36]?.name === 'book', 'hotbar back after quitting')
  } catch (e) {
    results.push('FAIL ' + e.message)
  }
  results.forEach(r => console.log(r))
  bot.quit()
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})
bot.on('kicked', r => { results.forEach(x => console.log(x)); console.log('KICKED', JSON.stringify(r)); process.exit(2) })
setTimeout(() => { results.forEach(r => console.log(r)); console.log('TIMEOUT'); process.exit(4) }, 90000)
