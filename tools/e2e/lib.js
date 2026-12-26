// A player on an independent client implementation (mineflayer) plus a text view of its screen.
const mineflayer = require('mineflayer')
const nbt = require('prismarine-nbt')
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const PORT = +(process.env.PORT || 25611)

// ---- text -------------------------------------------------------------
function simp(c) {
  if (c == null) return null
  if (typeof c === 'string') {
    try {
      return JSON.parse(c)
    } catch {
      return c
    }
  }
  if (typeof c === 'object' && 'type' in c && 'value' in c && typeof c.type === 'string')
    return nbt.simplify(c)
  return c
}
function flat(c, style = {}, out = []) {
  c = simp(c)
  if (c == null) return out
  if (typeof c === 'string' || typeof c === 'number') {
    out.push([String(c), style])
    return out
  }
  if (Array.isArray(c)) {
    let s = style
    c.forEach((x, i) => {
      flat(x, s, out)
      if (i === 0 && x && typeof x === 'object') s = { ...style, ...pick(x) }
    })
    return out
  }
  const s = { ...style, ...pick(c) }
  if (c.text !== undefined || c[''] !== undefined) out.push([String(c.text ?? c['']), s])
  if (c.translate) {
    out.push([`{tr:${c.translate}`, s])
    ;(c.with || []).forEach((w) => {
      out.push(['|', s])
      flat(w, s, out)
    })
    out.push(['}', s])
  }
  if (c.keybind) out.push([`{key:${c.keybind}}`, s])
  if (c.sprite || c.player || c.object) out.push(['{obj}', s])
  for (const e of c.extra || []) flat(e, s, out)
  return out
}
function pick(c) {
  const o = {}
  for (const k of ['color', 'bold', 'italic', 'strikethrough', 'underlined', 'obfuscated', 'font'])
    if (c[k] !== undefined) o[k] = c[k]
  return o
}
const plain = (c) =>
  flat(c)
    .map((x) => x[0])
    .join('')
const colored = (c) =>
  flat(c)
    .filter((x) => x[0])
    .map(([t, s]) => `<${s.color || '-'}${s.bold ? '!' : ''}${s.italic ? '/' : ''}>${t}`)
    .join('')

