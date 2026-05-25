package org.qoneq.minestom.game;

import net.minestom.server.entity.Player;
import java.util.HashSet;
import java.util.Set;
import java.util.UUID;

public abstract class AbstractGameMode {
    private final String name;
    protected final Set<UUID> players;

    public AbstractGameMode(String name) {
        this.name = name;
        this.players = new HashSet<>();
    }

    public String getName() {
        return name;
    }

    protected void clearInventory(Player player) {
        player.getInventory().clear();
    }

    public abstract void joinGame(Player player);

    public abstract void leaveGame(Player player);

    public abstract void giveKit(Player player);

    public abstract void handleDeath(Player player);

    public abstract void handleKill(Player killer, Player victim);

    public abstract boolean isInGame(Player player);

    public abstract boolean canAttack(Player attacker, Player victim);

    public abstract void onCombatStart(Player attacker, Player victim);

    public abstract long getCombatCooldown();

    public abstract boolean shouldLeaveOnDeath();
}
