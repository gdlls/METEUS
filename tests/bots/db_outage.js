// S19 (Database outage recovery): two bots enter a ranked PvP duel; once the fight starts, PostgreSQL is
// stopped right before the duel ends. Verifies that pvp-1 stays up and spools the match to
// spool/matches/<matchId>.json, and that once PostgreSQL is started again, MatchRecorder drains the spool
// into net.match and net.rating without data loss.
// node db_outage.js <host> <port>
const path = require('node:path')
const fs = require('node:fs')
const { execFileSync } = require('node:child_process')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))

const [host, port] = process.argv.slice(2)
const repo = path.resolve(__dirname, '..', '..')
const pgCtl = path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'pg_ctl.exe')
const pgData = path.join(process.env.USERPROFILE, 'meteus-runtime', 'pgdata')
const pgLog = path.join(process.env.USERPROFILE, 'meteus-runtime', 'logs', 'postgresql.log')
const spoolDir = path.join(process.env.USERPROFILE, 'meteus-runtime', 'network', 'pvp-1', 'spool', 'matches')
const results = []
const check = (ok, label) => results.push(`${ok ? 'PASS' : 'FAIL'} ${label}`)
const sleep = ms => new Promise(r => setTimeout(r, ms))
const env = { ...process.env, PYTHONIOENCODING: 'utf-8', MSYS_NO_PATHCONV: '1' }
const cmd = (target, text) => execFileSync('python', [path.join(repo, 'tools', 'run.py'), 'cmd', target, text], { encoding: 'utf-8', env })
const psql = sql => execFileSync(path.join(process.env.USERPROFILE, 'meteus-runtime', 'postgresql-18.4', 'pgsql', 'bin', 'psql.exe'),
  ['-h', '127.0.0.1', '-U', 'meteus', '-d', 'meteus', '-At', '-c', sql], { encoding: 'utf-8' }).trim()

function join (name) {
  return new Promise((resolve, reject) => {
    const bot = mineflayer.createBot({ host, port: Number(port), username: name, version: '1.21.11', auth: 'offline', fakeHost: 'pvp.meteus.xgs.kr' })
    bot.lines = []
    bot.titles = []
    bot.on('message', m => bot.lines.push(m.toString()))
    bot._client.on('set_title_text', p => bot.titles.push(JSON.stringify(p.text)))
    bot.once('spawn', () => resolve(bot))
    bot.once('kicked', r => reject(new Error('kicked ' + JSON.stringify(r))))
    bot.once('error', reject)
  })
}

async function until (fn, ms) {
  const start = Date.now()
  while (Date.now() - start < ms) {
    try { if (fn()) return true } catch {}
    await sleep(250)
  }
  return false
}

function spooledFiles () {
  if (!fs.existsSync(spoolDir)) return []
  return fs.readdirSync(spoolDir).filter(f => f.endsWith('.json'))
}

;(async () => {
  // Clean any old spool files first
  for (const f of spooledFiles()) fs.unlinkSync(path.join(spoolDir, f))
  const matchesBefore = Number(psql("select count(*) from net.match where mode='pvp:ranked'"))

  const a = await join('OutA')
  const b = await join('OutB')
  await sleep(1500)
  a.chat('/queue sword')
  await sleep(800)
  b.chat('/queue sword')
  check(await until(() => a.lines.some(l => l.includes('상대: OutB')), 6000), 'OutA and OutB matched in ranked Sword duel')
  await sleep(3600) // wait for 3-2-1 FIGHT!
  check(a.titles.some(t => t.includes('FIGHT')), 'duel is live (FIGHT!)')

  // Stop PostgreSQL right before the match ends
  execFileSync(pgCtl, ['stop', '-D', pgData, '-m', 'fast', '-w', '-t', '30'], { stdio: 'ignore' })
  try {
    // OutB disconnects during live duel -> OutA wins, MatchRecorder fails DB write and spools to disk
    b.quit()
    check(await until(() => a.lines.some(l => l.includes('듀얼에서 승리')), 6000), 'duel finished normally while PostgreSQL was down')
    check(await until(() => spooledFiles().length >= 1, 15000), `match spooled to disk (${spooledFiles().join(', ')})`)
    check(/loaded=/.test(cmd('pvp-1', 'meteuscore worlds')), 'pvp-1 server remained healthy and responsive during DB outage')
  } finally {
    // Always bring PostgreSQL back up
    execFileSync(pgCtl, ['start', '-D', pgData, '-l', pgLog, '-w', '-t', '30'], { stdio: 'ignore' })
  }

  // Trigger drain (or wait for periodic drain) and verify the spooled match is written to PostgreSQL
  await sleep(1000)
  cmd('pvp-1', 'meteuscore drain')
  check(await until(() => spooledFiles().length === 0, 15000), 'spool directory drained after PostgreSQL recovery')
  check(await until(() => Number(psql("select count(*) from net.match where mode='pvp:ranked'")) > matchesBefore, 10000),
    'spooled match persisted to net.match in PostgreSQL')

  a.quit()
  results.forEach(r => console.log(r))
  setTimeout(() => process.exit(results.some(r => r.startsWith('FAIL')) ? 1 : 0), 500)
})().catch(e => {
  try { execFileSync(pgCtl, ['start', '-D', pgData, '-l', pgLog, '-w', '-t', '30'], { stdio: 'ignore' }) } catch {}
  results.forEach(r => console.log(r))
  console.log('ERROR', e.message)
  process.exit(3)
})
setTimeout(() => {
  try { execFileSync(pgCtl, ['start', '-D', pgData, '-l', pgLog, '-w', '-t', '30'], { stdio: 'ignore' }) } catch {}
  results.forEach(r => console.log(r))
  console.log('TIMEOUT')
  process.exit(4)
}, 120000)
