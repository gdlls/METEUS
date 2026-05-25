package org.qoneq.minestom.anticheat.check;

public enum CheckType {
    // Combat Checks
    AIM("Aim", "combat"),
    AUTO_BLOCK("AutoBlock", "combat"),
    AUTO_CLICKER("AutoClicker", "combat"),
    CRITICALS("Criticals", "combat"),
    HITBOX("Hitbox", "combat"),
    KILL_AURA("KillAura", "combat"),
    REACH("Reach", "combat"),
    VELOCITY("Velocity", "combat"),
    
    // Movement Checks
    BOAT_FLY("BoatFly", "movement"),
    ENTITY_SPEED("EntitySpeed", "movement"),
    PREDICTION("Prediction", "movement"),
    PHYSICS("Physics", "movement"),
    ELYTRA("Elytra", "movement"),
    FAST_CLIMB("FastClimb", "movement"),
    FLIGHT("Flight", "movement"),
    JESUS("Jesus", "movement"),
    JUMP("Jump", "movement"),
    MOTION("Motion", "movement"),
    NO_SLOW("NoSlow", "movement"),
    SPEED("Speed", "movement"),
    SPRINT("Sprint", "movement"),
    STEP("Step", "movement"),
    STRAFE("Strafe", "movement"),
    WALL_CLIMB("WallClimb", "movement"),
    
    // Player Checks
    BAD_PACKETS("BadPackets", "player"),
    BARITONE("Baritone", "player"),
    CRASH("Crash", "player"),
    FAST_BREAK("FastBreak", "player"),
    FAST_PLACE("FastPlace", "player"),
    FAST_USE("FastUse", "player"),
    GROUND_SPOOF("GroundSpoof", "player"),
    HACKED_CLIENT("HackedClient", "player"),
    IMPROBABLE("Improbable", "player"),
    INVALID("Invalid", "player"),
    INVENTORY("Inventory", "player"),
    PING_SPOOF("PingSpoof", "player"),
    SCAFFOLD("Scaffold", "player"),
    TIMER("Timer", "player"),
    TOWER("Tower", "player");
    
    private final String name;
    private final String category;
    
    CheckType(String name, String category) {
        this.name = name;
        this.category = category;
    }
    
    public String getName() {
        return name;
    }
    
    public String getCategory() {
        return category;
    }
    
    public String getConfigKey() {
        return category.toLowerCase() + "." + name.toLowerCase().replace("_", "_");
    }
}
