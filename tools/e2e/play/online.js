// Logs in through session-server.js to a server in online mode. online.js versions
const { Player, sleep, plain, colored } = require('../lib')
const crypto = require('crypto')
const login = async (name, v, { cheat = false, wait = 2500 } = {}) => {
  const id = crypto
    .createHash('md5')
    .update('x' + name)
    .digest('hex')
  const p = new Player(name, v, {
    port: 25614,
    auth: (client, o) => {
      client.session = { accessToken: 't', clientToken: 'c', selectedProfile: { id, name } }
      client.username = name
      o.haveCredentials = !cheat
      o.accessToken = 't'
      o.connect(client)
    },
    mf: { sessionServer: 'http://127.0.0.1:25690' },
  })
  await p.spawned(8000).catch((e) => (p.fail = e.message))
  if (!p.fail) await sleep(wait)
  return p
}
module.exports = login
if (require.main === module)
  (async () => {
    for (const v of [
      '1.20.4',
      '1.20.6',
      '1.21.1',
      '1.21.3',
      '1.21.4',
      '1.21.5',
      '1.21.6',
      '1.21.8',
      '1.21.9',
      '1.21.11',
      '26.1',
    ]) {
      const p = await login('On' + v.replace(/\./g, '_'), v)
      console.log(
        v,
        p.fail || 'ok',
        p.kicked || '',
        p.bot.player?.uuid,
        'skin',
        !!p.bot.player?.skinData?.url,
        p.errors,
        p.sidebar()[1],
      )
      p.leave()
      await sleep(200)
    }
    const c = await login('Cheat', '1.21.4', { cheat: true })
    console.log('no session:', c.fail, '|', c.kicked)
    process.exit()
  })()
