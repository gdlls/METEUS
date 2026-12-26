# PvP 업스트림 변경 분류

2026-11-20 `MEPER/weirdhubplugin`과 2026-12-10 `weirdhubplugin`의 작업 트리를 직접 대조했다. 두 저장소의 HEAD가 같으므로 커밋 간 비교로는 변경을 찾을 수 없다. 줄바꿈을 통일한 뒤 `src`는 244개에서 253개로 늘었다. 추가 9개, 수정 66개, 삭제 0개다. 아래 표의 Java 이름은 `com/meteus` 아래의 확장자를 생략한 경로다. **+**는 새 파일을 뜻한다.

## 기능별 분류

| 범위 | 파일 | 분류 | v7 동작과 경계 |
|---|---|---|---|
| 시작과 월드 | MeteusPlugin, lobby/LobbyService, uhc/UHCService, pot/POTService | 조정 이식 | 인스턴스별 초기화, UHC·POT만 위치 표시줄. 보더·핫바·비행·리셋 주기는 변경 없음 |
| 수중전 | **+** underwater/UnderwaterGenerator, **+** underwater/UnderwaterService | 이식 대상 | 물 125,000칸, 배리어 15,608칸, 반경 16 스폰, 외부 이탈 복귀, 토템 후 효과, 빈 병 회수 |
| 보호와 전투 태그 | listener/LobbyListener, listener/UhcPotCombatListener, listener/ConnectionListener, util/Players | 조정 이식 | 수중전 맵 보호, 삼지창 회수, 처치자 킷 리필, 일반 로비 리스폰과 분리, 거절된 로그인 정리 |
| NPC | command/NpcCommand, npc/HubNpc, npc/NpcService, npc/NpcType, util/Text | 조정 이식 | 수중전 별칭·r1oe·인원, 전적 제목 공백 제외 색 보간. 플랫폼 마네킹과 홀로그램 사용 |
| 대상 입력 | **+** gui/PlayerRequestInput, **+** gui/RequestSettingsMenu, **+** gui/ConfirmMenu | 조정 이식 | 모루 입력, 45명씩 머리 선택, 설정 보존, 닫기·교체·연타 처리, 합성 아이템 격리 |
| 파티와 친구 | gui/FriendAddMenu, gui/FriendMenu, gui/PartyMenu, gui/PartyBattleMenu | 이식 대상 | 요청 설정, 멤버·공개 파티 28칸, 초대, 관리 확인, 출전 가능 인원 기준 미리보기와 최종 확인 |
| 듀얼과 이동 | gui/DuelSettingsMenu, gui/GameSelectorMenu, gui/MainMenu | 이식 대상 | 킷·규칙·승수 독립 보존, 규칙 초기화, 요청·소셜·이동 진입점 |
| 킷 편집 | gui/ItemEditorMenu, gui/KitCustomizeMenu, gui/KitCustomizeSelectMenu, gui/KitSelectorMenu, gui/MenuStyle, listener/MenuListener | 이식 대상 | 관전 중 편집 허용, 전투 월드 편집 제한, 원본 보존, 장비 정보 표시, 선택 목록 복귀 |
| 메뉴와 HUD | gui/RankedKitSelectorMenu, gui/StatsMenu, ui/DisplayService, rule/RuleService, util/Messages | 이식 대상 | 랭크·듀얼·팀전 제목, 15줄·팀 상태·핑, 허위 월간 플레이시간 삭제, 중복 액션바 제거 |
| 리더보드 | leaderboard/LeaderboardListener, leaderboard/LeaderboardService | 조정 이식 | 로비 보호보다 먼저 좌클릭 이전·우클릭 다음 처리, 소리만 재생 |
| 명령 | command/DuelCommand, command/FFACommands, command/SocialCommands, command/SubCommands | 이식 대상 | 무인자 선택, 세분화한 제한 사유, 팀전과 기존 별칭, 한국어 도움말 중복 제거 |
| 전투 진행 | game/FFAManager, game/MatchSpawns, ranked/RankedNotifier | 이식 대상 | 15초 상호 타격, 연습 준비 중 이동, 반원 배치, 초록 시작 타이틀, 결과 이동·무적, 60틱 뒤 반납, 킷 액션바 |
| 전투 격리 | listener/CombatListener, util/NmsUtil | 조정 이식 | 발사 시 경기·라운드와 적용 시 참가자 확인, 잔류 효과 포함. 실제 공격 경과 틱 유지 |
| 팀전 | battle/BattleMode, battle/PartyBattleService | 이식 대상 | 대기·준비·탈락·이탈 구분, 아군과 비참가자 보호, 결과 단일 기록, 리그 복귀·공동 우승, 오래된 정리 차단 |
| 공용 소셜 | social/FriendService, social/PartyService, social/SocialConfig, social/SocialText, staff/MuteService | 조정 이식 | 플랫폼 친구·파티·차단·등급·뮤트 사용, 간결한 수락/거절, 긴 유한 기간 올림 |
| 저장·조회 | data/Database, data/LayoutCodec, data/MatchHistoryService, data/PlayerDataService, ranked/RankedService | 조정 이식 | PostgreSQL 저장·재시도, 손상 시 덮어쓰기 금지, 조회와 집계 일관성, 종료·포화·취소 처리 |
| Paper 인프라 | util/ChunkTickets, resources/paper-plugin.yml | 제외 대상 | Paper 청크 소유권, 선택 의존성, API 버전은 Rust에 해당하지 않음 |
| 설정 | resources/config.yml | 조정 이식 | 수중전 NPC·한도 정책, 배포용 비밀 키 없음 |

