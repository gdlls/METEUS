package com.andrei1058.bedwars.meteus;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.rank.Rank;
import kr.meteus.core.profile.ProfileChangeEvent;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.permissions.PermissionAttachment;
import org.bukkit.plugin.Plugin;

/**
 * METEUS: BedWars' permission nodes from the network ranks (no LuckPerms here). Everyone may shout;
 * VIP and up may use chat colours and join full arenas (BedWars' VIP perk); staff may force-start.
 * Admins are operators and have every node already.
 */
public final class MeteusPermissions implements Listener {
    private final Plugin plugin;
    private final Map<UUID, PermissionAttachment> attachments = new ConcurrentHashMap<>();

    public MeteusPermissions(Plugin plugin) {
        this.plugin = plugin;
    }

    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        Player player = event.player();
        PermissionAttachment old = attachments.remove(player.getUniqueId());
        if (old != null) player.removeAttachment(old);
        Rank rank = event.profile().rank();
        PermissionAttachment a = player.addAttachment(plugin);
        a.setPermission("bw.shout", true);
        if (rank.isAtLeast(Rank.VIP)) {
            a.setPermission("bw.vip", true);
            a.setPermission("bw.chatcolor", true);
        }
        if (rank.isStaff()) a.setPermission("bw.forcestart", true);
        attachments.put(player.getUniqueId(), a);
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        attachments.remove(event.getPlayer().getUniqueId());
    }
}
