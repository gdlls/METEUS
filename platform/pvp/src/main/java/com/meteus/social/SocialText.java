package com.meteus.social;

import com.meteus.util.Text;
import net.kyori.adventure.text.Component;

/**
 * 친구·파티·파티 배틀 공용 메시지 템플릿.
 *
 * <p>채널별 접두사 색을 한 곳에서 고정한다: 친구 = 아쿠아, 파티 = 하늘색, 배틀 = 금색.
 * 사용자 입력(닉네임/채팅)은 반드시 {@link Text#escape(String)} 를 거친다.</p>
 */
public final class SocialText {

    public static final String FRIEND_PREFIX = "<dark_gray>[<aqua>친구</aqua>]</dark_gray> <reset>";
    public static final String PARTY_PREFIX = "<dark_gray>[<#55FFFF>파티</#55FFFF>]</dark_gray> <reset>";
    public static final String BATTLE_PREFIX = "<dark_gray>[<gold>파티전</gold>]</dark_gray> <reset>";
    public static final String BLOCK_PREFIX = "<dark_gray>[<red>차단</red>]</dark_gray> <reset>";
    public static final String PREFIX = FRIEND_PREFIX;

    public static final String SEP = "<dark_gray>──────────────────────</dark_gray>";

    private SocialText() {}

    public static Component friend(String msg) { return Text.mini(FRIEND_PREFIX + msg); }
    public static Component party(String msg) { return Text.mini(PARTY_PREFIX + msg); }
    public static Component battle(String msg) { return Text.mini(BATTLE_PREFIX + msg); }
    public static Component block(String msg) { return Text.mini(BLOCK_PREFIX + msg); }

    /** 민트색 클릭 버튼. hover 는 작은따옴표 없이 넘긴다. */
    public static String button(String label, String command, String hover, String color) {
        return "<click:run_command:'" + command + "'>"
                + "<hover:show_text:'" + hover + "'>"
                + "<" + color + "><bold>" + label + "</bold></" + color + ">"
                + "</hover></click>";
    }

    /** 친구 요청 알림(수락/거절 버튼 포함). */
    public static Component friendRequest(String fromName) {
        String n = Text.escape(fromName);
        return Text.mini(FRIEND_PREFIX + "<white>" + n + "</white><gray>님이 친구 요청을 보냈습니다.</gray><newline>"
                + "  " + button("[ 수락 ]", "/friend accept " + n, "클릭하여 친구 요청을 수락합니다", "green")
                + "   <dark_gray>|</dark_gray>   "
                + button("[ 거절 ]", "/friend deny " + n, "클릭하여 친구 요청을 거절합니다", "red")
                + "   <dark_gray>|</dark_gray>   "
                + button("[ 차단 ]", "/friend block " + n, "이 플레이어의 요청을 모두 무시합니다", "gray"));
    }

    /** 파티 초대 알림(수락/거절 버튼 포함). */
    public static Component partyInvite(String inviterName, String leaderName, int members) {
        String i = Text.escape(inviterName);
        String l = Text.escape(leaderName);
        return Text.mini(PARTY_PREFIX + "<white>" + i + "</white><gray>님이 파티에 초대했습니다. "
                + "</gray><dark_gray>(파티장 " + l + " · " + members + "명)</dark_gray><newline>"
                + "  " + button("[ 수락 ]", "/party accept", "클릭하여 파티에 참가합니다", "aqua")
                + "   <dark_gray>|</dark_gray>   "
                + button("[ 거절 ]", "/party deny", "클릭하여 초대를 거절합니다", "red"));
    }

    /** 파티 대항전 도전장. */
    public static Component battleChallenge(String challengerLeader, String kitName, int size) {
        String c = Text.escape(challengerLeader);
        String k = Text.escape(kitName);
        return Text.mini(BATTLE_PREFIX + "<gold><bold>⚔ 파티 대항전 도전장</bold></gold><newline>"
                + "<white>" + c + "</white><gray>님의 파티가 </gray><yellow>" + k + "</yellow>"
                + "<gray> 킷으로 대전을 신청했습니다. </gray><dark_gray>(" + size + "명)</dark_gray><newline>"
                + "  " + button("[ 수락 ]", "/pb accept", "클릭하여 파티 대항전을 수락합니다", "gold")
                + "   <dark_gray>|</dark_gray>   "
                + button("[ 거절 ]", "/pb deny", "클릭하여 도전장을 거절합니다", "red"));
    }

    /** 파티 전용 채팅 한 줄. */
    public static Component partyChat(String name, String message) {
        return partyChat(name, message, false);
    }

    public static Component partyChat(String name, String message, boolean defaultRank) {
        String color = defaultRank ? "gray" : "white";
        return Text.mini("<#55FFFF>[파티]</#55FFFF> <" + color + ">" + Text.escape(name) + "</" + color + "><gray>: </gray>"
                + "<#C2FFFF>" + Text.escape(message) + "</#C2FFFF>");
    }

    /** 친구 전용 채팅 한 줄. */
    public static Component friendChat(String name, String message) {
        return friendChat(name, message, false);
    }

    public static Component friendChat(String name, String message, boolean defaultRank) {
        String color = defaultRank ? "gray" : "white";
        return Text.mini("<aqua>[친구]</aqua> <" + color + ">" + Text.escape(name) + "</" + color + "><gray>: </gray>"
                + "<#A8E8EA>" + Text.escape(message) + "</#A8E8EA>");
    }
}
