# Proxy and Cluster Roadmap

## Goal

Build a Meteus-specific proxy layer around the current Minestom PvP server so players can connect through one public endpoint while the network runs multiple backend servers naturally.

## Target topology

```text
Player
  -> TCPShield or DDoS edge
  -> Meteus proxy
  -> lobby backend(s)
  -> game backend(s)
  -> shared database/state services
```

The backend Minestom servers should run with Velocity modern forwarding enabled. The custom proxy will eventually authenticate the edge, route players, and forward identity to the selected backend.

## Phases

1. Git and safety baseline
   - Keep the repo private.
   - Ignore generated artifacts, secrets, databases, and logs.
   - Make small commits per feature.

2. Backend proxy readiness
   - Keep backend servers behind a proxy by default.
   - Use one forwarding secret shared only between proxy and backend.
   - Add cluster identity such as `cluster.server-id` and `cluster.role`.

3. Edge compatibility
   - Support TCPShield-style deployments through trusted proxy allowlists.
   - Add HAProxy PROXY protocol parsing at the proxy edge before Minecraft handshake routing.
   - Never trust forwarded IP data from untrusted source addresses.

4. Custom proxy core
   - Implement Minecraft handshake/status/login routing.
   - Maintain backend registry, health checks, player counts, and load policy.
   - Forward players to lobby by default and game servers on demand.

5. Graceful multi-server behavior
   - Add backend draining before shutdown.
   - Reject new game allocations on draining backends.
   - Return players to a healthy lobby when a game ends or a backend becomes unavailable.
   - For already connected players on a crashed backend, perform clean reconnect guidance first; true seamless live migration requires shared session/game state and protocol-level transfer support.

6. Multi-version layer
   - Treat ViaVersion/ViaBackwards as architectural references, not code to copy.
   - Implement version negotiation and packet translation as a separate module.
   - Start with the server-supported protocol and one older/newer protocol pair before expanding.

## Notes From ViaVersion Projects

ViaVersion focuses on allowing newer clients to join older server versions, while ViaBackwards covers older clients joining newer servers. Their public repositories are GPL-licensed outside the API areas, so the safe path is to learn architecture concepts and write independent code or use an allowed dependency boundary.

## Near-term config direction

```yaml
proxy:
  type: velocity
  forwarding-secret: "change-me"
  haproxy-protocol: false
  tcpshield:
    enabled: false
    allowed-cidrs:
      - "127.0.0.1/32"

cluster:
  enabled: false
  role: backend
  server-id: pvp-1
  lobby-server: lobby-1
  graceful-shutdown-seconds: 30
```
