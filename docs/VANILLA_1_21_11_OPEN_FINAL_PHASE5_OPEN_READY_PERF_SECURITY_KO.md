# Vanilla 1.21.11 Open Final Phase 5 - 운영/성능/보안 마감 보고서

작성일: 2026-07-01

## 기준 소스

- Mojang Piston Meta version manifest: https://piston-meta.mojang.com/mc/game/version_manifest_v2.json
- Mojang 1.21.11 version JSON: https://piston-meta.mojang.com/v1/packages/e80b2fd4510abc6373058c3d96860009079e68c8/1.21.11.json
- Fabric Yarn Maven index: https://maven.fabricmc.net/net/fabricmc/yarn/
- 이번 오픈 파이널 작업에서 새로 받은 로컬 공식 아티팩트: `.scratch/vanilla-1.21.11-open-final-phase1/`

검증된 SHA1:

- `server.jar`: `64bb6d763bed0a9f1d632ec347938594144943ed`
- `server_mappings.txt`: `5621e9253f05fd57872bbe7f8ddf5f9a7d525955`
- `client.jar`: `ba2df812c2d12e0219c489c4cd9a5e1f0760f5bd`
- `client_mappings.txt`: `031a68bebf55d824f66d6573d8c752f0e1bf232a`
- `yarn-1.21.11+build.6-v2.jar`: `623a9304295dc0128e0543b558bb46c01ac81959`

## 적용 범위

5페이즈는 바닐라 전투/투사체/유체 감각을 다시 바꾸는 단계가 아니라, 1-4페이즈에서 맞춘 플레이 체감을 보존한 채 오픈 운영 리스크를 줄이는 마감 패스다. 허기 통제, 맵 보호, 낙뎀/로비 보호, `can_build`, `CombatTargetFilter` 같은 정책성 보호는 변경하지 않았다.

## 변경 사항

- `SecurityManager`의 정규식/`replaceAll` 기반 검사를 문자 스캔으로 교체했다.
  - 명령어/채팅 검증은 C0, DEL, C1 제어문자를 거부한다.
  - 정상 입력은 새 문자열을 만들지 않고 그대로 반환한다.
  - 유저 메시지는 소스 인코딩 리스크를 줄이기 위해 유니코드 이스케이프 리터럴로 정리했다.
- `Config.sanitizeYamlText`를 clean path 무할당으로 바꿨다.
  - YAML이 허용하는 문자열이면 같은 인스턴스를 반환한다.
  - 잘못된 제어 문자나 lone surrogate가 있을 때만 `StringBuilder`를 만든다.
  - 저장 실패 시 전체 stack trace 대신 핵심 메시지만 출력한다.
- 운영 로그 기본값을 오픈용으로 조정했다.
  - `logging.join=true`
  - `logging.chat=false`
  - `logging.unknown-commands=false`
  - `anticheat.console-log-violations=false`
  - `anticheat.console-log-setbacks=false`
- RNCP 콘솔 로그를 설정값으로 게이트했다.
  - OP 알림과 `meteus_data/rncp-violations.log` 파일 기록은 유지했다.
  - 콘솔 I/O 폭증만 기본 차단한다.
- `AnvilInputGUI`의 디버그 표준 출력 2개를 제거했다.
- 테스트 출력과 임시 프로브 클래스를 정리했다.
  - `CombatSystemE2ETest`의 SweepingEdge 디버그 출력 제거
  - `BBTest`, `PrintGameProfileConstructors`, `PrintPlayerConstructors` 제거
- 신규 단위 테스트를 추가했다.
  - `ConfigSanitizationTest`
  - `SecurityManagerTest`

## 성능/RAM 효과

- 채팅/명령어 입력마다 생성되던 `Matcher`와 정규식 치환용 임시 문자열 생성을 제거했다.
- 정상 config 로드 경로에서 `StringBuilder` 할당을 제거했다.
- raw chat, unknown command, RNCP 반복 위반/셋백 콘솔 출력을 기본 차단해 운영 중 stdout I/O와 로그 메모리 압박을 줄였다.
- 테스트 프로브와 디버그 stdout을 제거해 CI/로컬 테스트 출력 잡음을 줄였다.

## 정책 확인

새로운 보호 정책 변경은 하지 않았다. 따라서 사용자 확인이 필요한 새 정책 질문은 없다.

기존에 보류된 정책성 항목은 그대로 남겼다.

- `DrowningListener` 등록 여부
- 플레이어 유체 push를 서버에서 강제로 동기화할지 여부
- non-player lava/fire/magma damage를 바닐라처럼 넓힐지 여부
- `can_build`, 물병 블록 소화, firework block hook, Axolotl rehydrate 등 보호/킷 정책 충돌 가능 항목

## 검증

통과:

- `mvn -q "-Dtest=org.qoneq.minestom.config.ConfigSanitizationTest,org.qoneq.minestom.security.SecurityManagerTest,org.qoneq.minestom.proxy.ProxyAuthFactoryTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`
- `mvn -q test`

테스트 중 Mockito dynamic agent 및 Minestom `sun.misc.Unsafe` 관련 JDK 경고가 출력됐지만 실패는 없었다.
