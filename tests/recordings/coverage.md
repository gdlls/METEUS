# Packet coverage of the Java network recordings

Generated 2026-11-24 by `tools/mitm/summarize.py` from %USERPROFILE%\meteus-runtime\recordings\2026-11-23 (53 recordings, 149,216 packets). Packet names: minecraft-data 3.115.
Counts are packets as decoded by the relay (direction: c2s = serverbound, s2c = clientbound).

| protocol | version | connections | packets | distinct ids seen | known ids | not seen |
|---:|---|---:|---:|---:|---:|---:|
| 765 | 1.20.4 | 2 | 1,219 | 78 | 201 | 124 |
| 769 | 1.21.4 | 2 | 1,111 | 84 | 235 | 152 |
| 770 | 1.21.5 | 2 | 1,141 | 84 | 237 | 154 |
| 771 | 1.21.6 | 2 | 1,184 | 84 | 243 | 160 |
| 772 | 1.21.8 | 2 | 1,185 | 84 | 243 | 160 |
| 774 | 1.21.11 | 43 | 143,376 | 127 | 250 | 124 |

## Protocol 765 (1.20.4)

2 connections, 1,219 packets, 78 distinct (state, direction, id).

| state | dir | id | name | count | bytes | compressed | scenarios |
|---|---|---:|---|---:|---:|---:|---:|
| handshake | c2s | 0x00 | set_protocol | 2 | 38 B | 0 | 1 |
| login | c2s | 0x00 | login_start | 2 | 51 B | 0 | 1 |
| login | c2s | 0x03 | login_acknowledged | 2 | 0 B | 0 | 1 |
| login | s2c | 0x02 | success | 2 | 53 B | 0 | 1 |
| login | s2c | 0x03 | compress | 2 | 4 B | 0 | 1 |
| configuration | c2s | 0x00 | settings | 2 | 26 B | 0 | 1 |
| configuration | c2s | 0x02 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | s2c | 0x00 | custom_payload | 2 | 92 B | 0 | 1 |
| configuration | s2c | 0x02 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | s2c | 0x05 | registry_data | 2 | 72.5 KB | 2 | 1 |
| configuration | s2c | 0x08 | feature_flags | 2 | 160 B | 0 | 1 |
| configuration | s2c | 0x09 | tags | 2 | 56.4 KB | 2 | 1 |
| play | c2s | 0x00 | teleport_confirm | 4 | 4 B | 0 | 1 |
| play | c2s | 0x04 | chat_command | 1 | 27 B | 0 | 1 |
| play | c2s | 0x09 | settings | 2 | 26 B | 0 | 1 |
| play | c2s | 0x0e | close_window | 1 | 1 B | 0 | 1 |
| play | c2s | 0x10 | custom_payload | 2 | 48 B | 0 | 1 |
| play | c2s | 0x15 | keep_alive | 3 | 24 B | 0 | 1 |
| play | c2s | 0x17 | position | 16 | 400 B | 0 | 1 |
| play | c2s | 0x18 | position_look | 5 | 165 B | 0 | 1 |
| play | c2s | 0x1a | flying | 2 | 2 B | 0 | 1 |
| play | c2s | 0x24 | pong | 4 | 16 B | 0 | 1 |
| play | c2s | 0x2c | held_item_slot | 2 | 4 B | 0 | 1 |
| play | s2c | 0x00 | bundle_delimiter | 158 | 0 B | 0 | 1 |
| play | s2c | 0x01 | spawn_entity | 95 | 4.9 KB | 0 | 1 |
| play | s2c | 0x0b | difficulty | 3 | 6 B | 0 | 1 |
| play | s2c | 0x0f | clear_titles | 2 | 2 B | 0 | 1 |
| play | s2c | 0x11 | declare_commands | 5 | 9.6 KB | 5 | 1 |
| play | s2c | 0x12 | close_window | 2 | 2 B | 0 | 1 |
| play | s2c | 0x13 | window_items | 8 | 15.7 KB | 3 | 1 |
| play | s2c | 0x15 | set_slot | 145 | 2.5 KB | 3 | 1 |
| play | s2c | 0x16 | set_cooldown | 10 | 30 B | 0 | 1 |
| play | s2c | 0x18 | custom_payload | 2 | 194 B | 0 | 1 |
| play | s2c | 0x1d | entity_status | 4 | 20 B | 0 | 1 |
| play | s2c | 0x20 | game_state_change | 8 | 40 B | 0 | 1 |
| play | s2c | 0x23 | initialize_world_border | 5 | 200 B | 0 | 1 |
| play | s2c | 0x24 | keep_alive | 3 | 24 B | 0 | 1 |
| play | s2c | 0x25 | map_chunk | 169 | 4.2 MB | 169 | 1 |
| play | s2c | 0x29 | login | 2 | 280 B | 0 | 1 |
| play | s2c | 0x2c | rel_entity_move | 2 | 16 B | 0 | 1 |
| play | s2c | 0x31 | open_window | 2 | 127 B | 0 | 1 |
| play | s2c | 0x33 | ping | 4 | 16 B | 0 | 1 |
| play | s2c | 0x36 | abilities | 9 | 81 B | 0 | 1 |
| play | s2c | 0x3b | player_remove | 20 | 340 B | 0 | 1 |
| play | s2c | 0x3c | player_info | 56 | 28.5 KB | 22 | 1 |
| play | s2c | 0x3e | position | 4 | 136 B | 0 | 1 |
| play | s2c | 0x3f | unlock_recipes | 2 | 3.5 KB | 2 | 1 |
| play | s2c | 0x40 | entity_destroy | 20 | 48 B | 0 | 1 |
| play | s2c | 0x45 | respawn | 1 | 42 B | 0 | 1 |
| play | s2c | 0x46 | entity_head_rotation | 20 | 48 B | 0 | 1 |
| play | s2c | 0x49 | server_data | 2 | 850 B | 2 | 1 |
| play | s2c | 0x4a | action_bar | 1 | 119 B | 0 | 1 |
| play | s2c | 0x51 | held_item_slot | 3 | 3 B | 0 | 1 |
| play | s2c | 0x52 | update_view_position | 3 | 14 B | 0 | 1 |
| play | s2c | 0x53 | update_view_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x54 | spawn_position | 5 | 60 B | 0 | 1 |
| play | s2c | 0x55 | scoreboard_display_objective | 2 | 12 B | 0 | 1 |
| play | s2c | 0x56 | entity_metadata | 147 | 18.6 KB | 12 | 1 |
| play | s2c | 0x58 | entity_velocity | 5 | 38 B | 0 | 1 |
| play | s2c | 0x5a | experience | 2 | 12 B | 0 | 1 |
| play | s2c | 0x5b | update_health | 3 | 27 B | 0 | 1 |
| play | s2c | 0x5c | scoreboard_objective | 2 | 427 B | 0 | 1 |
| play | s2c | 0x5e | teams | 54 | 9.6 KB | 12 | 1 |
| play | s2c | 0x5f | scoreboard_score | 24 | 1.7 KB | 0 | 1 |
| play | s2c | 0x60 | simulation_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x61 | set_title_subtitle | 1 | 34 B | 0 | 1 |
| play | s2c | 0x62 | update_time | 8 | 128 B | 0 | 1 |
| play | s2c | 0x63 | set_title_text | 1 | 48 B | 0 | 1 |
| play | s2c | 0x64 | set_title_time | 1 | 12 B | 0 | 1 |
| play | s2c | 0x66 | sound_effect | 2 | 62 B | 0 | 1 |
| play | s2c | 0x69 | system_chat | 2 | 845 B | 1 | 1 |
| play | s2c | 0x6a | playerlist_header | 7 | 3.7 KB | 5 | 1 |
| play | s2c | 0x6d | entity_teleport | 75 | 2.1 KB | 0 | 1 |
| play | s2c | 0x6e | set_ticking_state | 5 | 25 B | 0 | 1 |
| play | s2c | 0x6f | step_tick | 5 | 5 B | 0 | 1 |
| play | s2c | 0x71 | entity_update_attributes | 22 | 821 B | 0 | 1 |
| play | s2c | 0x72 | entity_effect | 4 | 32 B | 0 | 1 |
| play | s2c | 0x73 | declare_recipes | 2 | 23.4 KB | 2 | 1 |

Never seen:

