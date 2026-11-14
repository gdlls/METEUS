# Grim 송신 경로 빠른 분배 (자동 생성: `python tools/grim_audit.py`)

Grim과 PacketEvents의 송신(서버→클라이언트) 리스너는 전부 첫 줄에서 패킷 종류를 비교하고 다른 종류에는 아무것도 하지 않는다 (2026-11-14 전수 확인: Grim `onPacketSend` 구현 28개, PacketEvents `InternalPacketListener`·`InternalBukkitPacketListener`). 그래서 다음 두 가지는 동작을 바꾸지 않는다.

1. 아래 '참조 종류'에 없는 종류는 PacketEvents 이벤트를 만들지 않는다(누구도 그 종류를 비교 대상으로 갖지 않음).
2. 리스너·검사는 자기 클래스(상위 클래스 포함)가 이름을 쓰는 종류에만 부른다. 표에 없는 클래스는 항상 부른다. `CheckManagerListener`는 모든 이벤트를 검사들에 넘기므로 참조 종류 전체에 부른다.

확인 장치: `-Dmeteus.grim.verify=true`로 띄우면 빠른 분배를 쓰지 않고 전체를 부르되, 생략했을 리스너가 버퍼를 읽거나 취소·래퍼·사후 작업·트랜잭션을 건드리면 ERROR를 남긴다(`tests/run_all.py --verify`). 끄기: `-Dmeteus.grim.fast=false`.

## 참조 종류 (64개)

`ACKNOWLEDGE_BLOCK_CHANGES`, `ACKNOWLEDGE_PLAYER_DIGGING`, `ATTACH_ENTITY`, `BLOCK_ACTION`, `BLOCK_CHANGE`, `BUNDLE`, `CAMERA`, `CHANGE_GAME_STATE`, `CHUNK_BATCH_END`, `CHUNK_DATA`, `CLOSE_WINDOW`, `COMBAT_EVENT`, `CONFIGURATION_START`, `DEATH_COMBAT_EVENT`, `DESTROY_ENTITIES`, `ENTITY_ANIMATION`, `ENTITY_EFFECT`, `ENTITY_EQUIPMENT`, `ENTITY_METADATA`, `ENTITY_POSITION_SYNC`, `ENTITY_RELATIVE_MOVE`, `ENTITY_RELATIVE_MOVE_AND_ROTATION`, `ENTITY_ROTATION`, `ENTITY_STATUS`, `ENTITY_TELEPORT`, `ENTITY_VELOCITY`, `EXPLOSION`, `INITIALIZE_WORLD_BORDER`, `JOIN_GAME`, `KEEP_ALIVE`, `MAP_CHUNK_BULK`, `MULTI_BLOCK_CHANGE`, `OPEN_HORSE_WINDOW`, `OPEN_WINDOW`, `PING`, `PLAYER_ABILITIES`, `PLAYER_INFO`, `PLAYER_INFO_REMOVE`, `PLAYER_INFO_UPDATE`, `PLAYER_POSITION_AND_LOOK`, `PLAYER_ROTATION`, `REMOVE_ENTITY_EFFECT`, `RESPAWN`, `SET_COOLDOWN`, `SET_PASSENGERS`, `SET_PLAYER_INVENTORY`, `SET_SLOT`, `SPAWN_ENTITY`, `SPAWN_LIVING_ENTITY`, `SPAWN_PAINTING`, `SPAWN_PLAYER`, `TAGS`, `TEAMS`, `UNLOAD_CHUNK`, `UPDATE_ATTRIBUTES`, `UPDATE_HEALTH`, `USE_BED`, `VEHICLE_MOVE`, `WINDOW_CONFIRMATION`, `WINDOW_ITEMS`, `WORLD_BORDER`, `WORLD_BORDER_CENTER`, `WORLD_BORDER_LERP_SIZE`, `WORLD_BORDER_SIZE`

## 클래스별 종류 (32개 클래스)

