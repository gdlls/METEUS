package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.minimessage.MiniMessage;
import org.qoneq.minestom.config.Config;

public class MotdManager {
    private final Config config;

    public MotdManager(Config config) {
        this.config = config;
    }

    public Component getMotd() {
        String motd = config.getString("server_motd", "                    <gradient:#FFEB84:#FFB908><bold>METEUS</bold></gradient> <gray>[1.20.4+]\\n                <red><bold>FFA</bold></red> <dark_gray>| <yellow><bold>봇 PVP</bold>");
        
        // Replace legacy color codes with MiniMessage tags if they exist
        String processed = motd.replace("§", "&") // Convert section to ampersand for consistency if needed
                .replace("&0", "<black>")
                .replace("&1", "<dark_blue>")
                .replace("&2", "<dark_green>")
                .replace("&3", "<dark_aqua>")
                .replace("&4", "<dark_red>")
                .replace("&5", "<dark_purple>")
                .replace("&6", "<gold>")
                .replace("&7", "<gray>")
                .replace("&8", "<dark_gray>")
                .replace("&9", "<blue>")
                .replace("&a", "<green>")
                .replace("&b", "<aqua>")
                .replace("&c", "<red>")
                .replace("&d", "<light_purple>")
                .replace("&e", "<yellow>")
                .replace("&f", "<white>")
                .replace("&l", "<b>")
                .replace("&m", "<st>")
                .replace("&n", "<u>")
                .replace("&o", "<i>")
                .replace("&r", "<reset>")
                .replace("\\n", "\n");

        // Handle HEX patterns like &#FFFFFF to <#FFFFFF>
        processed = processed.replaceAll("&#([a-fA-F0-9]{6})", "<#$1>");

        return MiniMessage.miniMessage().deserialize(processed);
    }

    public void reload() {
    }

    public void loadMotd() {
    }

    public void setMotd(String motd) {
        config.set("server_motd", motd);
        config.save();
    }
}