- **status c2s** (2): 0x00 ping_start, 0x01 ping
- **status s2c** (2): 0x00 server_info, 0x01 ping
- **login c2s** (2): 0x01 encryption_begin, 0x02 login_plugin_response
- **login s2c** (3): 0x00 disconnect, 0x01 encryption_begin, 0x04 login_plugin_request
- **configuration c2s** (4): 0x01 custom_payload, 0x03 keep_alive, 0x04 pong, 0x05 resource_pack_receive
- **configuration s2c** (5): 0x01 disconnect, 0x03 keep_alive, 0x04 ping, 0x06 remove_resource_pack, 0x07 add_resource_pack
- **play c2s** (44): 0x01 query_block_nbt, 0x02 set_difficulty, 0x03 message_acknowledgement, 0x05 chat_message, 0x06 chat_session_update, 0x07 chunk_batch_received, 0x08 client_command, 0x0a tab_complete, 0x0b configuration_acknowledged, 0x0c enchant_item, 0x0d window_click, 0x0f set_slot_state, 0x11 edit_book, 0x12 query_entity_nbt, 0x13 use_entity, 0x14 generate_structure, 0x16 lock_difficulty, 0x19 look, 0x1b vehicle_move, 0x1c steer_boat, 0x1d pick_item, 0x1e ping_request, 0x1f craft_recipe_request, 0x20 abilities, 0x21 block_dig, 0x22 entity_action, 0x23 steer_vehicle, 0x25 recipe_book, 0x26 displayed_recipe, 0x27 name_item, 0x28 resource_pack_receive, 0x29 advancement_tab, 0x2a select_trade, 0x2b set_beacon_effect, 0x2d update_command_block, 0x2e update_command_block_minecart, 0x2f set_creative_slot, 0x30 update_jigsaw_block, 0x31 update_structure_block, 0x32 update_sign, 0x33 arm_animation, 0x34 spectate, 0x35 block_place, 0x36 use_item
- **play s2c** (62): 0x02 spawn_entity_experience_orb, 0x03 animation, 0x04 statistics, 0x05 acknowledge_player_digging, 0x06 block_break_animation, 0x07 tile_entity_data, 0x08 block_action, 0x09 block_change, 0x0a boss_bar, 0x0c chunk_batch_finished, 0x0d chunk_batch_start, 0x0e chunk_biomes, 0x10 tab_complete, 0x14 craft_progress_bar, 0x17 chat_suggestions, 0x19 damage_event, 0x1a hide_message, 0x1b kick_disconnect, 0x1c profileless_chat, 0x1e explosion, 0x1f unload_chunk, 0x21 open_horse_window, 0x22 hurt_animation, 0x26 world_event, 0x27 world_particles, 0x28 update_light, 0x2a map, 0x2b trade_list, 0x2d entity_move_look, 0x2e entity_look, 0x2f vehicle_move, 0x30 open_book, 0x32 open_sign_entity, 0x34 ping_response, 0x35 craft_recipe_response, 0x37 player_chat, 0x38 end_combat_event, 0x39 enter_combat_event, 0x3a death_combat_event, 0x3d face_player, 0x41 remove_entity_effect, 0x42 reset_score, 0x43 remove_resource_pack, 0x44 add_resource_pack, 0x47 multi_block_change, 0x48 select_advancement_tab, 0x4b world_border_center, 0x4c world_border_lerp_size, 0x4d world_border_size, 0x4e world_border_warning_delay, 0x4f world_border_warning_reach, 0x50 camera, 0x57 attach_entity, 0x59 entity_equipment, 0x5d set_passengers, 0x65 entity_sound_effect, 0x67 start_configuration, 0x68 stop_sound, 0x6b nbt_query_response, 0x6c collect, 0x70 advancements, 0x74 tags

## Protocol 769 (1.21.4)

2 connections, 1,111 packets, 84 distinct (state, direction, id).

| state | dir | id | name | count | bytes | compressed | scenarios |
|---|---|---:|---|---:|---:|---:|---:|
| handshake | c2s | 0x00 | set_protocol | 2 | 38 B | 0 | 1 |
| login | c2s | 0x00 | login_start | 2 | 51 B | 0 | 1 |
| login | c2s | 0x03 | login_acknowledged | 2 | 0 B | 0 | 1 |
| login | s2c | 0x02 | success | 2 | 53 B | 0 | 1 |
| login | s2c | 0x03 | compress | 2 | 4 B | 0 | 1 |
| configuration | c2s | 0x00 | settings | 2 | 28 B | 0 | 1 |
| configuration | c2s | 0x03 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | c2s | 0x07 | select_known_packs | 2 | 2 B | 0 | 1 |
| configuration | s2c | 0x01 | custom_payload | 2 | 92 B | 0 | 1 |
| configuration | s2c | 0x03 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | s2c | 0x07 | registry_data | 24 | 168.4 KB | 24 | 1 |
| configuration | s2c | 0x0c | feature_flags | 2 | 38 B | 0 | 1 |
| configuration | s2c | 0x0d | tags | 2 | 56.8 KB | 2 | 1 |
| configuration | s2c | 0x0e | select_known_packs | 2 | 48 B | 0 | 1 |
| play | c2s | 0x00 | teleport_confirm | 4 | 4 B | 0 | 1 |
| play | c2s | 0x05 | chat_command | 1 | 6 B | 0 | 1 |
| play | c2s | 0x0c | settings | 2 | 28 B | 0 | 1 |
| play | c2s | 0x11 | close_window | 1 | 1 B | 0 | 1 |
| play | c2s | 0x14 | custom_payload | 2 | 48 B | 0 | 1 |
| play | c2s | 0x1a | keep_alive | 3 | 24 B | 0 | 1 |
| play | c2s | 0x1c | position | 15 | 375 B | 0 | 1 |
| play | c2s | 0x1d | position_look | 5 | 165 B | 0 | 1 |
| play | c2s | 0x1f | flying | 2 | 2 B | 0 | 1 |
| play | c2s | 0x2a | player_loaded | 3 | 0 B | 0 | 1 |
| play | c2s | 0x2b | pong | 16 | 64 B | 0 | 1 |
| play | c2s | 0x33 | held_item_slot | 2 | 4 B | 0 | 1 |
| play | s2c | 0x00 | bundle_delimiter | 118 | 0 B | 0 | 1 |
| play | s2c | 0x01 | spawn_entity | 75 | 3.9 KB | 0 | 1 |
| play | s2c | 0x0b | difficulty | 3 | 6 B | 0 | 1 |
| play | s2c | 0x0f | clear_titles | 2 | 2 B | 0 | 1 |
| play | s2c | 0x11 | declare_commands | 5 | 9.6 KB | 5 | 1 |
| play | s2c | 0x12 | close_window | 2 | 2 B | 0 | 1 |
| play | s2c | 0x13 | window_items | 8 | 9.0 KB | 3 | 1 |
| play | s2c | 0x15 | set_slot | 137 | 1.7 KB | 3 | 1 |
| play | s2c | 0x17 | set_cooldown | 10 | 222 B | 0 | 1 |
| play | s2c | 0x19 | custom_payload | 2 | 194 B | 0 | 1 |
| play | s2c | 0x1f | entity_status | 4 | 20 B | 0 | 1 |
| play | s2c | 0x20 | sync_entity_position | 59 | 3.4 KB | 0 | 1 |
| play | s2c | 0x23 | game_state_change | 8 | 40 B | 0 | 1 |
| play | s2c | 0x26 | initialize_world_border | 5 | 200 B | 0 | 1 |
| play | s2c | 0x27 | keep_alive | 3 | 24 B | 0 | 1 |
| play | s2c | 0x28 | map_chunk | 155 | 3.9 MB | 155 | 1 |
| play | s2c | 0x2c | login | 2 | 270 B | 0 | 1 |
| play | s2c | 0x2f | rel_entity_move | 20 | 160 B | 0 | 1 |
| play | s2c | 0x35 | open_window | 2 | 127 B | 0 | 1 |
| play | s2c | 0x37 | ping | 16 | 64 B | 0 | 1 |
| play | s2c | 0x3a | abilities | 9 | 81 B | 0 | 1 |
| play | s2c | 0x3f | player_remove | 16 | 272 B | 0 | 1 |
| play | s2c | 0x40 | player_info | 53 | 23.8 KB | 19 | 1 |
| play | s2c | 0x42 | position | 4 | 244 B | 0 | 1 |
| play | s2c | 0x44 | recipe_book_add | 2 | 4 B | 0 | 1 |
| play | s2c | 0x46 | recipe_book_settings | 2 | 16 B | 0 | 1 |
| play | s2c | 0x47 | entity_destroy | 16 | 36 B | 0 | 1 |
| play | s2c | 0x4c | respawn | 1 | 38 B | 0 | 1 |
| play | s2c | 0x4d | entity_head_rotation | 16 | 36 B | 0 | 1 |
| play | s2c | 0x50 | server_data | 2 | 848 B | 2 | 1 |
| play | s2c | 0x51 | action_bar | 1 | 119 B | 0 | 1 |
| play | s2c | 0x58 | update_view_position | 3 | 14 B | 0 | 1 |
| play | s2c | 0x59 | update_view_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x5a | set_cursor_item | 2 | 2 B | 0 | 1 |
| play | s2c | 0x5b | spawn_position | 5 | 60 B | 0 | 1 |
| play | s2c | 0x5c | scoreboard_display_objective | 2 | 12 B | 0 | 1 |
| play | s2c | 0x5d | entity_metadata | 79 | 13.9 KB | 10 | 1 |
| play | s2c | 0x5f | entity_velocity | 1 | 8 B | 0 | 1 |
| play | s2c | 0x61 | experience | 2 | 12 B | 0 | 1 |
| play | s2c | 0x62 | update_health | 3 | 27 B | 0 | 1 |
| play | s2c | 0x63 | held_item_slot | 3 | 3 B | 0 | 1 |
| play | s2c | 0x64 | scoreboard_objective | 2 | 427 B | 0 | 1 |
| play | s2c | 0x66 | set_player_inventory | 6 | 12 B | 0 | 1 |
| play | s2c | 0x67 | teams | 51 | 10.1 KB | 13 | 1 |
| play | s2c | 0x68 | scoreboard_score | 24 | 1.7 KB | 0 | 1 |
| play | s2c | 0x69 | simulation_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x6a | set_title_subtitle | 1 | 34 B | 0 | 1 |
| play | s2c | 0x6b | update_time | 9 | 153 B | 0 | 1 |
| play | s2c | 0x6c | set_title_text | 1 | 48 B | 0 | 1 |
| play | s2c | 0x6d | set_title_time | 1 | 12 B | 0 | 1 |
| play | s2c | 0x6f | sound_effect | 2 | 62 B | 0 | 1 |
| play | s2c | 0x73 | system_chat | 2 | 845 B | 1 | 1 |
| play | s2c | 0x74 | playerlist_header | 6 | 3.0 KB | 4 | 1 |
| play | s2c | 0x78 | set_ticking_state | 5 | 25 B | 0 | 1 |
| play | s2c | 0x79 | step_tick | 5 | 5 B | 0 | 1 |
| play | s2c | 0x7c | entity_update_attributes | 22 | 365 B | 0 | 1 |
| play | s2c | 0x7d | entity_effect | 4 | 28 B | 0 | 1 |
| play | s2c | 0x7e | declare_recipes | 2 | 5.5 KB | 2 | 1 |