| 클래스 | 종류 |
|---|---|
| `BadPacketsM` | CHANGE_GAME_STATE, COMBAT_EVENT, DEATH_COMBAT_EVENT |
| `BadPacketsO` | KEEP_ALIVE |
| `BadPacketsP` | OPEN_WINDOW |
| `CrashD` | OPEN_WINDOW |
| `Post` | ENTITY_ANIMATION |
| `PacketOrderP` | CHUNK_BATCH_END |
| `ExplosionHandler` | EXPLOSION |
| `KnockbackHandler` | ENTITY_VELOCITY |
| `BlockBreakCheck` |  |
| `PacketCheck` |  |
| `PostPredictionCheck` |  |
| `CheckManagerListener` | (참조 종류 전체) |
| `PacketBlockAction` | BLOCK_ACTION |
| `PacketChangeGameState` | CHANGE_GAME_STATE |
| `PacketEntityReplication` | ATTACH_ENTITY, DESTROY_ENTITIES, ENTITY_EFFECT, ENTITY_EQUIPMENT, ENTITY_METADATA, ENTITY_POSITION_SYNC, ENTITY_RELATIVE_MOVE, ENTITY_RELATIVE_MOVE_AND_ROTATION, ENTITY_ROTATION, ENTITY_STATUS, ENTITY_TELEPORT, OPEN_HORSE_WINDOW, OPEN_WINDOW, PING, PLAYER_INFO, PLAYER_INFO_REMOVE, PLAYER_INFO_UPDATE, REMOVE_ENTITY_EFFECT, SET_PASSENGERS, SET_SLOT, SPAWN_ENTITY, SPAWN_LIVING_ENTITY, SPAWN_PAINTING, SPAWN_PLAYER, UPDATE_ATTRIBUTES, WINDOW_CONFIRMATION, WINDOW_ITEMS |
| `PacketHidePlayerInfo` | PLAYER_INFO, PLAYER_INFO_UPDATE |
| `PacketPingListener` | PING, WINDOW_CONFIRMATION |
| `PacketPlayerAbilities` | PLAYER_ABILITIES |
| `PacketPlayerCooldown` | SET_COOLDOWN |
| `PacketPlayerJoinQuit` |  |
| `PacketPlayerRespawn` | JOIN_GAME, RESPAWN, UPDATE_HEALTH |
| `PacketSelfMetadataListener` | ENTITY_ANIMATION, ENTITY_METADATA, USE_BED |
| `PacketServerTags` | TAGS |
| `PacketServerTeleport` | PLAYER_POSITION_AND_LOOK, PLAYER_ROTATION, VEHICLE_MOVE |
| `PacketWorldBorder` | INITIALIZE_WORLD_BORDER, WORLD_BORDER, WORLD_BORDER_CENTER, WORLD_BORDER_LERP_SIZE, WORLD_BORDER_SIZE |
| `BasePacketWorldReader` | ACKNOWLEDGE_BLOCK_CHANGES, ACKNOWLEDGE_PLAYER_DIGGING, BLOCK_CHANGE, CHANGE_GAME_STATE, CHUNK_DATA, MAP_CHUNK_BULK, MULTI_BLOCK_CHANGE, UNLOAD_CHUNK |
| `PacketWorldReaderEight` | ACKNOWLEDGE_BLOCK_CHANGES, ACKNOWLEDGE_PLAYER_DIGGING, BLOCK_CHANGE, CHANGE_GAME_STATE, CHUNK_DATA, MAP_CHUNK_BULK, MULTI_BLOCK_CHANGE, UNLOAD_CHUNK |
| `PacketWorldReaderEighteen` | ACKNOWLEDGE_BLOCK_CHANGES, ACKNOWLEDGE_PLAYER_DIGGING, BLOCK_CHANGE, CHANGE_GAME_STATE, CHUNK_DATA, MAP_CHUNK_BULK, MULTI_BLOCK_CHANGE, UNLOAD_CHUNK |
| `CheckManager` |  |
| `CompensatedCameraEntity` | CAMERA |
| `CompensatedInventory` | CLOSE_WINDOW, OPEN_HORSE_WINDOW, OPEN_WINDOW, SET_PLAYER_INVENTORY, SET_SLOT, WINDOW_ITEMS |
| `TeamHandler` | TEAMS |

## 이벤트를 다른 곳에 넘기는 호출 (검토 대상)

- `ac.grim.grimac.events.packets.CheckManagerListener: player.checkManager.onPacketSend(event)`
- `ac.grim.grimac.events.packets.PacketEntityReplication: handleMountVehicle(event, vehicleID, new int[]{attachID})`
- `ac.grim.grimac.events.packets.PacketEntityReplication: handleMountVehicle(event, vehicleID, new int[]{})`
- `ac.grim.grimac.events.packets.PacketEntityReplication: handleMountVehicle(event, vehicleID, passengers)`
- `ac.grim.grimac.events.packets.worldreader.BasePacketWorldReader: handleBlockChange(player, event)`
- `ac.grim.grimac.events.packets.worldreader.BasePacketWorldReader: handleMapChunk(player, event)`
- `ac.grim.grimac.events.packets.worldreader.BasePacketWorldReader: handleMapChunkBulk(player, event)`
- `ac.grim.grimac.events.packets.worldreader.BasePacketWorldReader: handleMultiBlockChange(player, event)`
- `ac.grim.grimac.manager.CheckManager: check.onPacketSend(packet)`
