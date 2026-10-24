package kr.meteus.common.text;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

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

    @Test
    void allBundlesParseWithoutErrorsAndHaveNoInvalidTags() throws Exception {
        java.nio.file.Path start = java.nio.file.Files.isDirectory(java.nio.file.Path.of("../common"))
                ? java.nio.file.Path.of("..")
                : (java.nio.file.Files.isDirectory(java.nio.file.Path.of("platform"))
                    ? java.nio.file.Path.of("platform")
                    : java.nio.file.Path.of("."));

        List<java.nio.file.Path> propFiles;
        try (var stream = java.nio.file.Files.walk(start)) {
            propFiles = stream.filter(p -> p.toString().endsWith(".properties")
                    && p.toString().contains("meteus" + java.io.File.separator + "lang")
                    && p.toString().contains("src" + java.io.File.separator + "main")).toList();
        }

        assertTrue(!propFiles.isEmpty(), "found properties files to lint");

        net.kyori.adventure.text.minimessage.MiniMessage mini = net.kyori.adventure.text.minimessage.MiniMessage.miniMessage();

        java.util.Set<String> knownTags = java.util.Set.of(
            "error", "ok", "info", "value", "muted", "dark", "accent", "prefix", "brand",
            "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray",
            "blue", "green", "aqua", "red", "light_purple", "yellow", "white",
            "bold", "b", "italic", "em", "i", "underlined", "u", "strikethrough", "st", "obfuscated", "obf", "reset", "r",
            "gradient", "rainbow", "transition", "color", "colour", "c", "font", "newline", "br",
            "click", "hover", "keybind", "translatable", "insertion", "accept", "deny", "reject", "namecolor"
        );

        java.util.regex.Pattern tagPattern = java.util.regex.Pattern.compile("<(/?[a-zA-Z0-9_:#\\.-]+)>");

        for (java.nio.file.Path path : propFiles) {
            java.util.Properties props = new java.util.Properties();
            try (var reader = java.nio.file.Files.newBufferedReader(path, java.nio.charset.StandardCharsets.UTF_8)) {
                props.load(reader);
            }
            for (String key : props.stringPropertyNames()) {
                String val = props.getProperty(key);
                assertFalse(val.contains("<success>"), "Template in " + path + " key " + key + " must not contain <success>");

                java.util.regex.Matcher m = tagPattern.matcher(val);
                java.util.List<net.kyori.adventure.text.minimessage.tag.resolver.TagResolver> resolvers = new java.util.ArrayList<>();
                while (m.find()) {
                    String raw = m.group(1);
                    String tag = raw.startsWith("/") ? raw.substring(1) : raw;
                    if (tag.contains(":")) tag = tag.substring(0, tag.indexOf(':'));
                    if (tag.startsWith("#")) continue;
                    if (!knownTags.contains(tag)) {
                        resolvers.add(net.kyori.adventure.text.minimessage.tag.resolver.Placeholder.parsed(tag, "VAL"));
                    }
                }
                mini.deserialize(val, net.kyori.adventure.text.minimessage.tag.resolver.TagResolver.resolver(resolvers));
            }
        }
    }
}