Never seen:

- **status c2s** (2): 0x00 ping_start, 0x01 ping
- **status s2c** (2): 0x00 server_info, 0x01 ping
- **login c2s** (3): 0x01 encryption_begin, 0x02 login_plugin_response, 0x04 cookie_response
- **login s2c** (4): 0x00 disconnect, 0x01 encryption_begin, 0x04 login_plugin_request, 0x05 cookie_request
- **configuration c2s** (7): 0x01 cookie_response, 0x02 custom_payload, 0x04 keep_alive, 0x05 pong, 0x06 resource_pack_receive, 0x08 custom_report_details, 0x09 server_links
- **configuration s2c** (11): 0x00 cookie_request, 0x02 disconnect, 0x04 keep_alive, 0x05 ping, 0x06 reset_chat, 0x08 remove_resource_pack, 0x09 add_resource_pack, 0x0a store_cookie, 0x0b transfer, 0x0f custom_report_details, 0x10 server_links
- **play c2s** (50): 0x01 query_block_nbt, 0x02 select_bundle_item, 0x03 set_difficulty, 0x04 message_acknowledgement, 0x06 chat_command_signed, 0x07 chat_message, 0x08 chat_session_update, 0x09 chunk_batch_received, 0x0a client_command, 0x0b tick_end, 0x0d tab_complete, 0x0e configuration_acknowledged, 0x0f enchant_item, 0x10 window_click, 0x12 set_slot_state, 0x13 cookie_response, 0x15 debug_sample_subscription, 0x16 edit_book, 0x17 query_entity_nbt, 0x18 use_entity, 0x19 generate_structure, 0x1b lock_difficulty, 0x1e look, 0x20 vehicle_move, 0x21 steer_boat, 0x22 pick_item_from_block, 0x23 pick_item_from_entity, 0x24 ping_request, 0x25 craft_recipe_request, 0x26 abilities, 0x27 block_dig, 0x28 entity_action, 0x29 player_input, 0x2c recipe_book, 0x2d displayed_recipe, 0x2e name_item, 0x2f resource_pack_receive, 0x30 advancement_tab, 0x31 select_trade, 0x32 set_beacon_effect, 0x34 update_command_block, 0x35 update_command_block_minecart, 0x36 set_creative_slot, 0x37 update_jigsaw_block, 0x38 update_structure_block, 0x39 update_sign, 0x3a arm_animation, 0x3b spectate, 0x3c block_place, 0x3d use_item
- **play s2c** (73): 0x02 spawn_entity_experience_orb, 0x03 animation, 0x04 statistics, 0x05 acknowledge_player_digging, 0x06 block_break_animation, 0x07 tile_entity_data, 0x08 block_action, 0x09 block_change, 0x0a boss_bar, 0x0c chunk_batch_finished, 0x0d chunk_batch_start, 0x0e chunk_biomes, 0x10 tab_complete, 0x14 craft_progress_bar, 0x16 cookie_request, 0x18 chat_suggestions, 0x1a damage_event, 0x1b debug_sample, 0x1c hide_message, 0x1d kick_disconnect, 0x1e profileless_chat, 0x21 explosion, 0x22 unload_chunk, 0x24 open_horse_window, 0x25 hurt_animation, 0x29 world_event, 0x2a world_particles, 0x2b update_light, 0x2d map, 0x2e trade_list, 0x30 entity_move_look, 0x31 move_minecart, 0x32 entity_look, 0x33 vehicle_move, 0x34 open_book, 0x36 open_sign_entity, 0x38 ping_response, 0x39 craft_recipe_response, 0x3b player_chat, 0x3c end_combat_event, 0x3d enter_combat_event, 0x3e death_combat_event, 0x41 face_player, 0x43 player_rotation, 0x45 recipe_book_remove, 0x48 remove_entity_effect, 0x49 reset_score, 0x4a remove_resource_pack, 0x4b add_resource_pack, 0x4e multi_block_change, 0x4f select_advancement_tab, 0x52 world_border_center, 0x53 world_border_lerp_size, 0x54 world_border_size, 0x55 world_border_warning_delay, 0x56 world_border_warning_reach, 0x57 camera, 0x5e attach_entity, 0x60 entity_equipment, 0x65 set_passengers, 0x6e entity_sound_effect, 0x70 start_configuration, 0x71 stop_sound, 0x72 store_cookie, 0x75 nbt_query_response, 0x76 collect, 0x77 entity_teleport, 0x7a transfer, 0x7b advancements, 0x7f tags, 0x80 set_projectile_power, 0x81 custom_report_details, 0x82 server_links

## Protocol 770 (1.21.5)

2 connections, 1,141 packets, 84 distinct (state, direction, id).

| state | dir | id | name | count | bytes | compressed | scenarios |
|---|---|---:|---|---:|---:|---:|---:|
| handshake | c2s | 0x00 | set_protocol | 2 | 38 B | 0 | 1 |
| login | c2s | 0x00 | login_start | 2 | 51 B | 0 | 1 |
| login | c2s | 0x03 | login_acknowledged | 2 | 0 B | 0 | 1 |
| login | s2c | 0x02 | success | 2 | 53 B | 0 | 1 |
| login | s2c | 0x03 | compress | 2 | 4 B | 0 | 1 |
| configuration | c2s | 0x00 | settings | 2 | 28 B | 0 | 1 |
| configuration | c2s | 0x03 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | c2s | 0x07 | select_known_packs | 2 | 2 B | 0 | 1 |
| configuration | s2c | 0x01 | custom_payload | 2 | 92 B | 0 | 1 |
| configuration | s2c | 0x03 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | s2c | 0x07 | registry_data | 40 | 174.5 KB | 30 | 1 |
| configuration | s2c | 0x0c | feature_flags | 2 | 38 B | 0 | 1 |
| configuration | s2c | 0x0d | tags | 2 | 56.9 KB | 2 | 1 |
| configuration | s2c | 0x0e | select_known_packs | 2 | 48 B | 0 | 1 |
| play | c2s | 0x00 | teleport_confirm | 4 | 4 B | 0 | 1 |
| play | c2s | 0x05 | chat_command | 1 | 6 B | 0 | 1 |
| play | c2s | 0x0c | settings | 2 | 28 B | 0 | 1 |
| play | c2s | 0x11 | close_window | 1 | 1 B | 0 | 1 |
| play | c2s | 0x14 | custom_payload | 2 | 48 B | 0 | 1 |
| play | c2s | 0x1a | keep_alive | 3 | 24 B | 0 | 1 |
| play | c2s | 0x1c | position | 14 | 350 B | 0 | 1 |
| play | c2s | 0x1d | position_look | 5 | 165 B | 0 | 1 |
| play | c2s | 0x1f | flying | 2 | 2 B | 0 | 1 |
| play | c2s | 0x2a | player_loaded | 3 | 0 B | 0 | 1 |
| play | c2s | 0x2b | pong | 16 | 64 B | 0 | 1 |
| play | c2s | 0x33 | held_item_slot | 2 | 4 B | 0 | 1 |
| play | s2c | 0x00 | bundle_delimiter | 118 | 0 B | 0 | 1 |
| play | s2c | 0x01 | spawn_entity | 75 | 3.9 KB | 0 | 1 |
| play | s2c | 0x0a | difficulty | 3 | 6 B | 0 | 1 |
| play | s2c | 0x0e | clear_titles | 2 | 2 B | 0 | 1 |
| play | s2c | 0x10 | declare_commands | 5 | 9.6 KB | 5 | 1 |
| play | s2c | 0x11 | close_window | 2 | 2 B | 0 | 1 |
| play | s2c | 0x12 | window_items | 8 | 4.7 KB | 3 | 1 |
| play | s2c | 0x14 | set_slot | 137 | 1.4 KB | 1 | 1 |
| play | s2c | 0x16 | set_cooldown | 10 | 222 B | 0 | 1 |
| play | s2c | 0x18 | custom_payload | 2 | 194 B | 0 | 1 |
| play | s2c | 0x1e | entity_status | 4 | 20 B | 0 | 1 |
| play | s2c | 0x1f | sync_entity_position | 59 | 3.4 KB | 0 | 1 |
| play | s2c | 0x22 | game_state_change | 8 | 40 B | 0 | 1 |
| play | s2c | 0x25 | initialize_world_border | 5 | 200 B | 0 | 1 |
| play | s2c | 0x26 | keep_alive | 3 | 24 B | 0 | 1 |
| play | s2c | 0x27 | map_chunk | 158 | 4.0 MB | 158 | 1 |
| play | s2c | 0x2b | login | 2 | 270 B | 0 | 1 |
| play | s2c | 0x2e | rel_entity_move | 33 | 276 B | 0 | 1 |
| play | s2c | 0x34 | open_window | 2 | 127 B | 0 | 1 |
| play | s2c | 0x36 | ping | 16 | 64 B | 0 | 1 |
| play | s2c | 0x39 | abilities | 9 | 81 B | 0 | 1 |
| play | s2c | 0x3e | player_remove | 16 | 272 B | 0 | 1 |
| play | s2c | 0x3f | player_info | 53 | 23.8 KB | 19 | 1 |
| play | s2c | 0x41 | position | 4 | 244 B | 0 | 1 |
| play | s2c | 0x43 | recipe_book_add | 2 | 4 B | 0 | 1 |
| play | s2c | 0x45 | recipe_book_settings | 2 | 16 B | 0 | 1 |
| play | s2c | 0x46 | entity_destroy | 16 | 36 B | 0 | 1 |
| play | s2c | 0x4b | respawn | 1 | 38 B | 0 | 1 |
| play | s2c | 0x4c | entity_head_rotation | 16 | 36 B | 0 | 1 |
| play | s2c | 0x4f | server_data | 2 | 848 B | 2 | 1 |
| play | s2c | 0x50 | action_bar | 1 | 119 B | 0 | 1 |
| play | s2c | 0x57 | update_view_position | 3 | 14 B | 0 | 1 |
| play | s2c | 0x58 | update_view_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x59 | set_cursor_item | 2 | 2 B | 0 | 1 |
| play | s2c | 0x5a | spawn_position | 5 | 60 B | 0 | 1 |
| play | s2c | 0x5b | scoreboard_display_objective | 2 | 12 B | 0 | 1 |
| play | s2c | 0x5c | entity_metadata | 79 | 13.9 KB | 10 | 1 |
| play | s2c | 0x5e | entity_velocity | 1 | 8 B | 0 | 1 |
| play | s2c | 0x60 | experience | 2 | 12 B | 0 | 1 |
| play | s2c | 0x61 | update_health | 3 | 27 B | 0 | 1 |
| play | s2c | 0x62 | held_item_slot | 3 | 3 B | 0 | 1 |
| play | s2c | 0x63 | scoreboard_objective | 2 | 427 B | 0 | 1 |
| play | s2c | 0x65 | set_player_inventory | 6 | 12 B | 0 | 1 |
| play | s2c | 0x66 | teams | 51 | 9.5 KB | 13 | 1 |
| play | s2c | 0x67 | scoreboard_score | 24 | 1.7 KB | 0 | 1 |
| play | s2c | 0x68 | simulation_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x69 | set_title_subtitle | 1 | 34 B | 0 | 1 |
| play | s2c | 0x6a | update_time | 8 | 136 B | 0 | 1 |
| play | s2c | 0x6b | set_title_text | 1 | 48 B | 0 | 1 |
| play | s2c | 0x6c | set_title_time | 1 | 12 B | 0 | 1 |
| play | s2c | 0x6e | sound_effect | 2 | 62 B | 0 | 1 |
| play | s2c | 0x72 | system_chat | 2 | 845 B | 1 | 1 |
| play | s2c | 0x73 | playerlist_header | 6 | 3.0 KB | 4 | 1 |
| play | s2c | 0x78 | set_ticking_state | 5 | 25 B | 0 | 1 |
| play | s2c | 0x79 | step_tick | 5 | 5 B | 0 | 1 |
| play | s2c | 0x7c | entity_update_attributes | 22 | 365 B | 0 | 1 |
| play | s2c | 0x7d | entity_effect | 4 | 28 B | 0 | 1 |
| play | s2c | 0x7e | declare_recipes | 2 | 5.5 KB | 2 | 1 |

