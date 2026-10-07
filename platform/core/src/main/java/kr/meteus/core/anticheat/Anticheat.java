package kr.meteus.core.anticheat;

import java.lang.reflect.Method;
import java.util.Collection;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.core.MeteusCore;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.permissions.PermissionAttachment;

/**
 * The bridge to the embedded Grim: a game turns specific checks off for a player while it does
 * something Grim cannot predict (Combo knockback, later launch pads and TNT jumps) and turns them
 * back on afterwards. Exemptions are Grim's own per-check permissions ({@code grim.exempt.<check>});
 * Grim reads them when told to refresh, through its service API (looked up by name, so modules do
 * not need Grim on their classpath). Without Grim this does nothing.
 */
public final class Anticheat implements Listener {
    private static final String API = "ac.grim.grimac.api.GrimAbstractAPI";

    private final MeteusCore core;
    private final Map<UUID, PermissionAttachment> exempt = new ConcurrentHashMap<>();

    public Anticheat(MeteusCore core) {
        this.core = core;
    }

    /** Turns off these checks (Grim check config names, e.g. "Simulation", "Knockback") until {@link #restore}. */
    public void exempt(Player player, Collection<String> checks) {
        restore(player);
        PermissionAttachment attachment = player.addAttachment(core);
        for (String check : checks) attachment.setPermission("grim.exempt." + check.toLowerCase(Locale.ROOT), true);
        exempt.put(player.getUniqueId(), attachment);
        refresh(player);
    }

    public boolean exempted(Player player) {
        return exempt.containsKey(player.getUniqueId());
    }

    public void restore(Player player) {
        PermissionAttachment attachment = exempt.remove(player.getUniqueId());
        if (attachment == null) return;
        player.removeAttachment(attachment);
        refresh(player);
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        exempt.remove(event.getPlayer().getUniqueId());
    }

    private void refresh(Player player) {
        try {
            for (Class<?> service : Bukkit.getServicesManager().getKnownServices()) {
                if (!service.getName().equals(API)) continue;
                Object api = Bukkit.getServicesManager().load(service);
                Object user = service.getMethod("getGrimUser", Player.class).invoke(api, player);
                if (user == null) return;
                Method update = user.getClass().getMethod("updatePermissions");
                update.invoke(user);
                return;
            }
        } catch (ReflectiveOperationException | RuntimeException e) {
            core.getLogger().warning("Could not refresh anticheat exemptions of " + player.getName() + ": " + e);
        }
    }
}
