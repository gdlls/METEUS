// Lightweight load swarm using node-minecraft-protocol directly (no mineflayer physics/world
// tracking). Each bot completes the real 1.21.11 handshake/login/config via minecraft-data, then
// just streams movement packets and confirms teleports. ~tens of times lighter than a mineflayer
// bot, so hundreds fit on one machine — the load lands on the SERVER, not the harness.
const mc = require('minecraft-protocol');

const host = process.argv[2] || '127.0.0.1';
const port = parseInt(process.argv[3] || '25580', 10);
const count = parseInt(process.argv[4] || '300', 10);
const windowMs = parseInt(process.argv[5] || '45000', 10);
const version = '1.21.11';

let conn = 0, spawned = 0, kicked = 0, errored = 0, ended = 0;
const clients = [];

function makeBot(i) {
  let client;
  try {
    client = mc.createClient({ host, port, username: 'Lite' + i, version, auth: 'offline', keepAlive: true, hideErrors: true });
  } catch (e) { errored++; return; }
  clients.push(client);
  let x = 0.5, y = 100, z = 0.5;

  client.on('connect', () => { conn++; });
  client.on('login', () => {                 // play login -> spawned
    spawned++;
    client._iv = setInterval(() => {
      try {
        x += (Math.random() - 0.5) * 0.4;
        z += (Math.random() - 0.5) * 0.4;
        client.write('position_look', {
          x, y, z,
          yaw: Math.random() * 360 - 180,
          pitch: (Math.random() - 0.5) * 30,
          flags: { onGround: true, hasHorizontalCollision: false }
        });
      } catch (e) {}
    }, 100);                                  // 10 moves/sec/bot
  });
  client.on('position', (packet) => {         // server teleport -> resync + confirm
    if (typeof packet.x === 'number') { x = packet.x; y = packet.y; z = packet.z; }
    if (packet.teleportId !== undefined) {
      try { client.write('teleport_confirm', { teleportId: packet.teleportId }); } catch (e) {}
    }
  });
  client.on('kick_disconnect', () => { kicked++; });
  client.on('disconnect', () => { kicked++; });
  client.on('error', () => { errored++; });
  client.on('end', () => { ended++; });
}

let i = 0;
const connectIv = setInterval(() => {
  if (i >= count) { clearInterval(connectIv); return; }
  makeBot(i++);
}, 40);                                       // 40ms apart -> 300 bots connect in ~12s

const statIv = setInterval(() => {
  console.log(`[LITE] conn=${i} spawned=${spawned} kicked=${kicked} err=${errored} ended=${ended}`);
}, 5000);

setTimeout(() => {
  clearInterval(statIv);
  console.log(`[LITE] FINAL spawned=${spawned}/${count} kicked=${kicked} err=${errored} ended=${ended}`);
  clients.forEach(c => { try { clearInterval(c._iv); c.end(); } catch (e) {} });
  setTimeout(() => process.exit(0), 2000);
}, windowMs + count * 40);