// ---- client -----------------------------------------------------------
class Player {
  constructor(name, version, opts = {}) {
    this.name = name
    this.version = version
    this.errors = []
    this.chat = []
    this.setbacks = []
    this.titles = []
    this.actionbars = []
    this.obj = {}
    this.disp = {}
    this.scores = {}
    this.teams = {}
    this.boss = {}
    this.tab = {}
    this.ents = {}
    this.sounds = {}
    this.particles = {}
    this.kicked = null
    this.dialog = null
    this.counts = {}
    this.log = opts.log
    const b = (this.bot = mineflayer.createBot({
      host: '127.0.0.1',
      port: opts.port || PORT,
      username: name,
      version,
      auth: opts.auth || 'offline',
      hideErrors: true,
      respawn: true,
      checkTimeoutInterval: 60000,
      viewDistance: 'normal',
      physicsEnabled: true,
      ...(opts.mf || {}),
    }))
    b.setMaxListeners(100)
    const c = b._client
    this.c = c
    // 1.21+ names the sprint modifier; mineflayer looks for the old UUID and applies it twice.
    b.once('login', () => {
      if (b.registry.version['>=']('1.21')) b.physics.sprintingUUID = 'minecraft:sprinting'
    })
    c.on('entity_update_attributes', (d) => {
      if (d.entityId !== b.entity?.id) return
      for (const a of d.properties)
        if (/movement_speed$/.test(a.key ?? a.name))
          setImmediate(() => {
            ;(b.entity.attributes ||= {})[b.physics.movementSpeedAttribute] = {
              value: a.value,
              modifiers: a.modifiers,
            }
          })
    })
    b.on('error', (e) => this.err('error ' + String(e && e.message).slice(0, 300)))
    c.on('error', (e) => this.err('proto ' + String(e && e.message).slice(0, 300)))
    b.on('kicked', (r, l) => {
      this.kicked = plain(r) || JSON.stringify(r)
      this.say('KICKED ' + this.kicked)
    })
    b.on('end', (r) => {
      this.ended = r || 'end'
    })
    c.on('packet', (d, m) => {
      try {
        this.packet(m.name, d, m.state)
      } catch (e) {
        this.err('view ' + m.name + ' ' + e.stack.split('\n').slice(0, 3).join(' '))
      }
    })
  }
  err(m) {
    if (!this.errors.includes(m)) {
      this.errors.push(m)
      console.log(`!! ${this.name}/${this.version}: ${m}`)
    }
  }
  say(m) {
    if (this.log) console.log(`[${this.name}] ${m}`)
  }
  packet(n, d, state) {
    this.counts[n] = (this.counts[n] || 0) + 1
    switch (n) {
      case 'login':
      case 'respawn':
        this.bot.currentWindow = null
        if (n === 'login') {
          this.world = d
          this.ents = {}
          this.selfId = d.entityId
        }
        break
      case 'start_configuration':
        this.reset()
        break
      case 'system_chat': {
        const t = plain(d.content)
        if (d.isActionBar) {
          if (this.actionbars.at(-1) !== t) this.actionbars.push(t)
        } else {
          this.chat.push(t)
          this.lastChat = d.content
          this.say('chat ' + t)
        }
        break
      }
      case 'action_bar': {
        const t = plain(d.text)
        if (this.actionbars.at(-1) !== t) this.actionbars.push(t)
        break
      }
      case 'profileless_chat':
      case 'player_chat':
        this.chat.push('CHAT ' + plain(d.message ?? d.plainMessage))
        break
      case 'set_title_text':
      case 'set_title_subtitle': {
        const t = plain(d.text)
        if (this.titles.at(-1) !== t) {
          this.titles.push(t)
          this.say(n.slice(10) + ' ' + t)
        }
        break
      }
      case 'scoreboard_objective':
        if (d.action === 1) {
          delete this.obj[d.name]
          delete this.scores[d.name]
        } else this.obj[d.name] = d
        break
      case 'scoreboard_display_objective':
        this.disp[d.position] = d.name
        break
      case 'scoreboard_score': {
        const k = d.scoreName
        if (d.action === 1) {
          if (this.scores[k]) delete this.scores[k][d.itemName]
          break
        }
        ;(this.scores[k] ||= {})[d.itemName] = d
        break
      }
      case 'reset_score':
        if (d.objective_name == null) for (const k in this.scores) delete this.scores[k][d.entity_name]
        else if (this.scores[d.objective_name]) delete this.scores[d.objective_name][d.entity_name]
        break
      case 'teams': {
        const m = d.mode
        if (m === 1 || m === 'remove') {
          delete this.teams[d.team]
          break
        }
        const t = (this.teams[d.team] ||= { players: new Set() })
        if ([0, 2, 'add', 'change'].includes(m))
          Object.assign(t, {
            prefix: d.prefix,
            suffix: d.suffix,
            color: d.formatting,
            name: d.name,
            vis: d.nameTagVisibility,
            coll: d.collisionRule,
          })
        if ([0, 3, 'add', 'join'].includes(m))
          (d.players || []).forEach((p) => {
            for (const o of Object.values(this.teams)) o.players.delete(p)
            t.players.add(p)
          })
        if ([4, 'leave'].includes(m)) (d.players || []).forEach((p) => t.players.delete(p))
        break
      }
      case 'boss_bar': {
        const id = d.entityUUID
        if (d.action === 1) delete this.boss[id]
        else {
          const b = (this.boss[id] ||= {})
          if (d.title !== undefined) b.title = d.title
          if (d.health !== undefined) b.health = d.health
          if (d.color !== undefined) b.color = d.color
        }
        break
      }
      case 'playerlist_header':
        this.tab = d
        break
      case 'spawn_entity':
        this.ents[d.entityId] = {
          id: d.entityId,
          uuid: d.objectUUID,
          type: d.type,
          x: d.x,
          y: d.y,
          z: d.z,
          yaw: d.yaw,
          headYaw: d.headPitch,
          meta: {},
        }
        break
      case 'entity_destroy':
        d.entityIds.forEach((i) => delete this.ents[i])
        break
      case 'entity_metadata': {
        const e = (this.ents[d.entityId] ||= { id: d.entityId, meta: {} })
        for (const m of d.metadata) e.meta[m.key] = m.value
        break
      }
      case 'sync_entity_position':
      case 'entity_teleport': {
        const e = this.ents[d.entityId]
        if (e) Object.assign(e, { x: d.x, y: d.y, z: d.z })
        break
      }
      case 'set_passengers': {
        for (const i of d.passengers) if (this.ents[i]) this.ents[i].on = d.entityId
        break
      }
      case 'position':
        this.setbacks.push({ t: Date.now(), x: d.x, y: d.y, z: d.z, id: d.teleportId, flags: d.flags })
        break
      case 'show_dialog':
        this.dialog = d
        this.say('dialog')
        break
      case 'clear_dialog':
        this.dialog = null
        break
      case 'sound_effect': {
        const s = d.sound?.soundId ?? d.sound?.data?.soundName ?? d.soundId ?? JSON.stringify(d.sound)
        this.sounds[s] = (this.sounds[s] || 0) + 1
        break
      }
      case 'world_particles': {
        const s = d.particle?.type ?? d.particleId
        this.particles[s] = (this.particles[s] || 0) + 1
        break
      }
    }
  }
  reset() {
    this.obj = {}
    this.disp = {}
    this.scores = {}
    this.teams = {}
    this.boss = {}
    this.ents = {}
    this.dialog = null
  }
  async spawned(ms = 20000) {
    await this.until(
      () =>
        this.bot.entity && this.bot.game?.gameMode && this.counts.position && this.bot.health !== undefined,
      ms,
      'spawn',
    )
    await this.bot.waitForChunksToLoad().catch(() => {})
    return this
  }
  async until(f, ms = 10000, what = f.toString().slice(0, 80)) {
    const e = Date.now() + ms
    for (;;) {
      const v = await f()
      if (v) return v
      if (this.ended)
        throw new Error(`${this.name}: connection ended (${this.kicked || this.ended}) waiting for ${what}`)
      if (Date.now() > e) throw new Error(`${this.name}/${this.version}: timeout waiting for ${what}`)
      await sleep(50)
    }
  }
  cmd(s) {
    this.bot.chat('/' + s)
  }
  async ask(s, ms = 700) {
    const n = this.chat.length
    this.cmd(s)
    await sleep(ms)
    return this.chat.slice(n)
  }
  // sidebar as drawn
  sidebar(f = plain) {
    const name = this.disp[1] ?? this.disp.sidebar
    if (!name || !this.obj[name]) return []
    const rows = Object.values(this.scores[name] || {}).sort(
      (a, b) => b.value - a.value || a.itemName.localeCompare(b.itemName),
    )
    return [
      f(this.obj[name].displayText),
      ...rows.map((r) => {
        let t = r.display_name != null ? f(r.display_name) : null
        if (t == null) {
          const team = Object.values(this.teams).find((t) => t.players.has(r.itemName))
          t = team ? f(team.prefix) + r.itemName.replace(/§./g, '') + f(team.suffix) : r.itemName
        }
        const nf = r.number_format != null || this.obj[name].number_format != null ? '' : ` [${r.value}]`
        return t + nf
      }),
    ]
  }
  nametag(n) {
    const t = Object.values(this.teams).find((t) => t.players.has(n))
    return t ? plain(t.prefix) + n + plain(t.suffix) : n
  }
  tabView() {
    const l = Object.values(this.bot.players).map((p) => ({
      n: p.username,
      d: p.displayName ? p.displayName.toString() : this.nametag(p.username),
      listed: p.listed,
    }))
    return { header: plain(this.tab.header), footer: plain(this.tab.footer), players: l }
  }
  window() {
    const w = this.bot.currentWindow
    if (!w) return null
    const top = w.slots.slice(0, w.inventoryStart)
    return {
      title: plain(w.title),
      size: top.length,
      items: top.map((i, s) => i && { s, ...this.item(i) }).filter(Boolean),
    }
  }
  item(i) {
    if (!i) return null
    let name = null
    let lore = []
    const comps = i.components?.length ? Object.fromEntries(i.components.map((c) => [c.type, c.data])) : null
    if (comps) {
      name = comps.custom_name ?? comps.item_name
      lore = comps.lore || []
    } else if (i.nbt) {
      const n = nbt.simplify(i.nbt)
      name = n.display?.Name
      lore = n.display?.Lore || []
    }
    return {
      id: i.name,
      n: i.count,
      name: name != null ? plain(name) : null,
      lore: lore.map(plain),
      raw: name,
    }
  }
  inv() {
    return this.bot.inventory.slots.map((i, s) => i && { s, ...this.item(i) }).filter(Boolean)
  }
  async open(what, ms = 5000) {
    const was = this.bot.currentWindow?.id
    const p = this.until(
      () => (this.bot.currentWindow && this.bot.currentWindow.id !== was) || this.dialog,
      ms,
      'window',
    )
    await what()
    await p
    await sleep(250)
    return this.window()
  }
  npc(label) {
    const t = (o) => typeName(this.version, o.type)
    const near = (e, l) =>
      l.sort((a, b) => Math.hypot(a.x - e.x, a.z - e.z) - Math.hypot(b.x - e.x, b.z - e.z))[0]
    const e = Object.values(this.ents).find(
      (e) => e.type !== undefined && t(e) === 'text_display' && plain(e.meta[23]).split('\n')[0] === label,
    )
    if (!e) throw new Error('no npc ' + label)
    return near(
      e,
      Object.values(this.ents).filter(
        (o) => o.type !== undefined && /mannequin|^player$|interaction/.test(t(o)),
      ),
    )
  }
  click(id, left = false) {
    const n = this.bot.registry.version['>=']('26.1')
    const w = (n, d) => this.c.write(n, d)
    const base = {
      target: id,
      sneaking: false,
      hand: n ? 'main_hand' : 0,
      x: 0,
      y: 1,
      z: 0,
      location: { x: 0, y: 1, z: 0 },
    }
    if (left) {
      n ? w('attack', { entityId: id }) : w('use_entity', { ...base, mouse: 1 })
      this.bot.swingArm()
    } else {
      if (!n) w('use_entity', { ...base, mouse: 2 })
      w('use_entity', { ...base, mouse: 0 })
    }
  }
  async walk(x, z, o = {}, ms = 15000, near = 0.4) {
    const b = this.bot
    const e = Date.now() + ms
    let last = b.entity.position.clone(),
      stuck = 0
    while (Date.now() < e && !this.ended) {
      const q = b.entity.position
      if (Math.hypot(q.x - x, q.z - z) < near) break
      await b.lookAt(new (require('vec3').Vec3)(x, q.y + 1.6, z), true)
      if (q.distanceTo(last) < 0.03) stuck++
      else stuck = 0
      last = q.clone()
      const c = { forward: true, sprint: true, jump: stuck > 2, ...o }
      for (const k in c) b.setControlState(k, c[k])
      await sleep(50)
    }
    b.clearControlStates()
    return Math.hypot(b.entity.position.x - x, b.entity.position.z - z)
  }
  async goClick(label, left = false) {
    const n = this.npc(label)
    const q = this.bot.entity.position
    const d = Math.hypot(q.x - n.x, q.z - n.z) || 1
    const left2 = await this.walk(
      n.x + ((q.x - n.x) / d) * 2.2,
      n.z + ((q.z - n.z) / d) * 2.2,
      {},
      20000,
      0.8,
    )
    await this.bot.lookAt(new (require('vec3').Vec3)(n.x, n.y + 1.2, n.z), true)
    this.click(n.id, left)
    return left2
  }
  use(slot) {
    if (slot != null) this.bot.setQuickBarSlot(slot)
    this.bot.activateItem()
  }
  leave() {
    try {
      this.bot.quit()
    } catch {}
  }
}
const join = async (n, v, o) => {
  const p = new Player(n, v, o)
  await p.spawned()
  return p
}
const types = {}
function typeName(v, id) {
  const r = (types[v] ||= require('minecraft-data')(v))
  return r.entities[id]?.name ?? '#' + id
}
module.exports = { Player, join, sleep, plain, colored, typeName, PORT, Vec3: require('vec3').Vec3 }
