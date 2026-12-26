// a session server that knows whoever joined; prints calls
const http = require('http')
const joined = new Map()
const SKIN = Buffer.from(
  JSON.stringify({ textures: { SKIN: { url: 'http://textures.minecraft.net/texture/abc' } } }),
).toString('base64')
http
  .createServer((q, r) => {
    let b = ''
    q.on('data', (d) => (b += d))
    q.on('end', () => {
      const u = new URL(q.url, 'http://x')
      if (/join$/.test(u.pathname)) {
        const j = JSON.parse(b)
        joined.set(j.serverId, j.selectedProfile)
        r.writeHead(204)
        return r.end()
      }
      if (/hasJoined$/.test(u.pathname)) {
        const id = joined.get(u.searchParams.get('serverId'))
        const name = u.searchParams.get('username')
        if (!id) {
          r.writeHead(204)
          return r.end()
        }
        r.writeHead(200, { 'content-type': 'application/json' })
        return r.end(
          JSON.stringify({ id, name, properties: [{ name: 'textures', value: SKIN, signature: 'c2ln' }] }),
        )
      }
      r.writeHead(404)
      r.end()
    })
  })
  .listen(25690, '127.0.0.1')