## 테스트 대조

| 파일 | 분류 | 검증할 경계 |
|---|---|---|
| **+** battle/BattleFlowTest | 이식 대상 | 자동 복귀와 이탈, 팀전·연습 중복 방지, 실패·탈락·과거 콜백, 한 번만 승패 반영 |
| **+** gui/RequestAndPresentationTest | 이식 대상 | 개인별 입력, 필터·중복 제출·닫기·새 화면 보호, 초록색 시작과 라운드 결과, 보드 상한 |
| **+** gui/SocialMenuFlowTest | 이식 대상 | 페이지별 설정 보존, 위임 취소·확인, 팀전 마지막 확인 |
| **+** PaperCompatibilityTest | 조정 이식 | 전투별 투사체·투척/잔류 물약·공격 쿨다운. Paper 티켓 테스트 제외 |
| CombatAndDuelTest, game/MatchSpawnsTest | 이식 대상 | 수중전 형상·별칭, 연습 준비·관전 복구, 스폰 중복과 듀얼 표시 |
| DataLayerTest, RankedSystemTest | 조정 이식 | 과부하·중단·늦은 응답, 저장 실패·부분 손상, 전적 스냅샷 |
| SocialFeatureTest, RankStaffTest, command/SubCommandAliasTest | 조정 이식 | 공용 한도, 기간 올림, 한국어 도움말과 영문 입력 |
| test/Tier5GuiAdversarialTest, test/VanillaKitEditorTest | 이식 대상 | 부적절한 클릭과 상태 전환, 상세 표시·선택 아이콘·목록 복귀 |

## 소스 밖의 차이와 기준

- `README.md`의 동작 설명을 대조했다. 맞타격 시간은 두 소스의 `PRACTICE_HIT_WINDOW_MS` 값인 15초를 따른다. 문서의 10초와 다르다. `/discord`와 공식 랭크 4종은 v7 정책을 따른다.
- `build.gradle.kts`는 새 Java 검증 태스크, `tools/schem_rle_stats.py`는 직접 실행 조건 변경이다. Rust에 해당하지 않는다. 스키매틱 두 개의 원본은 동일하다.
- `.gradle`, `build`, `.tmp`의 테스트 서버·비교본, `run`의 실행 DB·저널, Python 캐시, 저장소 메타데이터는 배포 입력에서 제외한다. 원본 Java와 사용자 데이터를 변경하지 않는다.
