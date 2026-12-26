// Clients of unsupported versions: what the server list and the login tell them.
const mc = require('minecraft-protocol')
const { plain, colored } = require('../lib')
const PORT = +(process.env.PORT || 25611)
;(async () => {
  for (const v of ['1.8.9', '1.12.2', '1.16.5', '1.19.4', '1.20.1', '1.20.2']) {
    await new Promise((res) => {
      const c = mc.createClient({
        host: '127.0.0.1',
        port: PORT,
        username: 'Old',
        version: v,
        auth: 'offline',
        hideErrors: true,
      })
      let done = false
      const end = (m) => {
        if (!done) {
          done = true
          console.log(v, '->', m)
          res()
        }
      }
      c.on('disconnect', (d) => end('disconnect ' + plain(d.reason)))
      c.on('error', (e) => end('error ' + e.message.slice(0, 150)))
      c.on('end', (r) => end('end ' + r))
      setTimeout(() => end('nothing'), 4000)
    })
    await new Promise((res) =>
      mc.ping({ host: '127.0.0.1', port: PORT, version: v, closeTimeout: 3000 }, (e, r) => {
        console.log(
          '   ping',
          v,
          e ? e.message.slice(0, 80) : JSON.stringify(r.version) + ' ' + JSON.stringify(r.players),
        )
        res()
      }),
    )
  }
  await new Promise((res) =>
    mc.ping({ host: '127.0.0.1', port: PORT, version: '1.21.8', closeTimeout: 3000 }, (e, r) => {
      console.log(JSON.stringify(r).slice(0, 300))
      console.log(plain(r.description))
      res()
    }),
  )
  process.exit()
})()