Never seen:

- **status c2s** (2): 0x00 ping_start, 0x01 ping
- **status s2c** (2): 0x00 server_info, 0x01 ping
- **login c2s** (3): 0x01 encryption_begin, 0x02 login_plugin_response, 0x04 cookie_response
- **login s2c** (4): 0x00 disconnect, 0x01 encryption_begin, 0x04 login_plugin_request, 0x05 cookie_request
- **configuration c2s** (7): 0x01 cookie_response, 0x02 custom_payload, 0x04 keep_alive, 0x05 pong, 0x06 resource_pack_receive, 0x08 custom_report_details, 0x09 server_links
- **configuration s2c** (11): 0x00 cookie_request, 0x02 disconnect, 0x04 keep_alive, 0x05 ping, 0x06 reset_chat, 0x08 remove_resource_pack, 0x09 add_resource_pack, 0x0a store_cookie, 0x0b transfer, 0x0f custom_report_details, 0x10 server_links
- **play c2s** (52): 0x01 query_block_nbt, 0x02 select_bundle_item, 0x03 set_difficulty, 0x04 message_acknowledgement, 0x06 chat_command_signed, 0x07 chat_message, 0x08 chat_session_update, 0x09 chunk_batch_received, 0x0a client_command, 0x0b tick_end, 0x0d tab_complete, 0x0e configuration_acknowledged, 0x0f enchant_item, 0x10 window_click, 0x12 set_slot_state, 0x13 cookie_response, 0x15 debug_sample_subscription, 0x16 edit_book, 0x17 query_entity_nbt, 0x18 use_entity, 0x19 generate_structure, 0x1b lock_difficulty, 0x1e look, 0x20 vehicle_move, 0x21 steer_boat, 0x22 pick_item_from_block, 0x23 pick_item_from_entity, 0x24 ping_request, 0x25 craft_recipe_request, 0x26 abilities, 0x27 block_dig, 0x28 entity_action, 0x29 player_input, 0x2c recipe_book, 0x2d displayed_recipe, 0x2e name_item, 0x2f resource_pack_receive, 0x30 advancement_tab, 0x31 select_trade, 0x32 set_beacon_effect, 0x34 update_command_block, 0x35 update_command_block_minecart, 0x36 set_creative_slot, 0x37 update_jigsaw_block, 0x38 update_structure_block, 0x39 set_test_block, 0x3a update_sign, 0x3b arm_animation, 0x3c test_instance_block_action, 0x3d spectate, 0x3e block_place, 0x3f use_item
- **play s2c** (73): 0x02 animation, 0x03 statistics, 0x04 acknowledge_player_digging, 0x05 block_break_animation, 0x06 tile_entity_data, 0x07 block_action, 0x08 block_change, 0x09 boss_bar, 0x0b chunk_batch_finished, 0x0c chunk_batch_start, 0x0d chunk_biomes, 0x0f tab_complete, 0x13 craft_progress_bar, 0x15 cookie_request, 0x17 chat_suggestions, 0x19 damage_event, 0x1a debug_sample, 0x1b hide_message, 0x1c kick_disconnect, 0x1d profileless_chat, 0x20 explosion, 0x21 unload_chunk, 0x23 open_horse_window, 0x24 hurt_animation, 0x28 world_event, 0x29 world_particles, 0x2a update_light, 0x2c map, 0x2d trade_list, 0x2f entity_move_look, 0x30 move_minecart, 0x31 entity_look, 0x32 vehicle_move, 0x33 open_book, 0x35 open_sign_entity, 0x37 ping_response, 0x38 craft_recipe_response, 0x3a player_chat, 0x3b end_combat_event, 0x3c enter_combat_event, 0x3d death_combat_event, 0x40 face_player, 0x42 player_rotation, 0x44 recipe_book_remove, 0x47 remove_entity_effect, 0x48 reset_score, 0x49 remove_resource_pack, 0x4a add_resource_pack, 0x4d multi_block_change, 0x4e select_advancement_tab, 0x51 world_border_center, 0x52 world_border_lerp_size, 0x53 world_border_size, 0x54 world_border_warning_delay, 0x55 world_border_warning_reach, 0x56 camera, 0x5d attach_entity, 0x5f entity_equipment, 0x64 set_passengers, 0x6d entity_sound_effect, 0x6f start_configuration, 0x70 stop_sound, 0x71 store_cookie, 0x74 nbt_query_response, 0x75 collect, 0x76 entity_teleport, 0x77 test_instance_block_status, 0x7a transfer, 0x7b advancements, 0x7f tags, 0x80 set_projectile_power, 0x81 custom_report_details, 0x82 server_links

## Protocol 771 (1.21.6)

2 connections, 1,184 packets, 84 distinct (state, direction, id).

