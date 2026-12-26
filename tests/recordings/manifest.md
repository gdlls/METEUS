# Java network packet recordings — manifest

Generated 2026-11-24. Recordings (not in git): `%USERPROFILE%\meteus-runtime\recordings\2026-11-23`.

- Recorder: tools/mitm (mitm record, relay 127.0.0.1:25590 -> Java proxy 127.0.0.1:25565, test profile, offline, compression 256)
- Suite: tests/run_all.py phases ABCDE (--skip-unit) via tools/mitm/record_suite.py
- Format: tools/mitm/FORMAT.md (.mcrec v1)
- Totals: 53 recordings, 490.3 MB on disk, 149,216 packets, protocols 765 ×2, 769 ×2, 770 ×2, 771 ×2, 772 ×2, 774 ×43
- Recordings with notes/truncation: 0

| phase | scenario | result | recordings | size | protocols | users |
|---|---|---|---:|---:|---|---|
| A | A/lobby.js | PASS (10 checks) | 1 | 5.3 MB | 774 | LobBot |
| A | A/parkour.js | PASS (14 checks) | 1 | 5.8 MB | 774 | PkBot |
| A | A/cosmetics.js | PASS (14 checks) | 1 | 5.5 MB | 774 | CosBot |
| A | A/party.js | PASS (18 checks) | 3 | 68.6 MB | 774 | PartyA, PartyB, PartyC |
| A | A/arrival.js | PASS (2 checks) | 1 | 5.4 MB | 774 | ArrBot |
| A | A/pvp.js | PASS (13 checks) | 2 | 37.3 MB | 774 | PvA, PvB |
| A | A/ranking.js | PASS (9 checks) | 1 | 5.3 MB | 774 | RnkBot |
| A | A/client_matrix.js | PASS (18 checks) | 12 | 25.5 MB | 765, 769, 770, 771, 772, 774 | Mat_1204, Mat_1204P, Mat_12111, Mat_12111P, Mat_1214, Mat_1214P, Mat_1215, Mat_1215P, Mat_1216, Mat_1216P, Mat_1218, Mat_1218P |
| A | A/pvp_social.js | PASS (10 checks) | 2 | 18.9 MB | 774 | SocL, SocP |
| A | A/social.js | PASS (16 checks) | 5 | 15.3 MB | 774 | SocA, SocB |
| A | A/routing.js | PASS (5 checks) | 3 | 16.7 MB | 774 | RtA, RtB, RtC |
| A | A/lobby_hub.js | PASS (4 checks) | 1 | 8.7 MB | 774 | HubA |
| A | A/db_outage.js | PASS (4 checks) | 2 | 46.0 MB | 774 | DbA, DbB |
| B | B/bedwars.js | PASS (13 checks) | 4 | 47.6 MB | 774 | BwA, BwB, BwC |
| B | B/bwlobby.js | PASS (9 checks) | 2 | 33.5 MB | 774 | BwLobX, BwLobY |
| C | C/skywars.js | PASS (26 checks) | 2 | 21.6 MB | 774 | SwA, SwB |
| C | C/swteam.js | PASS (6 checks) | 4 | 55.2 MB | 774 | SwTA, SwTB, SwTC, SwTD |
| D | D/bridge.js | PASS (23 checks) | 2 | 17.1 MB | 774 | TbA, TbB |
| D | D/tntrun.js | PASS (20 checks) | 2 | 17.3 MB | 774 | TrA, TrB |
| D | D/buildbattle.js | PASS (31 checks) | 2 | 33.5 MB | 774 | BbA, BbB |

## Files

### A/lobby.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00002-A_lobby.js-LobBot-p774.mcrec | 5,607,975 | 774 (1.21.11) | 127.0.0.1 | 1,085 | 13.8 |

### A/parkour.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00003-A_parkour.js-PkBot-p774.mcrec | 6,071,949 | 774 (1.21.11) | 127.0.0.1 | 2,180 | 19.0 |

### A/cosmetics.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00004-A_cosmetics.js-CosBot-p774.mcrec | 5,790,530 | 774 (1.21.11) | 127.0.0.1 | 952 | 7.5 |

### A/party.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00005-A_party.js-PartyA-p774.mcrec | 23,898,466 | 774 (1.21.11) | 127.0.0.1 | 5,250 | 33.6 |
| 00006-A_party.js-PartyB-p774.mcrec | 24,023,334 | 774 (1.21.11) | 127.0.0.1 | 5,109 | 32.9 |
| 00007-A_party.js-PartyC-p774.mcrec | 24,030,487 | 774 (1.21.11) | 127.0.0.1 | 5,036 | 32.5 |

