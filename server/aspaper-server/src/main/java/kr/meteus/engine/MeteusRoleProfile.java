package kr.meteus.engine;

/**
 * What part of the vanilla engine a METEUS server actually needs. The role comes from
 * {@code -Dmeteus.role=<lobby|pvp|bedwars|skywars|arcade|build>}, which the launcher always sets, so
 * a METEUS server runs a tick pipeline built for its games instead of the survival one.
 *
 * <p>Every switch here only removes work whose result no player in that role can observe: a lobby
 * is a read-only adventure map (no scheduled block ticks exist), a BedWars arena has no crops to
 * grow and no sculk sensors to hear, and a build plot has no natural spawning. Anything a player
 * can feel (movement, combat, knockback, block placement, explosions, projectiles, hunger where a
 * mode uses it) keeps the vanilla path.
 */
public final class MeteusRoleProfile {
    public enum Role { LOBBY, PVP, BEDWARS, SKYWARS, ARCADE, BRIDGE, BUILDBATTLE, TNTRUN, BUILD, DEV, UNKNOWN }

    private static final Role ROLE = parse(System.getProperty("meteus.role", ""));
    /** Roles that are not a METEUS game (the dev role and a server started without a role). */
    private static final boolean VANILLA = ROLE == Role.DEV || ROLE == Role.UNKNOWN;

    private MeteusRoleProfile() {
    }

    public static Role role() {
        return ROLE;
    }

    private static Role parse(String value) {
        return switch (value.toLowerCase(java.util.Locale.ROOT)) {
            case "lobby" -> Role.LOBBY;
            case "pvp" -> Role.PVP;
            case "bedwars" -> Role.BEDWARS;
            case "skywars" -> Role.SKYWARS;
            case "arcade" -> Role.ARCADE;
            case "bridge" -> Role.BRIDGE;
            case "buildbattle" -> Role.BUILDBATTLE;
            case "tntrun" -> Role.TNTRUN;
            case "build" -> Role.BUILD;
            case "dev" -> Role.DEV;
            default -> Role.UNKNOWN;
        };
    }

    /** Crop growth, ice, fire spread, leaf decay, cauldrons: no game role uses them. */
    public static boolean randomTicks() {
        return VANILLA;
    }

    /**
     * Scheduled block ticks (redstone, observers, repeater lines, water/lava flow). UHC lava, BedWars
     * and SkyWars traps need them; the lobby map is read-only, arcade maps have no fluid or redstone
     * and build plots are static, so their scheduled-tick queues stay empty and are skipped.
     */
    public static boolean blockTicks() {
        return VANILLA || ROLE == Role.PVP || ROLE == Role.BEDWARS || ROLE == Role.SKYWARS;
    }

    /** Furnaces, hoppers, brewing stands, campfires, spawners: none of the six roles has one. */
    public static boolean blockEntityTicks() {
        return VANILLA;
    }

    /**
     * Natural mob spawning, raids and village POI bookkeeping. Arenas are built by the games, the
     * lobby is a fixed map and the plot server spawns nothing; mobs a game does want are spawned by
     * the game itself, which is unaffected.
     */
    public static boolean naturalSpawning() {
        return VANILLA;
    }

    /** Chunk and player {@code .dat} saves: METEUS worlds are clones and player data is in PostgreSQL. */
    public static boolean diskSaves() {
        return VANILLA || ROLE == Role.BUILD; // plot edits stay on disk for the build role
    }

    /** Vanilla statistics (ServerStatsCounter): no scoreboard or game reads them. */
    public static boolean statistics() {
        return VANILLA;
    }

    /** Advancements and their criteria triggers: no advancement exists or is granted here. */
    public static boolean advancements() {
        return VANILLA;
    }

    /**
     * Sculk vibration listeners (the game event dispatcher walks every section in a 3x3x3 chunk box
     * on each step, jump, hit, block change and projectile launch). No METEUS role has a sculk
     * sensor, a warden or an allay.
     */
    public static boolean gameEvents() {
        return VANILLA;
    }

    /** The warden spawn tracker only matters in the deep dark. */
    public static boolean wardenTracker() {
        return VANILLA;
    }

    /**
     * All four heightmaps are updated on a block change: MOTION_BLOCKING is what collision,
     * block placement and projectiles read, and it is always kept current. The other three exist for
     * mob spawning (NO_LEAVES), structure placement and map items (OCEAN_FLOOR, WORLD_SURFACE), none
     * of which a METEUS role runs. The build role keeps them because WorldEdit-style tooling reads
     * them while editing plots.
     */
    public static boolean fullHeightmaps() {
        return VANILLA || ROLE == Role.BUILD;
    }

    /**
     * Map items held in a player's inventory are refreshed every tick. Only a survival map wall
     * needs that; server-side maps in a game are decorative and are sent when they change.
     */
    public static boolean mapItemUpdates() {
        return VANILLA;
    }

    /**
     * The waypoint transmit range attribute is re-evaluated every tick and, while crouching, is
     * broadcast to every tracking player. Locator bars are a survival feature; crouching, the pose
     * and the name tag stay exactly as they are.
     */
    public static boolean waypointAttribute() {
        return VANILLA;
    }
}
