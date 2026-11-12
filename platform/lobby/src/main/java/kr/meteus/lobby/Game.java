package kr.meteus.lobby;

import java.util.Locale;
import java.util.Optional;
import org.bukkit.Material;

/**
 * Games reachable from the lobby: the role whose servers host them and the hint that tells such a
 * server which hub to put the player in (an arcade server hosts several games).
 */
enum Game {
    BEDWARS("bedwars", "bedwars", "<gradient:#FF5555:#FFAA00><bold>배드워즈</bold></gradient>", Material.RED_BED),
    SKYWARS("skywars", "skywars", "<gradient:#55FFFF:#5555FF><bold>스카이워즈</bold></gradient>", Material.ENDER_EYE),
    PVP("pvp", "pvp", "<gradient:#FFEB84:#FFB908><bold>PvP · 듀얼</bold></gradient>", Material.DIAMOND_SWORD),
    BRIDGE("bridge", "arcade", "<gradient:#5555FF:#FF5555><bold>더 브릿지</bold></gradient>", Material.BLUE_TERRACOTTA),
    BUILDBATTLE("buildbattle", "arcade", "<gradient:#FFFF55:#55FF55><bold>빌드 배틀</bold></gradient>", Material.BRICKS),
    TNTRUN("tntrun", "arcade", "<gradient:#FF5555:#FFFFFF><bold>TNT 런</bold></gradient>", Material.TNT);

    final String defaultRole;
    final String fallbackRole;
    final String role;
    final String title;
    final Material icon;

    Game(String defaultRole, String fallbackRole, String title, Material icon) {
        this.defaultRole = defaultRole;
        this.fallbackRole = fallbackRole;
        this.role = fallbackRole;
        this.title = title;
        this.icon = icon;
    }

    String id() {
        return name().toLowerCase(Locale.ROOT);
    }

    /** Modes offered before going (id, label); empty = straight to the game's hub. */
    java.util.List<String[]> modes() {
        return switch (this) {
            case BEDWARS -> java.util.List.of(new String[] {"solo", "솔로"}, new String[] {"doubles", "듀오"},
                new String[] {"3v3v3v3", "3v3v3v3"}, new String[] {"4v4v4v4", "4v4v4v4"}, new String[] {"1v1", "1v1"});
            case SKYWARS -> java.util.List.of(new String[] {"solo", "솔로"}, new String[] {"team", "팀 (2인)"});
            case BRIDGE -> java.util.List.of(new String[] {"1v1", "1v1"}, new String[] {"2v2", "2v2"}, new String[] {"4v4", "4v4"});
            case BUILDBATTLE -> java.util.List.of(new String[] {"solo", "솔로"}, new String[] {"team", "듀오"}, new String[] {"gtb", "Guess The Build"});
            default -> java.util.List.of();
        };
    }

    /** Resolves which role currently hosts this game across the network. */
    String targetRole(kr.meteus.core.net.Network network) {
        if (network.instances().values().stream().anyMatch(i -> i.role().equals(defaultRole))) {
            return defaultRole;
        }
        return fallbackRole;
    }

    /** True when the role hosts only this game, so the role's player count is this game's. */
    boolean ownsRole() {
        return !role.equals("arcade");
    }

    boolean ownsRole(kr.meteus.core.net.Network network) {
        return !targetRole(network).equals("arcade");
    }

    int playerCount(kr.meteus.core.net.Network network) {
        return network.players(targetRole(network));
    }

    static Optional<Game> byId(String id) {
        try {
            return Optional.of(valueOf(id.toUpperCase(Locale.ROOT)));
        } catch (IllegalArgumentException | NullPointerException e) {
            return Optional.empty();
        }
    }
}
