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
    public static final java.util.List<String> MOVEMENT_CHECKS = java.util.List.of("Simulation", "GroundSpoof", "NoFall", "Knockback", "Timer");

    private final MeteusCore core;
    private final Map<UUID, PermissionAttachment> exempt = new ConcurrentHashMap<>();
    private final Map<UUID, PermissionAttachment> timed = new ConcurrentHashMap<>();
    private final Map<UUID, Long> timedUntil = new ConcurrentHashMap<>();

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

    /** Temporarily turns off movement/knockback checks for {@code ticks} (launch pads, double-jumps, TNT/fireball jumps, cage drops). */
    public void exemptForTicks(Player player, int ticks) {
        exemptForTicks(player, MOVEMENT_CHECKS, ticks);
    }

    /** Temporarily turns off {@code checks} for {@code ticks} without disturbing permanent kit exemptions. */
    public void exemptForTicks(Player player, Collection<String> checks, int ticks) {
        if (player == null || ticks <= 0) return;
        UUID uuid = player.getUniqueId();
        long until = System.currentTimeMillis() + ticks * 50L;
        timedUntil.merge(uuid, until, Math::max);
        PermissionAttachment prev = timed.remove(uuid);
        if (prev != null) player.removeAttachment(prev);
        PermissionAttachment attachment = player.addAttachment(core);
        for (String check : checks) attachment.setPermission("grim.exempt." + check.toLowerCase(Locale.ROOT), true);
        timed.put(uuid, attachment);
        refresh(player);
        Bukkit.getScheduler().runTaskLater(core, () -> {
            if (System.currentTimeMillis() + 25L < timedUntil.getOrDefault(uuid, 0L)) return;
            timedUntil.remove(uuid);
            PermissionAttachment removed = timed.remove(uuid);
            if (removed != null && player.isOnline()) {
                player.removeAttachment(removed);
                refresh(player);
            }
        }, ticks);
    }

    public boolean exempted(Player player) {
        UUID u = player.getUniqueId();
        return exempt.containsKey(u) || timed.containsKey(u);
    }

    public void restore(Player player) {
        PermissionAttachment attachment = exempt.remove(player.getUniqueId());
        if (attachment == null) return;
        player.removeAttachment(attachment);
        refresh(player);
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        UUID u = event.getPlayer().getUniqueId();
        exempt.remove(u);
        timed.remove(u);
        timedUntil.remove(u);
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
