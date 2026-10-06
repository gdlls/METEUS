// P1 experiments against the dev role (MeteusProbe): node probe.js <host> <port> <name> [version] [steps]
// steps: comma list of dialog,mannequin,arena (default all). Prints one RESULT line per step.
const path = require('node:path')
const runtime = process.env.METEUS_BOT_RUNTIME || path.join(process.env.USERPROFILE, 'meteus-runtime', 'bot-runtime')
const mineflayer = require(path.join(runtime, 'node_modules', 'mineflayer'))
const nbt = require(path.join(runtime, 'node_modules', 'prismarine-nbt'))

const [host, port, name, version = '1.21.11', stepList = 'dialog,mannequin,arena'] = process.argv.slice(2)
const steps = stepList.split(',')
const bot = mineflayer.createBot({ host, port: Number(port), username: name, version, auth: 'offline' })
const results = []
const finish = code => {
  results.forEach(r => console.log(r))
  try { bot.quit() } catch {}
  setTimeout(() => process.exit(code), 500)
}
setTimeout(() => { results.push('RESULT timeout'); finish(4) }, 120000)
bot.on('kicked', r => { results.push(`KICKED ${JSON.stringify(r)}`); finish(2) })
bot.on('error', e => { results.push(`ERROR ${e.message}`); finish(3) })

const waitChat = (prefix, ms) => new Promise((resolve, reject) => {
  const onMsg = msg => {
    const text = msg.toString()
    if (text.startsWith(prefix)) { bot.removeListener('message', onMsg); clearTimeout(t); resolve(text) }
  }
  const t = setTimeout(() => { bot.removeListener('message', onMsg); reject(new Error(`no chat ${prefix}`)) }, ms)
  bot.on('message', onMsg)
})
const waitPacket = (packet, ms, filter = () => true) => new Promise((resolve, reject) => {
  const on = data => { if (filter(data)) { bot._client.removeListener(packet, on); clearTimeout(t); resolve(data) } }
  const t = setTimeout(() => { bot._client.removeListener(packet, on); reject(new Error(`no ${packet}`)) }, ms)
  bot._client.on(packet, on)
})

// Collects every {type: "...custom"} click action inside the dialog NBT.
function findActions (node, out = []) {
  if (Array.isArray(node)) node.forEach(n => findActions(n, out))
  else if (node && typeof node === 'object') {
    if (typeof node.type === 'string' && node.type.includes('custom')) out.push(node)
    Object.values(node).forEach(v => findActions(v, out))
  }
  return out
}

// minecraft-data describes the payload as option(nbt), but vanilla writes a varint length prefix and
// then an optional tag (type byte, 0 = none). Serialize it by hand and send the raw packet.
const varint = n => { const out = []; do { let b = n & 0x7f; n >>>= 7; if (n) b |= 0x80; out.push(b) } while (n); return Buffer.from(out) }
function sendCustomClick (id, tag) {
  const named = nbt.writeUncompressed({ type: 'compound', name: '', value: tag.value }, 'big')
  const anonymous = Buffer.concat([named.subarray(0, 1), named.subarray(3)]) // drop the root name (u16 length 0)
  const packetId = 0x41 // play/serverbound custom_click_action on 1.21.6-1.21.11
  const idBytes = Buffer.from(id, 'utf8')
  bot._client.writeRaw(Buffer.concat([varint(packetId), varint(idBytes.length), idBytes, varint(anonymous.length), anonymous]))
}

async function dialogModern () {
  const shown = waitPacket('show_dialog', 10000)
  bot.chat('/probe dialog')
  const packet = await shown
  // Paper registers dialog callbacks at the start of the next tick; a human never clicks within 50 ms.
  await new Promise(r => setTimeout(r, 200))
  const raw = packet.dialog.data ?? packet.dialog
  const dialog = raw && raw.type === 'compound' ? nbt.simplify(raw) : raw
  const actions = findActions(dialog)
  results.push(`INFO dialog type=${dialog.type} actions=${JSON.stringify(actions)}`)
  for (const action of actions) {
    // A dynamic custom action carries the inputs; the client sends them merged with the additions.
    const additions = action.additions ?? {}
    const payload = { ...additions, name: '봇입력' }
    const tag = v => Array.isArray(v) ? nbt.intArray(v) : typeof v === 'number' ? nbt.int(v) : nbt.string(String(v))
    const tagged = nbt.comp(Object.fromEntries(Object.entries(payload).map(([k, v]) => [k, tag(v)])))
    const reply = waitChat(action.id.startsWith('paper:') ? 'PROBE dialog-callback' : 'PROBE dialog-keyed', 5000)
    sendCustomClick(action.id, tagged)
    results.push(`RESULT dialog id=${action.id} -> ${await reply.catch(e => e.message)}`)
  }
}

