package org.qoneq.minestom.i18n;

import java.util.HashMap;
import java.util.Map;
import java.util.function.Function;
import java.util.concurrent.ConcurrentHashMap;
import net.kyori.adventure.text.Component;
import net.minestom.server.entity.Player;

import org.qoneq.minestom.util.MessageUtils;

/**
 * Player-facing message catalog (KO/EN/JA) and the server design system.
 *
 * <p><b>색 규칙 (노랑·흰색 투톤)</b> — 강조·값·타이틀 {@code §e}, 본문 {@code §f},
 * 보조 설명 {@code §7}, 프레임·화살표 {@code §8}, 오류만 {@code §c}(가독성 예외).
 * METEUS 그라데이션(MOTD/탭 헤더/스코어보드 타이틀)은 브랜드 요소로 제외.
 *
 * <p>Format strings use {@link String#format} placeholders. The language of a
 * player is resolved through the resolver installed at boot; without one (unit
 * tests) everything falls back to Korean.
 */
public final class Messages {
    private static final Map<String, String[]> CATALOG = new ConcurrentHashMap<>(192);
    private static volatile Function<Player, Lang> langResolver;

    private Messages() {
    }

    public static void setLangResolver(Function<Player, Lang> resolver) {
        langResolver = resolver;
    }

    public static Lang langOf(Player player) {
        Function<Player, Lang> resolver = langResolver;
        if (resolver == null || player == null) return Lang.KO;
        Lang lang = resolver.apply(player);
        return lang != null ? lang : Lang.KO;
    }

    public static String raw(Lang lang, String key) {
        String[] entry = CATALOG.get(key);
        if (entry == null) return key;
        return entry[lang.ordinal()];
    }

    public static String fmt(Lang lang, String key, Object... args) {
        String raw = raw(lang, key);
        return args.length == 0 ? raw : String.format(raw, args);
    }

    /** Localized legacy-coded message for the player's language. */
    public static Component msg(Player player, String key, Object... args) {
        return net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(fmt(langOf(player), key, args));
    }

    private static void put(String key, String ko, String en, String ja) {
        CATALOG.put(key, new String[]{ko, en, ja});
    }

