// Dependency-free login-phase probe.
// Sends a handshake (next state = login) + Login Start, then inspects the first
// login-phase packet from the proxy:
//   0x01 Encryption Request  => ONLINE MODE ENFORCED (Mojang auth demanded)
//   0x02 Login Success / 0x03 Set Compression => offline (no auth)
//   0x00 Disconnect          => prints the kick reason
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
const name = process.argv[5] || 'ProbeBot';

const sock = net.connect(port, host, () => {
  const handshake = packet(0x00, Buffer.concat([
    writeVarInt(proto), mcString(host),
    Buffer.from([(port >> 8) & 0xff, port & 0xff]),
    writeVarInt(2), // next state: login
  ]));
  sock.write(handshake);
  // Login Start (1.20.2+/proto>=764): name + 16-byte UUID (offline-style zero UUID)
  const uuid = Buffer.alloc(16, 0);
  sock.write(packet(0x00, Buffer.concat([mcString(name), uuid])));
});

let chunks = Buffer.alloc(0);
const timer = setTimeout(() => { console.log(`LOGIN proto ${proto} => TIMEOUT`); sock.destroy(); process.exit(2); }, 8000);
sock.on('data', (d) => {
  chunks = Buffer.concat([chunks, d]);
  const lenRes = readVarInt(chunks, 0);
  if (!lenRes) return;
  const total = lenRes.size + lenRes.value;
  if (chunks.length < total) return;
  clearTimeout(timer);
  let off = lenRes.size;
  const idRes = readVarInt(chunks, off); off += idRes.size;
  const id = idRes.value;
  let verdict;
  if (id === 0x01) verdict = 'ENCRYPTION REQUEST (0x01) => ONLINE MODE ENFORCED ✓';
  else if (id === 0x03) verdict = 'SET COMPRESSION (0x03) => offline path (no encryption)';
  else if (id === 0x02) verdict = 'LOGIN SUCCESS (0x02) => offline path (no auth)';
  else if (id === 0x00) {
    const sLen = readVarInt(chunks, off); off += sLen.size;
    const reason = chunks.slice(off, off + sLen.value).toString('utf8');
    verdict = `DISCONNECT (0x00) reason=${reason.slice(0,160)}`;
  } else verdict = `unexpected packet id 0x${id.toString(16)}`;
  console.log(`LOGIN proto ${proto} name=${name} => ${verdict}`);
  sock.destroy();
  process.exit(0);
});
sock.on('error', (e) => { clearTimeout(timer); console.log(`LOGIN proto ${proto} => ERROR ${e.message}`); process.exit(1); });
