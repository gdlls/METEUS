package kr.meteus.core.profile;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.rank.Rank;
import kr.meteus.core.MeteusCore;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.permissions.PermissionAttachment;

/**
 * Permissions follow the rank: ADMIN and OWNER are server operators; MODERATOR and up get the staff
 * nodes (Grim alerts, meteus.staff); every player has meteus.rank.<id> for its own rank and below.
 * Operator status is set from the rank on every join, so ops.json never grants anything by itself.
 */
public final class RankPermissions implements Listener {
    private static final String[] STAFF_NODES = {"meteus.staff", "grim.alerts", "grim.alerts.enable-on-join", "grim.brand"};

    /** Set by tools/run.py for the offline loopback test profile only. */
    static final boolean TEST_NETWORK = Boolean.getBoolean("meteus.testNetwork");

    private final MeteusCore core;
    private final Map<UUID, PermissionAttachment> attachments = new ConcurrentHashMap<>();

    public RankPermissions(MeteusCore core) {
        this.core = core;
        if (TEST_NETWORK) core.getLogger().warning("Test network: every player is exempt from the anticheat (never use this profile publicly)");
    }

    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        apply(event.player(), event.profile().rank());
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        PermissionAttachment attachment = attachments.remove(event.getPlayer().getUniqueId());
        if (attachment != null) attachment.remove();
    }

    private void apply(Player player, Rank rank) {
        PermissionAttachment old = attachments.remove(player.getUniqueId());
        if (old != null) old.remove();
        PermissionAttachment attachment = player.addAttachment(core);
        for (Rank r : Rank.values()) {
            if (rank.isAtLeast(r)) attachment.setPermission("meteus.rank." + r.id(), true);
        }
        if (rank.isStaff()) {
            for (String node : STAFF_NODES) attachment.setPermission(node, true);
        }
        if (TEST_NETWORK) attachment.setPermission("grim.exempt", true); // bots on the loopback test network
        attachments.put(player.getUniqueId(), attachment);
        boolean op = rank.isAtLeast(Rank.ADMIN);
        if (player.isOp() != op) player.setOp(op);
        player.updateCommands();
    }
}