    static {
        // ── 공통 ──────────────────────────────────────────────────────────
        put("common.separator",
                "§8" + "─".repeat(28),
                "§8" + "─".repeat(28),
                "§8" + "─".repeat(28));

        // ── 대기열 / 듀얼 ─────────────────────────────────────────────────
        put("queue.joined",
                "§e%s §f대기열에 입장했습니다 §7(대기 %d명)",
                "§fJoined the §e%s §fqueue §7(%d waiting)",
                "§e%s §fキューに参加しました §7(待機 %d人)");
        put("queue.left",
                "§f대기열에서 나갔습니다.",
                "§fLeft the queue.",
                "§fキューから退出しました。");
        put("queue.already_in_duel",
                "§c이미 듀얼 중입니다.",
                "§cYou are already in a duel.",
                "§cすでにデュエル中です。");

        put("duel.invite.self",
                "§c자기 자신은 초대할 수 없습니다.",
                "§cYou cannot invite yourself.",
                "§c自分自身は招待できません。");
        put("duel.invite.busy",
                "§c플레이어가 이미 듀얼 중입니다.",
                "§cThat player is already in a duel.",
                "§cそのプレイヤーはデュエル中です。");
        put("duel.invite.sent",
                "§f%s§7님에게 듀얼 초대를 보냈습니다.",
                "§fDuel invite sent to §e%s§f.",
                "§e%s§fさんにデュエル招待を送りました。");
        put("duel.invite.title",
                "  §e§l★ 듀얼 초대",
                "  §e§l★ DUEL INVITE",
                "  §e§l★ デュエル招待");
        put("duel.invite.from",
                "§f보낸이 §8» §e%s",
                "§fFrom §8» §e%s",
                "§f送信者 §8» §e%s");
        put("duel.invite.kit",
                "§f킷 §8» §e%s",
                "§fKit §8» §e%s",
                "§fキット §8» §e%s");
        put("duel.invite.goal",
                "§f목표 §8» §e%d점",
                "§fFirst to §8» §e%d",
                "§f目標 §8» §e%d点");
        put("duel.invite.accept",
                "§e§l[ 수락하기 ]",
                "§e§l[ ACCEPT ]",
                "§e§l[ 承諾する ]");
        put("duel.invite.accept_hover",
                "§f클릭하여 듀얼을 수락합니다",
                "§fClick to accept the duel",
                "§fクリックしてデュエルを承諾します");
        put("duel.invite.expired_sender",
                "§c%s님이 응답하지 않아 초대가 만료되었습니다.",
                "§cInvite expired — %s did not respond.",
                "§c%sさんが応答しなかったため、招待は期限切れになりました。");
        put("duel.invite.expired_target",
                "§c%s님의 초대가 만료되었습니다.",
                "§cThe invite from %s has expired.",
                "§c%sさんからの招待は期限切れになりました。");
        put("duel.invite.none",
                "§c해당 플레이어의 초대가 없습니다.",
                "§cNo invite from that player.",
                "§cそのプレイヤーからの招待はありません。");
        put("duel.invite.offline",
                "§c상대방이 오프라인입니다.",
                "§cThat player is offline.",
                "§c相手はオフラインです。");
        put("duel.invite.denied",
                "§f듀얼 초대를 거절했습니다.",
                "§fDuel invite declined.",
                "§fデュエル招待を断りました。");
        put("duel.invite.denied_sender",
                "§c%s님이 듀얼 초대를 거절했습니다.",
                "§c%s declined your duel invite.",
                "§c%sさんがデュエル招待を断りました。");

        put("duel.match.title",
                "  §e§l★ 듀얼 매치 ★",
                "  §e§l★ DUEL MATCH ★",
                "  §e§l★ デュエルマッチ ★");
        put("duel.match.opponent",
                "§f상대 §8» §e%s",
                "§fOpponent §8» §e%s",
                "§f対戦相手 §8» §e%s");
        put("duel.match.goal_ranked",
                "§f목표 §8» §e%d점 §7(랭크)",
                "§fFirst to §8» §e%d §7(Ranked)",
                "§f目標 §8» §e%d点 §7(ランク戦)");
        put("duel.match.goal_friendly",
                "§f목표 §8» §e%d점 §7(친선)",
                "§fFirst to §8» §e%d §7(Friendly)",
                "§f目標 §8» §e%d点 §7(フレンドリー)");
        put("duel.round.win",
                "§7라운드 종료 §8» §e%s §f+1점 §8(§e%d §7- §e%d§8)",
                "§7Round over §8» §e%s §f+1 §8(§e%d §7- §e%d§8)",
                "§7ラウンド終了 §8» §e%s §f+1点 §8(§e%d §7- §e%d§8)");
        // Compact ELO/coin line shown right under the kill log (a "└" continuation of it).
        put("duel.win.elo",
                "§8 └ §7ELO §f%3$d §a(+%4$d)§8 · §6+50 코인",
                "§8 └ §7ELO §f%3$d §a(+%4$d)§8 · §6+50 coins",
                "§8 └ §7ELO §f%3$d §a(+%4$d)§8 · §6+50コイン");
        put("duel.lose.elo",
                "§8 └ §7ELO §f%3$d §c(%4$d)",
                "§8 └ §7ELO §f%3$d §c(%4$d)",
                "§8 └ §7ELO §f%3$d §c(%4$d)");
        put("duel.win.friendly",
                "§8 └ §a승리 §7· 친선전 (ELO 변동 없음)",
                "§8 └ §aVICTORY §7· Friendly (no ELO change)",
                "§8 └ §a勝利 §7· フレンドリー (ELO変動なし)");
        put("duel.lose.friendly",
                "§8 └ §c패배 §7· 친선전 (ELO 변동 없음)",
                "§8 └ §cDEFEAT §7· Friendly (no ELO change)",
                "§8 └ §c敗北 §7· フレンドリー (ELO変動なし)");
        put("duel.none",
                "§c진행 중인 듀얼이 없습니다.",
                "§cYou are not in a duel.",
                "§c進行中のデュエルはありません。");
        put("duel.emergency_stop",
                "§c[비상정지] 설정이 켜져 있어 듀얼을 중지합니다.",
                "§c[Emergency] Duel stopped (emergency stop enabled).",
                "§c[緊急停止] 設定が有効のため、デュエルを中止します。");

        // ── 카운트다운 ───────────────────────────────────────────────────
        put("countdown.freeze",
                "§f움직임 고정 중",
                "§fGet ready...",
                "§f移動固定中");

        // ── 전투 차단 ────────────────────────────────────────────────────
        put("combat.block.countdown",
                "§c카운트다운 중에는 공격할 수 없습니다.",
                "§cYou can't attack during the countdown.",
                "§cカウントダウン中は攻撃できません。");
        put("combat.block.party",
                "§c파티원은 공격할 수 없습니다.",
                "§cYou can't attack party members.",
                "§cパーティーメンバーは攻撃できません。");

        // ── Kit FFA ─────────────────────────────────────────────────────
        put("ffa.start",
                "§e[Kit FFA] §f%s§7님과 전투가 시작되었습니다!",
                "§e[Kit FFA] §fFight started against §e%s§f!",
                "§e[Kit FFA] §f%s§fさんとの戦闘が始まりました！");
        put("ffa.challenge.sent",
                "§e[Kit FFA] §f%s§7님에게 결투를 신청했습니다 §7(상대가 맞받아치면 시작)",
                "§e[Kit FFA] §fChallenge sent to §e%s §7(starts when they hit back)",
                "§e[Kit FFA] §f%s§fさんに決闘を申請しました §7(相手が打ち返すと開始)");
        put("ffa.challenge.received",
                "§e[Kit FFA] §f%s§7님이 결투를 신청했습니다 §7(때려서 수락)",
                "§e[Kit FFA] §e%s §fchallenged you §7(hit back to accept)",
                "§e[Kit FFA] §f%s§fさんから決闘の申請です §7(攻撃して承諾)");
        put("ffa.end",
                "§7[Kit FFA] 전투가 종료되었습니다.",
                "§7[Kit FFA] Fight ended.",
                "§7[Kit FFA] 戦闘が終了しました。");
        put("ffa.kit.required",
                "§c먼저 Kit FFA 킷을 선택해야 합니다.",
                "§cSelect a kit first.",
                "§c先にキットを選択してください。");
        put("ffa.kit.same_only",
                "§c같은 킷을 사용 중인 상대와만 대결할 수 있습니다.",
                "§cYou can only fight players using the same kit.",
                "§c同じキットの相手としか対戦できません。");
        put("ffa.kit.none_selected",
                "§c선택된 킷이 없습니다.",
                "§cNo kit selected.",
                "§cキットが選択されていません。");
        put("ffa.kit.select_failed",
                "§c킷 선택에 실패했습니다.",
                "§cFailed to select kit.",
                "§cキットの選択に失敗しました。");
        put("ffa.kit.in_combat",
                "§c전투 중에는 킷을 바꿀 수 없습니다.",
                "§cYou can't change kits during combat.",
                "§c戦闘中はキットを変更できません。");
        // Compact ELO line shown right under the kill log (a "└" continuation of it). FFA has no coins.
        put("ffa.win.elo",
                "§8 └ §7ELO §f%3$d §a(+%4$d)",
                "§8 └ §7ELO §f%3$d §a(+%4$d)",
                "§8 └ §7ELO §f%3$d §a(+%4$d)");
        put("ffa.lose.elo",
                "§8 └ §7ELO §f%3$d §c(%4$d)",
                "§8 └ §7ELO §f%3$d §c(%4$d)",
                "§8 └ §7ELO §f%3$d §c(%4$d)");

        // ── 킷 선택 메뉴 (킷 이름만 영어, 본문은 현지화) ──────────────────
        put("kit.menu.title", "킷 선택", "Kit Select", "キット選択");
        put("kit.menu.using",
                "§7현재 §e%d§7명이 사용 중",
                "§e%d §7playing now",
                "§7現在 §e%d§7人がプレイ中");
        put("kit.menu.select",
                "§e좌클릭 §8» §f선택",
                "§eLeft-click §8» §fSelect",
                "§e左クリック §8» §f選択");
        put("kit.menu.customize",
                "§6우클릭 §8» §f배치 편집",
                "§6Right-click §8» §fCustomize",
                "§6右クリック §8» §f配置編集");
        put("kit.menu.reset",
                "§cShift+우클릭 §8» §f배치 초기화",
                "§cShift+Right §8» §fReset layout",
                "§cShift+右クリック §8» §f配置リセット");
        put("kit.menu.blocked_hint",
                "§7구버전 클라이언트 보호를 위해 제한됩니다.",
                "§7Restricted to protect older clients.",
                "§7旧バージョン保護のため制限されます。");
        put("kit.selected",
                "§e[Kit FFA] §f%s §7킷을 선택했습니다.",
                "§e[Kit FFA] §fSelected §e%s§f.",
                "§e[Kit FFA] §f%s §7キットを選択しました。");
        put("kit.layout_reset",
                "§e[Kit FFA] §f%s §7배치를 초기화했습니다.",
                "§e[Kit FFA] §fReset §e%s §flayout.",
                "§e[Kit FFA] §f%s §7配置をリセットしました。");

        // 킷 제한 사유 (평문 — 호출부가 색을 입힘)
        put("kit.block.unknown_version",
                "프록시가 실제 클라이언트 버전을 전달할 때까지 MACE 킷을 사용할 수 없습니다.",
                "MACE kit is disabled until the proxy forwards your real client version.",
                "プロキシが実際のクライアントバージョンを伝えるまでMACEキットは使用できません。");
        put("kit.block.needs_1_21",
                "MACE 킷은 메이스와 윈드 차지를 사용하므로 1.21 이상이 필요합니다.",
                "MACE kit requires Minecraft 1.21+ because it uses the mace and wind charges.",
                "MACEキットはメイスとウィンドチャージを使うため1.21以上が必要です。");
        put("kit.block.other",
                "§c%s§7님은 §e%s §7킷을 사용할 수 없습니다 §8» §f%s",
                "§c%s §7can't use §e%s §8» §f%s",
                "§c%s§7さんは §e%s §7キットを使えません §8» §f%s");
        put("kit.block.other_warn",
                "§e%s§7님이 §e%s §7킷을 사용하려 했지만 당신의 버전이 지원하지 않습니다.",
                "§e%s §7tried to use §e%s§7, but your version doesn't support it.",
                "§e%s§7さんが §e%s §7キットを使おうとしましたが、あなたのバージョンが未対応です。");
        put("kit.block.self_ctx",
                "§e%s §7킷은 당신의 클라이언트 버전이 지원하지 않습니다.",
                "§7Your client doesn't fully support §e%s§7.",
                "§e%s §7キットはあなたのバージョンが未対応です。");

        // ── 로비 아이템 ──────────────────────────────────────────────────
        put("item.kit.name", "§a§l킷 선택", "§a§lKit Select", "§a§lキット選択");
        put("item.kit.lore",
                "§7우클릭하여 킷을 선택하세요.",
                "§7Right-click to choose a kit.",
                "§7右クリックでキットを選択。");
        put("item.duel.name", "§b§l듀얼", "§b§lDuel", "§b§lデュエル");
        put("item.duel.lore",
                "§7우클릭하여 듀얼에 참가하세요.",
                "§7Right-click to join duels.",
                "§7右クリックでデュエルに参加。");
        put("item.menu.name", "§d§l통합 메뉴", "§d§lMain Menu", "§d§lメインメニュー");
        put("item.menu.lore",
                "§7우클릭하여 서버 기능을 이용하세요.",
                "§7Right-click to open the server menu.",
                "§7右クリックでサーバーメニューを開く。");
        put("item.cosmetic.name", "§6§l치장품", "§6§lCosmetics", "§6§lコスメ");
        put("item.cosmetic.lore",
                "§7우클릭하여 치장품을 확인하세요.",
                "§7Right-click to browse cosmetics.",
                "§7右クリックでコスメを確認。");

        // ── 스코어보드 라벨 (색 없음 — 빌더에서 §f라벨/§e값 적용) ─────────
        put("sb.rank", "랭크", "Rank", "ランク");
        put("sb.kd", "킬뎃", "KDR", "K/D");
        put("sb.coins", "코인", "Coins", "コイン");
        put("sb.tokens", "토큰", "Tokens", "トークン");
        put("sb.kills", "킬", "Kills", "キル");
        put("sb.deaths", "데스", "Deaths", "デス");
        put("sb.opponent", "상대", "Enemy", "相手");
        put("sb.distance", "거리", "Range", "距離");
        put("sb.kit", "킷", "Kit", "キット");
        put("sb.streak", "연속킬", "Streak", "連続キル");
        put("sb.best", "최고", "Best", "最高");
        put("sb.score", "스코어", "Score", "スコア");
        put("sb.goal", "목표", "Goal", "目標");
        put("sb.none", "없음", "None", "なし");
        put("sb.team.red", "§c■ 레드", "§c■ RED", "§c■ レッド");
        put("sb.team.blue", "§9■ 블루", "§9■ BLUE", "§9■ ブルー");
        put("sb.team.red_full", "§c■ 레드 팀", "§c■ RED TEAM", "§c■ レッドチーム");
        put("sb.team.blue_full", "§9■ 블루 팀", "§9■ BLUE TEAM", "§9■ ブルーチーム");
        put("sb.more", "§7외 %d명", "§7+%d more", "§7他%d人");
        put("sb.ping.red", "레드 팀 핑", "Red team ping", "レッドチームPing");
        put("sb.ping.blue", "블루 팀 핑", "Blue team ping", "ブルーチームPing");
        put("sb.goal_value", "%d점", "%d", "%d点");

        // ── 탭 ──────────────────────────────────────────────────────────
        put("tab.online",
                "§e§l%d§r §7명 접속 중",
                "§e§l%d §7online",
                "§e§l%d§r §7人が接続中");
        put("tab.subtitle",
                "§7PvP 서버",
                "§7PvP Server",
                "§7PvPサーバー");

        // ── 설정 GUI ─────────────────────────────────────────────────────
        put("settings.title", "개인 설정", "Settings", "個人設定");
        put("settings.lang.name", "§e§l언어", "§e§lLanguage", "§e§l言語");
        put("settings.lang.current",
                "§f현재 §8» §e%s",
                "§fCurrent §8» §e%s",
                "§f現在 §8» §e%s");
        put("settings.lang.click",
                "§7클릭하여 변경",
                "§7Click to change",
                "§7クリックで変更");
        put("settings.lang.changed",
                "§e언어가 §f한국어§e로 변경되었습니다.",
                "§eLanguage set to §fEnglish§e.",
                "§e言語を§f日本語§eに変更しました。");
        put("settings.toggle.on", "§e켜짐", "§eON", "§eオン");
        put("settings.toggle.off", "§7꺼짐", "§7OFF", "§7オフ");
        put("settings.state",
                "§f현재 §8» %s",
                "§fCurrent §8» %s",
                "§f現在 §8» %s");
        put("settings.toggle.click",
                "§7클릭하여 토글",
                "§7Click to toggle",
                "§7クリックで切替");
        put("settings.changed.on",
                "§f%s §8» §e켜짐",
                "§f%s §8» §eON",
                "§f%s §8» §eオン");
        put("settings.changed.off",
                "§f%s §8» §7꺼짐",
                "§f%s §8» §7OFF",
                "§f%s §8» §7オフ");
        put("settings.killmsg.name", "§e§l킬 메시지 스타일", "§e§lKill Message Style", "§e§lキルメッセージ");
        put("settings.killmsg.lore",
                "§7처치 시 표시되는 메시지|§7형식을 변경합니다.",
                "§7Change the message shown|§7when you defeat someone.",
                "§7撃破時に表示されるメッセージ|§7形式を変更します。");
        put("settings.killmsg.click",
                "§7클릭하여 설정 창 열기",
                "§7Click to open",
                "§7クリックで開く");
        put("settings.back", "§c뒤로가기", "§cBack", "§c戻る");
        put("settings.emergency.name", "§e§l비상 정지", "§e§lEmergency Stop", "§e§l緊急停止");
        put("settings.emergency.lore",
                "§7서버 비상 시 진행 중인 매치를|§7자동으로 중단합니다.",
                "§7Automatically stops your match|§7during a server emergency.",
                "§7サーバー緊急時に進行中のマッチを|§7自動的に中断します。");
        put("settings.samekit.name", "§e§l같은 킷만 보기", "§e§lSame-Kit Only", "§e§l同キットのみ表示");
        put("settings.samekit.lore",
                "§7Kit FFA에서 같은 킷 플레이어만|§7보이도록 합니다.",
                "§7Only show players using the same|§7kit in Kit FFA.",
                "§7Kit FFAで同じキットのプレイヤー|§7のみ表示します。");
        put("settings.tier.name", "§e§l티어 표시", "§e§lShow Tier", "§e§lティア表示");
        put("settings.tier.lore",
                "§7네임태그에 티어를 표시합니다.",
                "§7Show your tier on the nametag.",
                "§7ネームタグにティアを表示します。");
        put("settings.guild.name", "§e§l길드 표시", "§e§lShow Guild", "§e§lギルド表示");
        put("settings.guild.lore",
                "§7네임태그에 길드를 표시합니다.",
                "§7Show your guild on the nametag.",
                "§7ネームタグにギルドを表示します。");
    }
}