| state | dir | id | name | count | bytes | compressed | scenarios |
|---|---|---:|---|---:|---:|---:|---:|
| handshake | c2s | 0x00 | set_protocol | 2 | 38 B | 0 | 1 |
| login | c2s | 0x00 | login_start | 2 | 51 B | 0 | 1 |
| login | c2s | 0x03 | login_acknowledged | 2 | 0 B | 0 | 1 |
| login | s2c | 0x02 | success | 2 | 53 B | 0 | 1 |
| login | s2c | 0x03 | compress | 2 | 4 B | 0 | 1 |
| configuration | c2s | 0x00 | settings | 2 | 28 B | 0 | 1 |
| configuration | c2s | 0x03 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | c2s | 0x07 | select_known_packs | 2 | 2 B | 0 | 1 |
| configuration | s2c | 0x01 | custom_payload | 2 | 92 B | 0 | 1 |
| configuration | s2c | 0x03 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | s2c | 0x07 | registry_data | 42 | 176.2 KB | 32 | 1 |
| configuration | s2c | 0x0c | feature_flags | 2 | 38 B | 0 | 1 |
| configuration | s2c | 0x0d | tags | 2 | 57.1 KB | 2 | 1 |
| configuration | s2c | 0x0e | select_known_packs | 2 | 48 B | 0 | 1 |
| play | c2s | 0x00 | teleport_confirm | 4 | 4 B | 0 | 1 |
| play | c2s | 0x06 | chat_command | 1 | 6 B | 0 | 1 |
| play | c2s | 0x0d | settings | 2 | 28 B | 0 | 1 |
| play | c2s | 0x15 | custom_payload | 2 | 48 B | 0 | 1 |
| play | c2s | 0x1b | keep_alive | 3 | 24 B | 0 | 1 |
| play | c2s | 0x1d | position | 14 | 350 B | 0 | 1 |
| play | c2s | 0x1e | position_look | 5 | 165 B | 0 | 1 |
| play | c2s | 0x20 | flying | 2 | 2 B | 0 | 1 |
| play | c2s | 0x2b | player_loaded | 3 | 0 B | 0 | 1 |
| play | c2s | 0x2c | pong | 16 | 64 B | 0 | 1 |
| play | c2s | 0x34 | held_item_slot | 2 | 4 B | 0 | 1 |
| play | s2c | 0x00 | bundle_delimiter | 150 | 0 B | 0 | 1 |
| play | s2c | 0x01 | spawn_entity | 91 | 4.7 KB | 0 | 1 |
| play | s2c | 0x0a | difficulty | 3 | 6 B | 0 | 1 |
| play | s2c | 0x0e | clear_titles | 2 | 2 B | 0 | 1 |
| play | s2c | 0x10 | declare_commands | 5 | 9.8 KB | 5 | 1 |
| play | s2c | 0x11 | close_window | 1 | 1 B | 0 | 1 |
| play | s2c | 0x12 | window_items | 7 | 3.5 KB | 2 | 1 |
| play | s2c | 0x14 | set_slot | 137 | 1.4 KB | 1 | 1 |
| play | s2c | 0x16 | set_cooldown | 10 | 222 B | 0 | 1 |
| play | s2c | 0x18 | custom_payload | 2 | 194 B | 0 | 1 |
| play | s2c | 0x1e | entity_status | 4 | 20 B | 0 | 1 |
| play | s2c | 0x1f | sync_entity_position | 75 | 4.3 KB | 0 | 1 |
| play | s2c | 0x22 | game_state_change | 8 | 40 B | 0 | 1 |
| play | s2c | 0x25 | initialize_world_border | 5 | 200 B | 0 | 1 |
| play | s2c | 0x26 | keep_alive | 3 | 24 B | 0 | 1 |
| play | s2c | 0x27 | map_chunk | 153 | 3.8 MB | 153 | 1 |
| play | s2c | 0x2b | login | 2 | 270 B | 0 | 1 |
| play | s2c | 0x2e | rel_entity_move | 3 | 24 B | 0 | 1 |
| play | s2c | 0x34 | open_window | 1 | 77 B | 0 | 1 |
| play | s2c | 0x36 | ping | 16 | 64 B | 0 | 1 |
| play | s2c | 0x39 | abilities | 9 | 81 B | 0 | 1 |
| play | s2c | 0x3e | player_remove | 16 | 272 B | 0 | 1 |
| play | s2c | 0x3f | player_info | 52 | 23.4 KB | 18 | 1 |
| play | s2c | 0x41 | position | 4 | 244 B | 0 | 1 |
| play | s2c | 0x43 | recipe_book_add | 2 | 4 B | 0 | 1 |
| play | s2c | 0x45 | recipe_book_settings | 2 | 16 B | 0 | 1 |
| play | s2c | 0x46 | entity_destroy | 16 | 36 B | 0 | 1 |
| play | s2c | 0x4b | respawn | 1 | 38 B | 0 | 1 |
| play | s2c | 0x4c | entity_head_rotation | 16 | 36 B | 0 | 1 |
| play | s2c | 0x4f | server_data | 2 | 848 B | 2 | 1 |
| play | s2c | 0x50 | action_bar | 1 | 119 B | 0 | 1 |
| play | s2c | 0x57 | update_view_position | 3 | 14 B | 0 | 1 |
| play | s2c | 0x58 | update_view_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x59 | set_cursor_item | 2 | 2 B | 0 | 1 |
| play | s2c | 0x5a | spawn_position | 5 | 60 B | 0 | 1 |
| play | s2c | 0x5b | scoreboard_display_objective | 2 | 12 B | 0 | 1 |
| play | s2c | 0x5c | entity_metadata | 95 | 14.9 KB | 10 | 1 |
| play | s2c | 0x5e | entity_velocity | 1 | 8 B | 0 | 1 |
| play | s2c | 0x60 | experience | 2 | 12 B | 0 | 1 |
| play | s2c | 0x61 | update_health | 3 | 27 B | 0 | 1 |
| play | s2c | 0x62 | held_item_slot | 3 | 3 B | 0 | 1 |
| play | s2c | 0x63 | scoreboard_objective | 2 | 427 B | 0 | 1 |
| play | s2c | 0x65 | set_player_inventory | 6 | 12 B | 0 | 1 |
| play | s2c | 0x66 | teams | 50 | 8.8 KB | 12 | 1 |
| play | s2c | 0x67 | scoreboard_score | 24 | 1.7 KB | 0 | 1 |
| play | s2c | 0x68 | simulation_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x69 | set_title_subtitle | 1 | 34 B | 0 | 1 |
| play | s2c | 0x6a | update_time | 9 | 153 B | 0 | 1 |
| play | s2c | 0x6b | set_title_text | 1 | 48 B | 0 | 1 |
| play | s2c | 0x6c | set_title_time | 1 | 12 B | 0 | 1 |
| play | s2c | 0x6e | sound_effect | 2 | 62 B | 0 | 1 |
| play | s2c | 0x72 | system_chat | 2 | 845 B | 1 | 1 |
| play | s2c | 0x73 | playerlist_header | 6 | 3.0 KB | 4 | 1 |
| play | s2c | 0x78 | set_ticking_state | 5 | 25 B | 0 | 1 |
| play | s2c | 0x79 | step_tick | 5 | 5 B | 0 | 1 |
| play | s2c | 0x7c | entity_update_attributes | 22 | 365 B | 0 | 1 |
| play | s2c | 0x7d | entity_effect | 4 | 28 B | 0 | 1 |
| play | s2c | 0x7e | declare_recipes | 2 | 5.5 KB | 2 | 1 |
| play | s2c | 0x85 | show_dialog | 1 | 2.6 KB | 1 | 1 |

Never seen:

- **status c2s** (2): 0x00 ping_start, 0x01 ping
- **status s2c** (2): 0x00 server_info, 0x01 ping
- **login c2s** (3): 0x01 encryption_begin, 0x02 login_plugin_response, 0x04 cookie_response
- **login s2c** (4): 0x00 disconnect, 0x01 encryption_begin, 0x04 login_plugin_request, 0x05 cookie_request
- **configuration c2s** (6): 0x01 cookie_response, 0x02 custom_payload, 0x04 keep_alive, 0x05 pong, 0x06 resource_pack_receive, 0x08 custom_click_action
- **configuration s2c** (13): 0x00 cookie_request, 0x02 disconnect, 0x04 keep_alive, 0x05 ping, 0x06 reset_chat, 0x08 remove_resource_pack, 0x09 add_resource_pack, 0x0a store_cookie, 0x0b transfer, 0x0f custom_report_details, 0x10 server_links, 0x11 clear_dialog, 0x12 show_dialog
- **play c2s** (55): 0x01 query_block_nbt, 0x02 select_bundle_item, 0x03 set_difficulty, 0x04 change_gamemode, 0x05 message_acknowledgement, 0x07 chat_command_signed, 0x08 chat_message, 0x09 chat_session_update, 0x0a chunk_batch_received, 0x0b client_command, 0x0c tick_end, 0x0e tab_complete, 0x0f configuration_acknowledged, 0x10 enchant_item, 0x11 window_click, 0x12 close_window, 0x13 set_slot_state, 0x14 cookie_response, 0x16 debug_sample_subscription, 0x17 edit_book, 0x18 query_entity_nbt, 0x19 use_entity, 0x1a generate_structure, 0x1c lock_difficulty, 0x1f look, 0x21 vehicle_move, 0x22 steer_boat, 0x23 pick_item_from_block, 0x24 pick_item_from_entity, 0x25 ping_request, 0x26 craft_recipe_request, 0x27 abilities, 0x28 block_dig, 0x29 entity_action, 0x2a player_input, 0x2d recipe_book, 0x2e displayed_recipe, 0x2f name_item, 0x30 resource_pack_receive, 0x31 advancement_tab, 0x32 select_trade, 0x33 set_beacon_effect, 0x35 update_command_block, 0x36 update_command_block_minecart, 0x37 set_creative_slot, 0x38 update_jigsaw_block, 0x39 update_structure_block, 0x3a set_test_block, 0x3b update_sign, 0x3c arm_animation, 0x3d spectate, 0x3e test_instance_block_action, 0x3f block_place, 0x40 use_item, 0x41 custom_click_action
- **play s2c** (75): 0x02 animation, 0x03 statistics, 0x04 acknowledge_player_digging, 0x05 block_break_animation, 0x06 tile_entity_data, 0x07 block_action, 0x08 block_change, 0x09 boss_bar, 0x0b chunk_batch_finished, 0x0c chunk_batch_start, 0x0d chunk_biomes, 0x0f tab_complete, 0x13 craft_progress_bar, 0x15 cookie_request, 0x17 chat_suggestions, 0x19 damage_event, 0x1a debug_sample, 0x1b hide_message, 0x1c kick_disconnect, 0x1d profileless_chat, 0x20 explosion, 0x21 unload_chunk, 0x23 open_horse_window, 0x24 hurt_animation, 0x28 world_event, 0x29 world_particles, 0x2a update_light, 0x2c map, 0x2d trade_list, 0x2f entity_move_look, 0x30 move_minecart, 0x31 entity_look, 0x32 vehicle_move, 0x33 open_book, 0x35 open_sign_entity, 0x37 ping_response, 0x38 craft_recipe_response, 0x3a player_chat, 0x3b end_combat_event, 0x3c enter_combat_event, 0x3d death_combat_event, 0x40 face_player, 0x42 player_rotation, 0x44 recipe_book_remove, 0x47 remove_entity_effect, 0x48 reset_score, 0x49 remove_resource_pack, 0x4a add_resource_pack, 0x4d multi_block_change, 0x4e select_advancement_tab, 0x51 world_border_center, 0x52 world_border_lerp_size, 0x53 world_border_size, 0x54 world_border_warning_delay, 0x55 world_border_warning_reach, 0x56 camera, 0x5d attach_entity, 0x5f entity_equipment, 0x64 set_passengers, 0x6d entity_sound_effect, 0x6f start_configuration, 0x70 stop_sound, 0x71 store_cookie, 0x74 nbt_query_response, 0x75 collect, 0x76 entity_teleport, 0x77 test_instance_block_status, 0x7a transfer, 0x7b advancements, 0x7f tags, 0x80 set_projectile_power, 0x81 custom_report_details, 0x82 server_links, 0x83 tracked_waypoint, 0x84 clear_dialog

