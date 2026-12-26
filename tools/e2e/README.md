# Playing with an independent client

Our own test client (`meteus-testkit`) reads packets with the same code that writes them, so it cannot see a
mistake that both sides share. These scripts play with [mineflayer](https://github.com/PrismarineJS/mineflayer),
which knows the protocol from elsewhere, and print what a player would read: sidebar, tab, menus, chat, titles.

    npm install                      # also runs patch.js
    meteus --profile full --offline --bind 127.0.0.1:25611 --drain-grace 0
    PORT=25611 node play/npcs.js 1.21.11
    PORT=25611 node play/bed.js 1.20.4,1.21.11
    PORT=25611 node play/swim.js 1.20.4,1.21.4,26.1

- `lib.js` the player and its screen, `act.js`/`path.js` bridging, fighting and walking, `hud.js` prints the
  screen, `trace.js` prints the moves around a reset by the server (`TRACE=1`).
- `patch.js` makes mineflayer move like the vanilla client (collisions, sprinting, using items, water). Without
  it the anticheat rightly resets the bots. A reset after it is a fault of the server or of the patch.
- `play/move.js` needs a server with `--profile dev` for its items and effects.
- `play/online.js` needs `session-server.js` and `cargo run -p meteus-server --example online_local`.
- mineflayer knows 1.20.4 to 1.21.11 and 26.1. Newer versions are covered by `client_matrix` and `schema` in
  `crates/meteus-server/tests` alone.
