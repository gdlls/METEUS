# Packet schemas for the independent decoder

`26.1.json` holds the clientbound packets of PrismarineJS minecraft-data `pc/26.1/protocol.json`
(MIT License), cut to the login, configuration and play states. The project has no newer schema,
so `26.2.json`, `26.3.json` and `26.4.json` are what changed since, written from the packet
rewriters of ViaVersion. `src/schema.rs` reads them; no code is shared with `mc-proto`.