## Protocol 772 (1.21.8)

2 connections, 1,185 packets, 84 distinct (state, direction, id).

| state | dir | id | name | count | bytes | compressed | scenarios |
|---|---|---:|---|---:|---:|---:|---:|
| handshake | c2s | 0x00 | set_protocol | 2 | 38 B | 0 | 1 |
| login | c2s | 0x00 | login_start | 2 | 51 B | 0 | 1 |
| login | c2s | 0x03 | login_acknowledged | 2 | 0 B | 0 | 1 |
| login | s2c | 0x02 | success | 2 | 53 B | 0 | 1 |
| login | s2c | 0x03 | compress | 2 | 4 B | 0 | 1 |
| configuration | c2s | 0x00 | settings | 2 | 28 B | 0 | 1 |
| configuration | c2s | 0x03 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | c2s | 0x07 | select_known_packs | 2 | 2 B | 0 | 1 |
| configuration | s2c | 0x01 | custom_payload | 2 | 92 B | 0 | 1 |
| configuration | s2c | 0x03 | finish_configuration | 2 | 0 B | 0 | 1 |
| configuration | s2c | 0x07 | registry_data | 42 | 176.2 KB | 32 | 1 |
| configuration | s2c | 0x0c | feature_flags | 2 | 38 B | 0 | 1 |
| configuration | s2c | 0x0d | tags | 2 | 57.1 KB | 2 | 1 |
| configuration | s2c | 0x0e | select_known_packs | 2 | 48 B | 0 | 1 |
| play | c2s | 0x00 | teleport_confirm | 4 | 4 B | 0 | 1 |
| play | c2s | 0x06 | chat_command | 1 | 6 B | 0 | 1 |
| play | c2s | 0x0d | settings | 2 | 28 B | 0 | 1 |
| play | c2s | 0x15 | custom_payload | 2 | 48 B | 0 | 1 |
| play | c2s | 0x1b | keep_alive | 3 | 24 B | 0 | 1 |
| play | c2s | 0x1d | position | 14 | 350 B | 0 | 1 |
| play | c2s | 0x1e | position_look | 5 | 165 B | 0 | 1 |
| play | c2s | 0x20 | flying | 2 | 2 B | 0 | 1 |
| play | c2s | 0x2b | player_loaded | 3 | 0 B | 0 | 1 |
| play | c2s | 0x2c | pong | 16 | 64 B | 0 | 1 |
| play | c2s | 0x34 | held_item_slot | 2 | 4 B | 0 | 1 |
| play | s2c | 0x00 | bundle_delimiter | 150 | 0 B | 0 | 1 |
| play | s2c | 0x01 | spawn_entity | 91 | 4.7 KB | 0 | 1 |
| play | s2c | 0x0a | difficulty | 3 | 6 B | 0 | 1 |
| play | s2c | 0x0e | clear_titles | 2 | 2 B | 0 | 1 |
| play | s2c | 0x10 | declare_commands | 5 | 9.8 KB | 5 | 1 |
| play | s2c | 0x11 | close_window | 1 | 1 B | 0 | 1 |
| play | s2c | 0x12 | window_items | 7 | 3.5 KB | 2 | 1 |
| play | s2c | 0x14 | set_slot | 137 | 1.4 KB | 1 | 1 |
| play | s2c | 0x16 | set_cooldown | 10 | 222 B | 0 | 1 |
| play | s2c | 0x18 | custom_payload | 2 | 194 B | 0 | 1 |
| play | s2c | 0x1e | entity_status | 4 | 20 B | 0 | 1 |
| play | s2c | 0x1f | sync_entity_position | 75 | 4.3 KB | 0 | 1 |
| play | s2c | 0x22 | game_state_change | 8 | 40 B | 0 | 1 |
| play | s2c | 0x25 | initialize_world_border | 5 | 200 B | 0 | 1 |
| play | s2c | 0x26 | keep_alive | 3 | 24 B | 0 | 1 |
| play | s2c | 0x27 | map_chunk | 153 | 3.8 MB | 153 | 1 |
| play | s2c | 0x2b | login | 2 | 270 B | 0 | 1 |
| play | s2c | 0x2e | rel_entity_move | 2 | 16 B | 0 | 1 |
| play | s2c | 0x34 | open_window | 1 | 77 B | 0 | 1 |
| play | s2c | 0x36 | ping | 16 | 64 B | 0 | 1 |
| play | s2c | 0x39 | abilities | 9 | 81 B | 0 | 1 |
| play | s2c | 0x3e | player_remove | 16 | 272 B | 0 | 1 |
| play | s2c | 0x3f | player_info | 53 | 23.8 KB | 19 | 1 |
| play | s2c | 0x41 | position | 4 | 244 B | 0 | 1 |
| play | s2c | 0x43 | recipe_book_add | 2 | 4 B | 0 | 1 |
| play | s2c | 0x45 | recipe_book_settings | 2 | 16 B | 0 | 1 |
| play | s2c | 0x46 | entity_destroy | 16 | 36 B | 0 | 1 |
| play | s2c | 0x4b | respawn | 1 | 38 B | 0 | 1 |
| play | s2c | 0x4c | entity_head_rotation | 16 | 36 B | 0 | 1 |
| play | s2c | 0x4f | server_data | 2 | 848 B | 2 | 1 |
| play | s2c | 0x50 | action_bar | 1 | 119 B | 0 | 1 |
| play | s2c | 0x57 | update_view_position | 3 | 14 B | 0 | 1 |
| play | s2c | 0x58 | update_view_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x59 | set_cursor_item | 2 | 2 B | 0 | 1 |
| play | s2c | 0x5a | spawn_position | 5 | 60 B | 0 | 1 |
| play | s2c | 0x5b | scoreboard_display_objective | 2 | 12 B | 0 | 1 |
| play | s2c | 0x5c | entity_metadata | 96 | 15.3 KB | 11 | 1 |
| play | s2c | 0x5e | entity_velocity | 1 | 8 B | 0 | 1 |
| play | s2c | 0x60 | experience | 2 | 12 B | 0 | 1 |
| play | s2c | 0x61 | update_health | 3 | 27 B | 0 | 1 |
| play | s2c | 0x62 | held_item_slot | 3 | 3 B | 0 | 1 |
| play | s2c | 0x63 | scoreboard_objective | 2 | 427 B | 0 | 1 |
| play | s2c | 0x65 | set_player_inventory | 6 | 12 B | 0 | 1 |
| play | s2c | 0x66 | teams | 51 | 9.5 KB | 13 | 1 |
| play | s2c | 0x67 | scoreboard_score | 24 | 1.7 KB | 0 | 1 |
| play | s2c | 0x68 | simulation_distance | 2 | 2 B | 0 | 1 |
| play | s2c | 0x69 | set_title_subtitle | 1 | 34 B | 0 | 1 |
| play | s2c | 0x6a | update_time | 8 | 136 B | 0 | 1 |
| play | s2c | 0x6b | set_title_text | 1 | 48 B | 0 | 1 |
| play | s2c | 0x6c | set_title_time | 1 | 12 B | 0 | 1 |
| play | s2c | 0x6e | sound_effect | 2 | 62 B | 0 | 1 |
| play | s2c | 0x72 | system_chat | 2 | 845 B | 1 | 1 |
| play | s2c | 0x73 | playerlist_header | 6 | 3.0 KB | 4 | 1 |
| play | s2c | 0x78 | set_ticking_state | 5 | 25 B | 0 | 1 |
| play | s2c | 0x79 | step_tick | 5 | 5 B | 0 | 1 |
| play | s2c | 0x7c | entity_update_attributes | 22 | 365 B | 0 | 1 |
| play | s2c | 0x7d | entity_effect | 4 | 28 B | 0 | 1 |
| play | s2c | 0x7e | declare_recipes | 2 | 5.5 KB | 2 | 1 |
| play | s2c | 0x85 | show_dialog | 1 | 2.6 KB | 1 | 1 |

Never seen:

- **status c2s** (2): 0x00 ping_start, 0x01 ping
- **status s2c** (2): 0x00 server_info, 0x01 ping
- **login c2s** (3): 0x01 encryption_begin, 0x02 login_plugin_response, 0x04 cookie_response
- **login s2c** (4): 0x00 disconnect, 0x01 encryption_begin, 0x04 login_plugin_request, 0x05 cookie_request
- **configuration c2s** (6): 0x01 cookie_response, 0x02 custom_payload, 0x04 keep_alive, 0x05 pong, 0x06 resource_pack_receive, 0x08 custom_click_action
- **configuration s2c** (13): 0x00 cookie_request, 0x02 disconnect, 0x04 keep_alive, 0x05 ping, 0x06 reset_chat, 0x08 remove_resource_pack, 0x09 add_resource_pack, 0x0a store_cookie, 0x0b transfer, 0x0f custom_report_details, 0x10 server_links, 0x11 clear_dialog, 0x12 show_dialog
- **play c2s** (55): 0x01 query_block_nbt, 0x02 select_bundle_item, 0x03 set_difficulty, 0x04 change_gamemode, 0x05 message_acknowledgement, 0x07 chat_command_signed, 0x08 chat_message, 0x09 chat_session_update, 0x0a chunk_batch_received, 0x0b client_command, 0x0c tick_end, 0x0e tab_complete, 0x0f configuration_acknowledged, 0x10 enchant_item, 0x11 window_click, 0x12 close_window, 0x13 set_slot_state, 0x14 cookie_response, 0x16 debug_sample_subscription, 0x17 edit_book, 0x18 query_entity_nbt, 0x19 use_entity, 0x1a generate_structure, 0x1c lock_difficulty, 0x1f look, 0x21 vehicle_move, 0x22 steer_boat, 0x23 pick_item_from_block, 0x24 pick_item_from_entity, 0x25 ping_request, 0x26 craft_recipe_request, 0x27 abilities, 0x28 block_dig, 0x29 entity_action, 0x2a player_input, 0x2d recipe_book, 0x2e displayed_recipe, 0x2f name_item, 0x30 resource_pack_receive, 0x31 advancement_tab, 0x32 select_trade, 0x33 set_beacon_effect, 0x35 update_command_block, 0x36 update_command_block_minecart, 0x37 set_creative_slot, 0x38 update_jigsaw_block, 0x39 update_structure_block, 0x3a set_test_block, 0x3b update_sign, 0x3c arm_animation, 0x3d spectate, 0x3e test_instance_block_action, 0x3f block_place, 0x40 use_item, 0x41 custom_click_action
- **play s2c** (75): 0x02 animation, 0x03 statistics, 0x04 acknowledge_player_digging, 0x05 block_break_animation, 0x06 tile_entity_data, 0x07 block_action, 0x08 block_change, 0x09 boss_bar, 0x0b chunk_batch_finished, 0x0c chunk_batch_start, 0x0d chunk_biomes, 0x0f tab_complete, 0x13 craft_progress_bar, 0x15 cookie_request, 0x17 chat_suggestions, 0x19 damage_event, 0x1a debug_sample, 0x1b hide_message, 0x1c kick_disconnect, 0x1d profileless_chat, 0x20 explosion, 0x21 unload_chunk, 0x23 open_horse_window, 0x24 hurt_animation, 0x28 world_event, 0x29 world_particles, 0x2a update_light, 0x2c map, 0x2d trade_list, 0x2f entity_move_look, 0x30 move_minecart, 0x31 entity_look, 0x32 vehicle_move, 0x33 open_book, 0x35 open_sign_entity, 0x37 ping_response, 0x38 craft_recipe_response, 0x3a player_chat, 0x3b end_combat_event, 0x3c enter_combat_event, 0x3d death_combat_event, 0x40 face_player, 0x42 player_rotation, 0x44 recipe_book_remove, 0x47 remove_entity_effect, 0x48 reset_score, 0x49 remove_resource_pack, 0x4a add_resource_pack, 0x4d multi_block_change, 0x4e select_advancement_tab, 0x51 world_border_center, 0x52 world_border_lerp_size, 0x53 world_border_size, 0x54 world_border_warning_delay, 0x55 world_border_warning_reach, 0x56 camera, 0x5d attach_entity, 0x5f entity_equipment, 0x64 set_passengers, 0x6d entity_sound_effect, 0x6f start_configuration, 0x70 stop_sound, 0x71 store_cookie, 0x74 nbt_query_response, 0x75 collect, 0x76 entity_teleport, 0x77 test_instance_block_status, 0x7a transfer, 0x7b advancements, 0x7f tags, 0x80 set_projectile_power, 0x81 custom_report_details, 0x82 server_links, 0x83 tracked_waypoint, 0x84 clear_dialog

## Protocol 774 (1.21.11)

43 connections, 143,376 packets, 127 distinct (state, direction, id).

| state | dir | id | name | count | bytes | compressed | scenarios |
|---|---|---:|---|---:|---:|---:|---:|
| handshake | c2s | 0x00 | set_protocol | 43 | 709 B | 0 | 20 |
| login | c2s | 0x00 | login_start | 43 | 914 B | 0 | 20 |
| login | c2s | 0x03 | login_acknowledged | 42 | 0 B | 0 | 20 |
| login | s2c | 0x00 | disconnect | 1 | 404 B | 1 | 1 |
| login | s2c | 0x02 | success | 42 | 935 B | 0 | 20 |
| login | s2c | 0x03 | compress | 43 | 86 B | 0 | 20 |
| configuration | c2s | 0x00 | settings | 75 | 1.0 KB | 0 | 20 |
| configuration | c2s | 0x03 | finish_configuration | 75 | 0 B | 0 | 20 |
| configuration | c2s | 0x04 | keep_alive | 7 | 56 B | 0 | 3 |
| configuration | c2s | 0x07 | select_known_packs | 75 | 75 B | 0 | 20 |
| configuration | s2c | 0x01 | custom_payload | 75 | 3.4 KB | 0 | 20 |
| configuration | s2c | 0x03 | finish_configuration | 75 | 0 B | 0 | 20 |
| configuration | s2c | 0x04 | keep_alive | 7 | 56 B | 0 | 3 |
| configuration | s2c | 0x07 | registry_data | 1,725 | 6.9 MB | 1,275 | 20 |
| configuration | s2c | 0x0c | feature_flags | 75 | 1.4 KB | 0 | 20 |
| configuration | s2c | 0x0d | tags | 75 | 2.1 MB | 75 | 20 |
| configuration | s2c | 0x0e | select_known_packs | 75 | 1.8 KB | 0 | 20 |
| play | c2s | 0x00 | teleport_confirm | 281 | 281 B | 0 | 20 |
| play | c2s | 0x06 | chat_command | 119 | 1.2 KB | 0 | 18 |
| play | c2s | 0x08 | chat_message | 8 | 270 B | 0 | 5 |
| play | c2s | 0x0b | client_command | 5 | 5 B | 0 | 4 |
| play | c2s | 0x0d | settings | 75 | 1.0 KB | 0 | 20 |
| play | c2s | 0x0f | configuration_acknowledged | 33 | 0 B | 0 | 11 |
| play | c2s | 0x11 | window_click | 16 | 265 B | 0 | 3 |
| play | c2s | 0x12 | close_window | 4 | 4 B | 0 | 3 |
| play | c2s | 0x15 | custom_payload | 75 | 1.8 KB | 0 | 20 |
| play | c2s | 0x19 | use_entity | 182 | 641 B | 0 | 7 |
| play | c2s | 0x1b | keep_alive | 1,583 | 12.4 KB | 0 | 20 |
| play | c2s | 0x1d | position | 2,084 | 50.9 KB | 0 | 20 |
| play | c2s | 0x1e | position_look | 329 | 10.6 KB | 0 | 20 |
| play | c2s | 0x1f | look | 42 | 378 B | 0 | 9 |
| play | c2s | 0x20 | flying | 459 | 459 B | 0 | 18 |
| play | c2s | 0x28 | block_dig | 4 | 44 B | 0 | 3 |
| play | c2s | 0x2b | player_loaded | 161 | 0 B | 0 | 20 |
| play | c2s | 0x2c | pong | 511 | 2.0 KB | 0 | 15 |
| play | c2s | 0x34 | held_item_slot | 56 | 112 B | 0 | 20 |
| play | c2s | 0x3c | arm_animation | 188 | 188 B | 0 | 8 |
| play | c2s | 0x3f | block_place | 6 | 150 B | 0 | 1 |
| play | c2s | 0x40 | use_item | 10 | 100 B | 0 | 5 |
| play | c2s | 0x41 | custom_click_action | 82 | 4.8 KB | 0 | 7 |
| play | s2c | 0x00 | bundle_delimiter | 6,408 | 0 B | 0 | 20 |
| play | s2c | 0x01 | spawn_entity | 3,204 | 151.3 KB | 0 | 20 |
| play | s2c | 0x02 | animation | 180 | 451 B | 0 | 5 |
| play | s2c | 0x04 | acknowledge_player_digging | 18 | 18 B | 0 | 7 |
| play | s2c | 0x05 | block_break_animation | 8 | 80 B | 0 | 1 |
| play | s2c | 0x06 | tile_entity_data | 8 | 88 B | 0 | 1 |
| play | s2c | 0x08 | block_change | 41 | 369 B | 0 | 3 |
| play | s2c | 0x09 | boss_bar | 325 | 23.1 KB | 0 | 3 |
| play | s2c | 0x0a | difficulty | 195 | 390 B | 0 | 20 |
| play | s2c | 0x0e | clear_titles | 75 | 75 B | 0 | 20 |
| play | s2c | 0x10 | declare_commands | 296 | 558.8 KB | 296 | 20 |
| play | s2c | 0x11 | close_window | 152 | 152 B | 0 | 20 |
| play | s2c | 0x12 | window_items | 334 | 396.6 KB | 105 | 20 |
| play | s2c | 0x14 | set_slot | 14,342 | 218.8 KB | 102 | 20 |
| play | s2c | 0x16 | set_cooldown | 435 | 9.4 KB | 0 | 8 |
| play | s2c | 0x18 | custom_payload | 75 | 7.1 KB | 0 | 20 |
| play | s2c | 0x19 | damage_event | 318 | 2.0 KB | 0 | 4 |
| play | s2c | 0x20 | kick_disconnect | 1 | 395 B | 1 | 1 |
| play | s2c | 0x22 | entity_status | 388 | 1.9 KB | 0 | 20 |
| play | s2c | 0x23 | sync_entity_position | 4,954 | 281.7 KB | 0 | 20 |
| play | s2c | 0x24 | explosion | 2 | 138 B | 0 | 1 |
| play | s2c | 0x25 | unload_chunk | 21,715 | 169.6 KB | 0 | 14 |
| play | s2c | 0x26 | game_state_change | 513 | 2.5 KB | 0 | 20 |
| play | s2c | 0x29 | hurt_animation | 160 | 880 B | 0 | 4 |
| play | s2c | 0x2a | initialize_world_border | 270 | 10.5 KB | 0 | 20 |
| play | s2c | 0x2b | keep_alive | 1,591 | 12.4 KB | 0 | 20 |
| play | s2c | 0x2c | map_chunk | 44,519 | 452.2 MB | 44,519 | 20 |
| play | s2c | 0x2d | world_event | 21 | 357 B | 0 | 2 |
| play | s2c | 0x2e | world_particles | 169 | 7.8 KB | 0 | 10 |
| play | s2c | 0x2f | update_light | 3 | 12.1 KB | 3 | 1 |
| play | s2c | 0x30 | login | 75 | 17.3 KB | 11 | 20 |
| play | s2c | 0x33 | rel_entity_move | 5,443 | 43.6 KB | 0 | 20 |
| play | s2c | 0x34 | entity_move_look | 82 | 820 B | 0 | 4 |
| play | s2c | 0x36 | entity_look | 5 | 21 B | 0 | 3 |
| play | s2c | 0x39 | open_window | 23 | 1.8 KB | 0 | 6 |
| play | s2c | 0x3b | ping | 511 | 2.0 KB | 0 | 15 |
| play | s2c | 0x3e | abilities | 603 | 5.3 KB | 0 | 20 |
| play | s2c | 0x3f | player_chat | 10 | 1.8 KB | 0 | 3 |
| play | s2c | 0x40 | end_combat_event | 3 | 4 B | 0 | 3 |
| play | s2c | 0x41 | enter_combat_event | 6 | 0 B | 0 | 4 |
| play | s2c | 0x42 | death_combat_event | 5 | 20 B | 0 | 4 |
| play | s2c | 0x43 | player_remove | 39 | 663 B | 0 | 9 |
| play | s2c | 0x44 | player_info | 518 | 19.8 KB | 0 | 20 |
| play | s2c | 0x46 | position | 282 | 16.8 KB | 0 | 20 |
| play | s2c | 0x47 | player_rotation | 2 | 20 B | 0 | 1 |
| play | s2c | 0x48 | recipe_book_add | 75 | 150 B | 0 | 20 |
| play | s2c | 0x4a | recipe_book_settings | 75 | 600 B | 0 | 20 |
| play | s2c | 0x4b | entity_destroy | 1,492 | 3.4 KB | 0 | 14 |
| play | s2c | 0x4c | remove_entity_effect | 8 | 16 B | 0 | 4 |
| play | s2c | 0x4d | reset_score | 86 | 879 B | 0 | 12 |
| play | s2c | 0x50 | respawn | 120 | 4.9 KB | 0 | 20 |
| play | s2c | 0x51 | entity_head_rotation | 28 | 59 B | 0 | 8 |
| play | s2c | 0x52 | multi_block_change | 172 | 15.1 KB | 14 | 8 |
| play | s2c | 0x54 | server_data | 75 | 31.1 KB | 75 | 20 |
| play | s2c | 0x55 | action_bar | 154 | 32.7 KB | 80 | 8 |
| play | s2c | 0x5c | update_view_position | 203 | 702 B | 0 | 20 |
| play | s2c | 0x5d | update_view_distance | 143 | 143 B | 0 | 20 |
| play | s2c | 0x5e | set_cursor_item | 77 | 77 B | 0 | 8 |
| play | s2c | 0x5f | spawn_position | 275 | 9.7 KB | 0 | 20 |
| play | s2c | 0x60 | scoreboard_display_objective | 78 | 594 B | 0 | 20 |
| play | s2c | 0x61 | entity_metadata | 6,863 | 1.6 MB | 1,067 | 20 |
| play | s2c | 0x63 | entity_velocity | 1,431 | 8.4 KB | 0 | 15 |
| play | s2c | 0x64 | entity_equipment | 414 | 42.2 KB | 18 | 12 |
| play | s2c | 0x65 | experience | 220 | 1.3 KB | 0 | 20 |
| play | s2c | 0x66 | update_health | 379 | 3.3 KB | 0 | 20 |
| play | s2c | 0x67 | held_item_slot | 218 | 218 B | 0 | 20 |
| play | s2c | 0x68 | scoreboard_objective | 95 | 17.6 KB | 0 | 20 |
| play | s2c | 0x6a | set_player_inventory | 588 | 1.1 KB | 0 | 20 |
| play | s2c | 0x6b | teams | 569 | 26.6 KB | 0 | 20 |
| play | s2c | 0x6c | scoreboard_score | 2,939 | 243.7 KB | 37 | 20 |
| play | s2c | 0x6d | simulation_distance | 143 | 143 B | 0 | 20 |
| play | s2c | 0x6e | set_title_subtitle | 304 | 14.9 KB | 0 | 20 |
| play | s2c | 0x6f | update_time | 1,908 | 31.7 KB | 0 | 20 |
| play | s2c | 0x70 | set_title_text | 304 | 14.8 KB | 0 | 20 |
| play | s2c | 0x71 | set_title_time | 304 | 3.6 KB | 0 | 20 |
| play | s2c | 0x72 | entity_sound_effect | 26 | 523 B | 0 | 2 |
| play | s2c | 0x73 | sound_effect | 853 | 26.2 KB | 0 | 20 |
| play | s2c | 0x74 | start_configuration | 33 | 0 B | 0 | 11 |
| play | s2c | 0x77 | system_chat | 673 | 138.2 KB | 197 | 20 |
| play | s2c | 0x78 | playerlist_header | 252 | 128.1 KB | 177 | 20 |
| play | s2c | 0x7d | set_ticking_state | 270 | 1.3 KB | 0 | 20 |
| play | s2c | 0x7e | step_tick | 270 | 270 B | 0 | 20 |
| play | s2c | 0x80 | advancements | 4 | 345 B | 0 | 1 |
| play | s2c | 0x81 | entity_update_attributes | 2,061 | 142.4 KB | 372 | 20 |
| play | s2c | 0x82 | entity_effect | 1,832 | 10.7 KB | 0 | 6 |
| play | s2c | 0x83 | declare_recipes | 75 | 206.5 KB | 75 | 20 |
| play | s2c | 0x8a | show_dialog | 94 | 193.6 KB | 94 | 10 |