async function openLegacy () {
  const opened = waitPacket('open_window', 10000)
  const filled = waitPacket('window_items', 10000, d => d.windowId !== 0) // both arrive in one read
  bot.chat('/probe dialog')
  const [win, items] = await Promise.all([opened, filled])
  await new Promise(r => setTimeout(r, 200))
  return { win, named: items.items.map((it, slot) => ({ slot, it })).filter(x => x.it && x.it.itemCount) }
}

async function dialogLegacy () {
  // ViaBackwards turns the dialog into a chest menu on clients older than 1.21.6.
  const first = await openLegacy()
  results.push(`INFO legacy window type=${first.win.inventoryType} title=${JSON.stringify(first.win.windowTitle).slice(0, 120)}`)
  results.push(`INFO legacy slots=${first.named.map(x => x.slot + ':' + bot.registry.items[x.it.itemId]?.name).join(' ')}`)
  bot.closeWindow(bot.currentWindow ?? { id: first.win.windowId })
  // Click each item in a fresh copy of the dialog and report what the server saw.
  for (const { slot } of first.named) {
    const { win } = await openLegacy()
    const reply = waitChat('PROBE dialog-', 3000)
    bot._client.write('window_click', {
      windowId: win.windowId, stateId: bot.currentWindow?.stateId ?? 0, slot, mouseButton: 0, mode: 0,
      changedSlots: [], cursorItem: { itemCount: 0 }
    })
    const got = await reply.catch(() => null)
    const next = await waitPacket('open_window', 1500).catch(() => null)
    results.push(`RESULT legacy click slot=${slot} -> ${got ?? 'no callback'}${next ? ` (opened ${next.inventoryType} ${JSON.stringify(next.windowTitle).slice(0, 60)})` : ''}`)
    try { bot.closeWindow(bot.currentWindow) } catch {}
    bot._client.write('close_window', { windowId: next ? next.windowId : win.windowId })
    await new Promise(r => setTimeout(r, 300))
  }
}

async function mannequin () {
  const spawned = waitPacket('spawn_entity', 10000, d => bot.registry.entities[d.type]?.name === 'mannequin')
  const reply = waitChat('PROBE mannequin', 10000)
  bot.chat('/probe mannequin')
  const [entity, chat] = await Promise.all([spawned, reply])
  const meta = await waitPacket('entity_metadata', 5000, d => d.entityId === entity.entityId).catch(() => null)
  const metaText = meta ? JSON.stringify(meta.metadata, (k, v) => typeof v === 'bigint' ? v.toString() : v) : ''
  if (process.env.PROBE_TRACE) console.log('META', metaText.slice(0, 1500))
  const profile = metaText.includes('textures')
  results.push(`RESULT mannequin ${chat} packetProfileWithTextures=${Boolean(profile)}`)
}

async function arena () {
  // PROBE_MAPS=lobby2:1,Aegis:30 picks templates and lease counts.
  for (const spec of (process.env.PROBE_MAPS || 'Aegis:30').split(',')) {
    const [map, count] = spec.split(':')
    const first = waitChat('PROBE arena first', 60000).catch(e => e.message)
    const reply = waitChat('PROBE arena map=', 120000)
    bot.chat(`/probe arena ${map} ${count}`)
    results.push(`RESULT ${await first}`)
    results.push(`RESULT ${await reply}`)
  }
}

if (process.env.PROBE_TRACE) {
  const write = bot._client.write.bind(bot._client)
  bot._client.write = (name, params) => { if (!/position|look|keep_alive|tick_end|client_tick|pong|teleport_confirm/.test(name)) console.log('OUT', name, JSON.stringify(params, (k, v) => typeof v === 'bigint' ? v.toString() : v).slice(0, 200)); return write(name, params) }
}
bot.once('spawn', async () => {
  await new Promise(r => setTimeout(r, 1500))
  const modern = bot.registry.version['>=']('1.21.6')
  try {
    if (steps.includes('dialog')) await (modern ? dialogModern() : dialogLegacy())
    if (steps.includes('mannequin')) await mannequin()
    if (steps.includes('arena')) await arena()
    finish(0)
  } catch (e) {
    results.push(`RESULT failed: ${e.message}`)
    finish(1)
  }
})
