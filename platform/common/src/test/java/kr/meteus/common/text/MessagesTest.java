package kr.meteus.common.text;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;

import java.time.Duration;
import java.util.ArrayList;
import java.util.List;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer;
import org.junit.jupiter.api.Test;

class MessagesTest {
    private static String plain(Component c) {
        return PlainTextComponentSerializer.plainText().serialize(c);
    }

    @Test
    void bundleLoadsAndFillsArguments() throws Exception {
        List<String> warnings = new ArrayList<>();
        Messages messages = Messages.load(getClass().getClassLoader(), warnings::add, "meteus/lang/ko.properties");
        Component usage = messages.get("common.usage", Messages.arg("usage", "/msg <플레이어>"));
        assertEquals("사용법: /msg <플레이어>", plain(usage)); // unparsed: player text stays literal
        assertEquals(NamedTextColor.RED, usage.color() != null ? usage.color() : usage.children().getFirst().color());
        assertEquals("missing.key", plain(messages.get("missing.key")));
        assertEquals(List.of("missing message key missing.key"), warnings);
    }

    @Test
    void prefixIsAvailableEverywhere() throws Exception {
        Messages messages = Messages.load(getClass().getClassLoader(), w -> { }, "meteus/lang/ko.properties");
        assertEquals("METEUS » 안녕", plain(messages.parse("<prefix> 안녕")));
    }

    @Test
    void durationsParseAndPrint() {
        assertEquals(Duration.ofHours(36), Durations.parse("1d12h"));
        assertNull(Durations.parse("영구"));
        assertThrows(IllegalArgumentException.class, () -> Durations.parse("12"));
        assertEquals("1일 12시간", Durations.korean(Duration.ofHours(36)));
        assertEquals("5분 3초", Durations.korean(Duration.ofSeconds(303)));
    }
}
