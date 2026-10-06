package kr.meteus.core.chat;

import java.util.List;
import java.util.Optional;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * The PvP server's banned-word list. Changes from the original: "장애" is gone (it matched everyday
 * words such as 장애물 and banned people for a week) and short ASCII words only match as whole words.
 */
public final class ChatFilter {
    private static final List<String> WORDS = List.of(
        "ㅅㅂ", "시발", "씨발", "병신", "ㅂㅅ", "애미", "느금마", "니애미", "ㄴㄱㅁ", "느금 ㅄ",
        "지랄", "ㅈㄹ", "개새끼", "ㄱㅅㄲ", "좆", "ㅈㄴ", "존나", "버러지", "앰창", "엠창",
        "fuck", "shit", "bitch", "asshole", "ez", "cunt", "retard", "stfu", "nigger", "faggot", "suck my");
    private static final String MOTHER_INSULT = "ㅇㅁ(?:없|뒤[졌짐져]|죽[었어은]|디[졌짐져])";

    private final Pattern pattern;

    public ChatFilter() {
        StringBuilder sb = new StringBuilder();
        for (String word : WORDS) {
            boolean shortAscii = word.length() <= 3 && word.chars().allMatch(c -> c < 128);
            sb.append(shortAscii ? "\\b" + Pattern.quote(word) + "\\b" : Pattern.quote(word)).append('|');
        }
        sb.append(MOTHER_INSULT);
        pattern = Pattern.compile(sb.toString(), Pattern.CASE_INSENSITIVE | Pattern.UNICODE_CASE);
    }

    /** The offending word, if the message contains one. */
    public Optional<String> find(String message) {
        Matcher m = pattern.matcher(message);
        return m.find() ? Optional.of(m.group()) : Optional.empty();
    }
}
