package kr.meteus.common.text;

import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;
import java.util.Properties;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Consumer;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.ComponentLike;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextColor;
import net.kyori.adventure.text.minimessage.MiniMessage;
import net.kyori.adventure.text.minimessage.tag.Tag;
import net.kyori.adventure.text.minimessage.tag.resolver.Placeholder;
import net.kyori.adventure.text.minimessage.tag.resolver.TagResolver;

/**
 * Korean message bundle: MiniMessage templates from UTF-8 {@code .properties} files
 * ({@code meteus/lang/ko.properties} in common plus one per module). Every template can use
 * {@code <prefix>} and the shared colour tags defined by {@code tag.*} keys
 * (e.g. {@code tag.accent=#FFB908} makes {@code <accent>} available).
 */
public final class Messages {
    private static final MiniMessage MINI = MiniMessage.miniMessage();

    private final Map<String, String> templates;
    private final TagResolver shared;
    private final Set<String> reportedMissing = ConcurrentHashMap.newKeySet();
    private final Map<String, Component> zeroArgCache = new ConcurrentHashMap<>();
    private final Consumer<String> warn;

    private Messages(Map<String, String> templates, Consumer<String> warn) {
        this.templates = Map.copyOf(templates);
        this.warn = warn;
        TagResolver.Builder builder = TagResolver.builder();
        templates.forEach((key, value) -> {
            if (!key.startsWith("tag.")) return;
            TextColor color = value.startsWith("#") ? TextColor.fromHexString(value) : NamedTextColor.NAMES.value(value);
            if (color == null) throw new IllegalArgumentException(key + " is not a colour: " + value);
            builder.resolver(TagResolver.resolver(key.substring(4), Tag.styling(color)));
        });
        TagResolver colours = builder.build();
        Component prefix = MINI.deserialize(templates.getOrDefault("prefix", ""), colours);
        this.shared = TagResolver.resolver(colours, Placeholder.component("prefix", prefix));
    }

    /** A bundle file and the class loader that can see it (modules see their own jar only). */
    public record Bundle(ClassLoader loader, String resource) {}

    /** Loads the bundles in order from one class loader; a later bundle may not redefine an earlier key. */
    public static Messages load(ClassLoader loader, Consumer<String> warn, String... resources) throws IOException {
        Bundle[] bundles = new Bundle[resources.length];
        for (int i = 0; i < resources.length; i++) bundles[i] = new Bundle(loader, resources[i]);
        return load(warn, bundles);
    }

    public static Messages load(Consumer<String> warn, Bundle... bundles) throws IOException {
        Map<String, String> templates = new HashMap<>();
        for (Bundle bundle : bundles) {
            String resource = bundle.resource();
            try (InputStream in = bundle.loader().getResourceAsStream(resource)) {
                if (in == null) throw new IOException("missing message bundle " + resource);
                Properties properties = new Properties();
                try (Reader reader = new InputStreamReader(in, StandardCharsets.UTF_8)) {
                    properties.load(reader);
                }
                for (String key : properties.stringPropertyNames()) {
                    if (templates.putIfAbsent(key, properties.getProperty(key)) != null) {
                        throw new IOException("message key " + key + " is defined twice (" + resource + ")");
                    }
                }
            }
        }
        return new Messages(templates, warn);
    }

    public boolean has(String key) {
        return templates.containsKey(key);
    }

    /** The message for {@code key} with its {@code <name>} placeholders filled from {@code args}. */
    public Component get(String key, TagResolver... args) {
        if (args.length == 0) {
            Component cached = zeroArgCache.get(key);
            if (cached != null) return cached;
        }
        String template = templates.get(key);
        if (template == null) {
            if (reportedMissing.add(key)) warn.accept("missing message key " + key);
            return Component.text(key);
        }
        Component component = MINI.deserialize(template, TagResolver.resolver(shared, TagResolver.resolver(args)));
        if (args.length == 0) {
            zeroArgCache.put(key, component);
        }
        return component;
    }

    /** Parses ad-hoc MiniMessage (menu labels from content files) with the shared tags. */
    public Component parse(String miniMessage, TagResolver... args) {
        return MINI.deserialize(miniMessage, TagResolver.resolver(shared, TagResolver.resolver(args)));
    }

    /** A text placeholder; the value is inserted as plain text, never parsed (player input is safe). */
    public static TagResolver arg(String name, Object value) {
        return Placeholder.unparsed(name, String.valueOf(value));
    }

    /** A component placeholder. */
    public static TagResolver arg(String name, ComponentLike value) {
        return Placeholder.component(name, value);
    }

    /**
     * A tag that makes its content run {@code command} when clicked: {@code <accept>[수락]</accept>}.
     * (MiniMessage does not fill placeholders inside click arguments, so commands with names go here.)
     */
    public static TagResolver click(String name, String command) {
        return Placeholder.styling(name, net.kyori.adventure.text.event.ClickEvent.runCommand(command));
    }

    /**
     * A tag that colours its content with a colour written as a MiniMessage tag ({@code <green>},
     * {@code <#FFB908>}), e.g. the rank name colour: {@code <namecolor><name></namecolor>}.
     */
    public static TagResolver color(String name, String colorTag) {
        String value = colorTag.replace("<", "").replace(">", "").strip();
        TextColor color = value.startsWith("#") ? TextColor.fromHexString(value) : NamedTextColor.NAMES.value(value);
        if (color == null) throw new IllegalArgumentException("not a colour tag: " + colorTag);
        return Placeholder.styling(name, color);
    }

    /** A placeholder whose value is MiniMessage written by us (rank prefixes, tier labels). */
    public static TagResolver styled(String name, String miniMessage) {
        return Placeholder.parsed(name, miniMessage);
    }
}