### A/arrival.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00008-A_arrival.js-ArrBot-p774.mcrec | 5,642,554 | 774 (1.21.11) | 127.0.0.1 | 1,190 | 5.2 |

### A/pvp.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00009-A_pvp.js-PvA-p774.mcrec | 26,701,953 | 774 (1.21.11) | pvp.meteus.xgs.kr | 6,603 | 43.4 |
| 00010-A_pvp.js-PvB-p774.mcrec | 12,397,432 | 774 (1.21.11) | pvp.meteus.xgs.kr | 4,616 | 42.6 |

### A/ranking.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00011-A_ranking.js-RnkBot-p774.mcrec | 5,581,716 | 774 (1.21.11) | 127.0.0.1 | 961 | 12.6 |

### A/client_matrix.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00012-A_client_matrix.js-Mat_1204-p765.mcrec | 3,223,381 | 765 (1.20.4) | 127.0.0.1 | 558 | 3.0 |
| 00013-A_client_matrix.js-Mat_1204P-p765.mcrec | 1,473,772 | 765 (1.20.4) | pvp.meteus.xgs.kr | 661 | 1.9 |
| 00014-A_client_matrix.js-Mat_1214-p769.mcrec | 3,005,550 | 769 (1.21.4) | 127.0.0.1 | 581 | 2.6 |
| 00015-A_client_matrix.js-Mat_1214P-p769.mcrec | 1,419,849 | 769 (1.21.4) | pvp.meteus.xgs.kr | 530 | 2.0 |
| 00016-A_client_matrix.js-Mat_1215-p770.mcrec | 3,044,763 | 770 (1.21.5) | 127.0.0.1 | 592 | 2.6 |
| 00017-A_client_matrix.js-Mat_1215P-p770.mcrec | 1,448,806 | 770 (1.21.5) | pvp.meteus.xgs.kr | 549 | 1.7 |
| 00018-A_client_matrix.js-Mat_1216-p771.mcrec | 2,968,248 | 771 (1.21.6) | 127.0.0.1 | 562 | 3.3 |
| 00019-A_client_matrix.js-Mat_1216P-p771.mcrec | 1,422,587 | 771 (1.21.6) | pvp.meteus.xgs.kr | 622 | 1.7 |
| 00020-A_client_matrix.js-Mat_1218-p772.mcrec | 2,969,746 | 772 (1.21.8) | 127.0.0.1 | 567 | 3.0 |
| 00021-A_client_matrix.js-Mat_1218P-p772.mcrec | 1,422,808 | 772 (1.21.8) | pvp.meteus.xgs.kr | 618 | 1.6 |
| 00022-A_client_matrix.js-Mat_12111-p774.mcrec | 2,924,574 | 774 (1.21.11) | 127.0.0.1 | 453 | 2.9 |
| 00023-A_client_matrix.js-Mat_12111P-p774.mcrec | 1,427,050 | 774 (1.21.11) | pvp.meteus.xgs.kr | 587 | 2.0 |

### A/pvp_social.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00024-A_pvp_social.js-SocL-p774.mcrec | 5,540,365 | 774 (1.21.11) | 127.0.0.1 | 1,078 | 22.9 |
| 00025-A_pvp_social.js-SocP-p774.mcrec | 14,292,218 | 774 (1.21.11) | pvp.meteus.xgs.kr | 1,827 | 21.8 |

### A/social.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00026-A_social.js-SocA-p774.mcrec | 4,894,826 | 774 (1.21.11) | 127.0.0.1 | 641 | 4.5 |
| 00027-A_social.js-SocB-p774.mcrec | 5,543,252 | 774 (1.21.11) | 127.0.0.1 | 1,045 | 14.6 |
| 00028-A_social.js-SocA-p774.mcrec | 5,412,154 | 774 (1.21.11) | 127.0.0.1 | 795 | 8.1 |
| 00029-A_social.js-SocA-p774.mcrec | 586 | 774 (1.21.11) | 127.0.0.1 | 4 | 0.0 |
| 00030-A_social.js-SocA-p774.mcrec | 142,800 | 774 (1.21.11) | 127.0.0.1 | 167 | 0.8 |

