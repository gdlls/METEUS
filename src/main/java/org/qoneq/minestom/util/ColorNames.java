package org.qoneq.minestom.util;

import net.kyori.adventure.text.format.NamedTextColor;

import java.util.List;
import java.util.Locale;

/**
 * 색상 이름 ↔ NamedTextColor 변환 (랭크 색상 / 채팅 색상 등 공용).
 * 영문·한글 모두 지원하며, "none"/"기본"/"해제" 는 null(해제)을 뜻한다.
 */
public final class ColorNames {
    private ColorNames() {
    }

    /** 색상 이름 파싱. 알 수 없거나 해제 단어면 null. */
    public static NamedTextColor parse(String name) {
        if (name == null) return null;
        String key = name.toLowerCase(Locale.ROOT).replaceAll("[\\s_-]", "");
        return switch (key) {
            case "red", "빨강", "빨간색", "빨강색" -> NamedTextColor.RED;
            case "gold", "orange", "주황", "주황색" -> NamedTextColor.GOLD;
            case "yellow", "노랑", "노란색", "노랑색" -> NamedTextColor.YELLOW;
            case "green", "lime", "초록", "초록색" -> NamedTextColor.GREEN;
            case "aqua", "cyan", "하늘", "하늘색" -> NamedTextColor.AQUA;
            case "blue", "파랑", "파란색", "파랑색" -> NamedTextColor.BLUE;
            case "lightpurple", "pink", "분홍", "분홍색" -> NamedTextColor.LIGHT_PURPLE;
            case "darkpurple", "purple", "보라", "보라색" -> NamedTextColor.DARK_PURPLE;
            case "white", "흰색", "흰" -> NamedTextColor.WHITE;
            case "gray", "grey", "회색", "회" -> NamedTextColor.GRAY;
            case "darkgray", "darkgrey", "진회색", "진회" -> NamedTextColor.DARK_GRAY;
            case "black", "검정", "검은색" -> NamedTextColor.BLACK;
            case "none", "기본", "해제" -> null;
            default -> null;
        };
    }

    /** 색상 해제 단어 여부 (parse 가 null 을 반환하는 다른 경우와 구분). */
    public static boolean isClearName(String name) {
        if (name == null) return false;
        String key = name.toLowerCase(Locale.ROOT).replaceAll("[\\s_-]", "");
        return key.equals("none") || key.equals("기본") || key.equals("해제");
    }

    /** 명령어 제안용 색상 이름 목록. */
    public static List<String> names() {
        return List.of("red", "gold", "yellow", "green", "aqua", "blue",
                "pink", "purple", "white", "gray", "black", "none");
    }
}
