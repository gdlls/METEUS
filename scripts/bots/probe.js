// 원시 TCP 프로브 — 바닐라 핸드셰이크 + 상태 핑으로 서버 연결 경로를 진단한다.
const net = require('net');

const HOST = '127.0.0.1';
const PORT = parseInt(process.env.PORT || '25577');
const PROTOCOL = 774; // 서버(1.21.11) 프로토콜

function varint(n) {
  const out = [];
  while (true) {
    let b = n & 0x7f;
    n >>>= 7;
    if (n !== 0) b |= 0x80;
    out.push(b);
    if (n === 0) break;
  }
  return Buffer.from(out);
}
function pkt(id, body) {
  const head = Buffer.concat([varint(body.length + 1), Buffer.from([id])]);
  return Buffer.concat([head, body]);
}

const sock = net.connect(PORT, HOST);
sock.setTimeout(5000);
let stage = 'handshake';
sock.on('connect', () => {
  console.log('[probe] connected');
  // 핸드셰이크: protocol=774, host, port, next=1(상태)
  const host = Buffer.from(HOST, 'utf8');
  const hs = Buffer.concat([
    varint(PROTOCOL), varint(host.length), host, Buffer.from([PORT >> 8, PORT & 0xff]), Buffer.from([1]),
  ]);
  sock.write(pkt(0x00, hs));
  console.log('[probe] handshake sent (protocol ' + PROTOCOL + ')');
  // 상태 요청 (0x00)
  sock.write(pkt(0x00, Buffer.alloc(0)));
  console.log('[probe] status request sent');
});
sock.on('data', (d) => {
  console.log('[probe] data(' + stage + '): ' + d.length + ' bytes — ' + d.toString('utf8', 0, Math.min(120, d.length)).replace(/[^\x20-\x7e]/g, '·'));
  if (stage === 'handshake') { stage = 'status'; }
});
sock.on('close', () => console.log('[probe] closed'));
sock.on('timeout', () => console.log('[probe] TIMEOUT'));
sock.on('error', (e) => console.log('[probe] ERROR ' + e.code + ' ' + e.message));
setTimeout(() => { sock.destroy(); process.exit(0); }, 8000);