### A/routing.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00031-A_routing.js-RtA-p774.mcrec | 5,520,839 | 774 (1.21.11) | 127.0.0.1 | 892 | 9.0 |
| 00032-A_routing.js-RtB-p774.mcrec | 8,357,488 | 774 (1.21.11) | pvp.meteus.xgs.kr | 1,259 | 5.9 |
| 00033-A_routing.js-RtC-p774.mcrec | 3,682,470 | 774 (1.21.11) | 127.0.0.1 | 471 | 3.1 |

### A/lobby_hub.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00034-A_lobby_hub.js-HubA-p774.mcrec | 9,096,787 | 774 (1.21.11) | pvp.meteus.xgs.kr | 2,028 | 6.1 |

### A/db_outage.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00035-A_db_outage.js-DbA-p774.mcrec | 33,950,186 | 774 (1.21.11) | pvp.meteus.xgs.kr | 6,412 | 51.9 |
| 00036-A_db_outage.js-DbB-p774.mcrec | 14,305,375 | 774 (1.21.11) | pvp.meteus.xgs.kr | 3,554 | 51.3 |

### B/bedwars.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00037-B_bedwars.js-BwA-p774.mcrec | 19,906,535 | 774 (1.21.11) | 127.0.0.1 | 8,607 | 139.5 |
| 00038-B_bedwars.js-BwB-p774.mcrec | 22,381,658 | 774 (1.21.11) | 127.0.0.1 | 9,898 | 135.6 |
| 00039-B_bedwars.js-BwC-p774.mcrec | 7,307,363 | 774 (1.21.11) | 127.0.0.1 | 2,788 | 49.4 |
| 00040-B_bedwars.js-BwC-p774.mcrec | 342,896 | 774 (1.21.11) | 127.0.0.1 | 476 | 2.0 |

### B/bwlobby.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00041-B_bwlobby.js-BwLobX-p774.mcrec | 20,776,366 | 774 (1.21.11) | 127.0.0.1 | 4,683 | 70.1 |
| 00042-B_bwlobby.js-BwLobY-p774.mcrec | 14,384,775 | 774 (1.21.11) | 127.0.0.1 | 3,840 | 60.2 |

### C/skywars.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00043-C_skywars.js-SwA-p774.mcrec | 10,267,070 | 774 (1.21.11) | 127.0.0.1 | 3,668 | 59.4 |
| 00044-C_skywars.js-SwB-p774.mcrec | 12,337,757 | 774 (1.21.11) | 127.0.0.1 | 4,402 | 57.7 |

### C/swteam.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00045-C_swteam.js-SwTA-p774.mcrec | 14,787,441 | 774 (1.21.11) | 127.0.0.1 | 4,132 | 56.9 |
| 00046-C_swteam.js-SwTB-p774.mcrec | 14,885,632 | 774 (1.21.11) | 127.0.0.1 | 4,140 | 56.1 |
| 00047-C_swteam.js-SwTC-p774.mcrec | 15,280,927 | 774 (1.21.11) | 127.0.0.1 | 4,607 | 55.8 |
| 00048-C_swteam.js-SwTD-p774.mcrec | 12,949,641 | 774 (1.21.11) | 127.0.0.1 | 4,352 | 55.4 |

### D/bridge.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00049-D_bridge.js-TbA-p774.mcrec | 9,666,143 | 774 (1.21.11) | 127.0.0.1 | 6,523 | 90.7 |
| 00050-D_bridge.js-TbB-p774.mcrec | 8,267,867 | 774 (1.21.11) | 127.0.0.1 | 4,831 | 88.8 |

### D/tntrun.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00051-D_tntrun.js-TrA-p774.mcrec | 8,116,955 | 774 (1.21.11) | 127.0.0.1 | 4,292 | 68.5 |
| 00052-D_tntrun.js-TrB-p774.mcrec | 10,048,809 | 774 (1.21.11) | 127.0.0.1 | 3,990 | 67.8 |

### D/buildbattle.js

| file | bytes | protocol | host | frames | seconds |
|---|---:|---|---|---:|---:|
| 00053-D_buildbattle.js-BbA-p774.mcrec | 17,688,497 | 774 (1.21.11) | 127.0.0.1 | 7,212 | 54.9 |
| 00054-D_buildbattle.js-BbB-p774.mcrec | 17,473,736 | 774 (1.21.11) | 127.0.0.1 | 6,740 | 54.2 |

