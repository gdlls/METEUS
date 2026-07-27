// Dependency-free Minecraft Server List Ping (status) client.
// Connects to a host:port with a chosen protocol version and prints the status JSON.
// Used to verify that the Velocity+ViaVersion proxy accepts handshakes across versions
// and returns the backend description through the live chain.
const net = require('net');

function writeVarInt(value) {
  const bytes = [];
  let v = value;
  while (true) {
    let temp = v & 0x7f;
    v >>>= 7;
    if (v !== 0) temp |= 0x80;
    bytes.push(temp);
    if (v === 0) break;
  }
  return Buffer.from(bytes);
}

function packet(id, payload) {
  const body = Buffer.concat([writeVarInt(id), payload]);
  return Buffer.concat([writeVarInt(body.length), body]);
}

function mcString(str) {
  const b = Buffer.from(str, 'utf8');
  return Buffer.concat([writeVarInt(b.length), b]);
}

function readVarInt(buf, offset) {
  let numRead = 0, result = 0, b;
  do {
    if (offset + numRead >= buf.length) return null;
    b = buf[offset + numRead];
    result |= (b & 0x7f) << (7 * numRead);
    numRead++;
    if (numRead > 5) throw new Error('VarInt too big');
  } while ((b & 0x80) !== 0);
  return { value: result >>> 0, size: numRead };
}

const host = process.argv[2] || '127.0.0.1';
const port = parseInt(process.argv[3] || '25565', 10);
const proto = parseInt(process.argv[4] || '765', 10);
const label = process.argv[5] || String(proto);

const sock = net.connect(port, host, () => {
  const handshake = packet(0x00, Buffer.concat([
    writeVarInt(proto),
    mcString(host),
    Buffer.from([(port >> 8) & 0xff, port & 0xff]),
    writeVarInt(1), // next state: status
  ]));
  sock.write(handshake);
  sock.write(packet(0x00, Buffer.alloc(0))); // status request
});

let chunks = Buffer.alloc(0);
const timer = setTimeout(() => { console.log(`PROTO ${proto} [${label}] => TIMEOUT (no status response)`); sock.destroy(); process.exit(2); }, 7000);

sock.on('data', (d) => {
  chunks = Buffer.concat([chunks, d]);
  const lenRes = readVarInt(chunks, 0);
  if (!lenRes) return;
  const total = lenRes.size + lenRes.value;
  if (chunks.length < total) return; // wait for full packet
  clearTimeout(timer);
  let off = lenRes.size;
  const idRes = readVarInt(chunks, off); off += idRes.size;
  const strLen = readVarInt(chunks, off); off += strLen.size;
  const json = chunks.slice(off, off + strLen.value).toString('utf8');
  let motd = '';
  try {
    const o = JSON.parse(json);
    const desc = o.description;
    motd = typeof desc === 'string' ? desc : JSON.stringify(desc);
    const ver = o.version ? `${o.version.name} (proto ${o.version.protocol})` : '?';
    console.log(`PROTO ${proto} [${label}] => OK  version=${ver}  descLen=${motd.length}`);
  } catch (e) {
    console.log(`PROTO ${proto} [${label}] => RESPONSE but JSON parse failed: ${json.slice(0,80)}`);
  }
  sock.destroy();
  process.exit(0);
});

sock.on('error', (e) => { clearTimeout(timer); console.log(`PROTO ${proto} [${label}] => ERROR ${e.message}`); process.exit(1); });