Never seen:

- **status c2s** (2): 0x00 ping_start, 0x01 ping
- **status s2c** (2): 0x00 server_info, 0x01 ping
- **login c2s** (3): 0x01 encryption_begin, 0x02 login_plugin_response, 0x04 cookie_response
- **login s2c** (3): 0x01 encryption_begin, 0x04 login_plugin_request, 0x05 cookie_request
- **configuration c2s** (6): 0x01 cookie_response, 0x02 custom_payload, 0x05 pong, 0x06 resource_pack_receive, 0x08 custom_click_action, 0x09 accept_code_of_conduct
- **configuration s2c** (13): 0x00 cookie_request, 0x02 disconnect, 0x05 ping, 0x06 reset_chat, 0x08 remove_resource_pack, 0x09 add_resource_pack, 0x0a store_cookie, 0x0b transfer, 0x0f custom_report_details, 0x10 server_links, 0x11 clear_dialog, 0x12 show_dialog, 0x13 code_of_conduct
- **play c2s** (43): 0x01 query_block_nbt, 0x02 select_bundle_item, 0x03 set_difficulty, 0x04 change_gamemode, 0x05 message_acknowledgement, 0x07 chat_command_signed, 0x09 chat_session_update, 0x0a chunk_batch_received, 0x0c tick_end, 0x0e tab_complete, 0x10 enchant_item, 0x13 set_slot_state, 0x14 cookie_response, 0x16 debug_subscription_request, 0x17 edit_book, 0x18 query_entity_nbt, 0x1a generate_structure, 0x1c lock_difficulty, 0x21 vehicle_move, 0x22 steer_boat, 0x23 pick_item_from_block, 0x24 pick_item_from_entity, 0x25 ping_request, 0x26 craft_recipe_request, 0x27 abilities, 0x29 entity_action, 0x2a player_input, 0x2d recipe_book, 0x2e displayed_recipe, 0x2f name_item, 0x30 resource_pack_receive, 0x31 advancement_tab, 0x32 select_trade, 0x33 set_beacon_effect, 0x35 update_command_block, 0x36 update_command_block_minecart, 0x37 set_creative_slot, 0x38 update_jigsaw_block, 0x39 update_structure_block, 0x3a set_test_block, 0x3b update_sign, 0x3d spectate, 0x3e test_instance_block_action
- **play s2c** (52): 0x03 statistics, 0x07 block_action, 0x0b chunk_batch_finished, 0x0c chunk_batch_start, 0x0d chunk_biomes, 0x0f tab_complete, 0x13 craft_progress_bar, 0x15 cookie_request, 0x17 chat_suggestions, 0x1a debug_block_value, 0x1b debug_chunk_value, 0x1c debug_entity_value, 0x1d debug_event, 0x1e debug_sample, 0x1f hide_message, 0x21 profileless_chat, 0x27 game_test_highlight_pos, 0x28 open_horse_window, 0x31 map, 0x32 trade_list, 0x35 move_minecart, 0x37 vehicle_move, 0x38 open_book, 0x3a open_sign_entity, 0x3c ping_response, 0x3d craft_recipe_response, 0x45 face_player, 0x49 recipe_book_remove, 0x4e remove_resource_pack, 0x4f add_resource_pack, 0x53 select_advancement_tab, 0x56 world_border_center, 0x57 world_border_lerp_size, 0x58 world_border_size, 0x59 world_border_warning_delay, 0x5a world_border_warning_reach, 0x5b camera, 0x62 attach_entity, 0x69 set_passengers, 0x75 stop_sound, 0x76 store_cookie, 0x79 nbt_query_response, 0x7a collect, 0x7b entity_teleport, 0x7c test_instance_block_status, 0x7f transfer, 0x84 tags, 0x85 set_projectile_power, 0x86 custom_report_details, 0x87 server_links, 0x88 tracked_waypoint, 0x89 clear_dialog

