package kr.meteus.core.world;

import com.destroystokyo.paper.profile.ProfileProperty;
import io.papermc.paper.datacomponent.item.ResolvableProfile;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Consumer;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import org.bukkit.Location;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Mannequin;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.player.PlayerInteractEntityEvent;
import org.bukkit.inventory.EquipmentSlot;

/**
 * NPCs as Mannequins (a player model without AI or a fake player): the stored signed skin, a title
 * (the name line) and a subtitle (the description line), and a click action for left and right
 * clicks. They never take damage, never move and are never saved with the world.
 */
public final class Npcs implements Listener {
    /** A signed skin from content (textures value and signature). */
    public record Skin(String value, String signature) {}

    private record Npc(Mannequin entity, Consumer<Player> onClick) {}

    private static final long CLICK_COOLDOWN_MS = 400;

    private final MeteusCore core;
    private final Map<String, Npc> byId = new ConcurrentHashMap<>();
    private final Map<UUID, Npc> byEntity = new ConcurrentHashMap<>();
    private final Map<UUID, Long> lastClick = new ConcurrentHashMap<>();

    public Npcs(MeteusCore core) {
        this.core = core;
    }

    public void spawn(String id, Location at, Component title, Component subtitle, Skin skin, Consumer<Player> onClick) {
        remove(id);
        // Non-persistent entities vanish with their chunk; NPC chunks stay loaded while the NPC exists.
        at.getChunk().addPluginChunkTicket(core);
        Mannequin mannequin = at.getWorld().spawn(at, Mannequin.class, m -> {
            if (skin != null) {
                m.setProfile(ResolvableProfile.resolvableProfile()
                    .uuid(UUID.nameUUIDFromBytes(("meteus-npc:" + id).getBytes(java.nio.charset.StandardCharsets.UTF_8)))
                    .addProperty(new ProfileProperty("textures", skin.value(), skin.signature()))
                    .build());
            }
            m.setImmovable(true);
            m.setInvulnerable(true);
            m.setGravity(false);
            m.setSilent(true);
            m.setPersistent(false);
            m.customName(title);
            m.setCustomNameVisible(true);
            m.setDescription(subtitle);
        });
        Npc npc = new Npc(mannequin, onClick);
        byId.put(id, npc);
        byEntity.put(mannequin.getUniqueId(), npc);
    }

    /** Changes the name line (live player counts). */
    public void title(String id, Component title) {
        Npc npc = byId.get(id);
        if (npc != null && !title.equals(npc.entity().customName())) npc.entity().customName(title);
    }

    public void remove(String id) {
        Npc npc = byId.remove(id);
        if (npc != null) {
            byEntity.remove(npc.entity().getUniqueId());
            npc.entity().remove();
        }
    }

    public void removeAll() {
        byId.keySet().forEach(this::remove);
    }

    private void click(Player player, Entity entity) {
        Npc npc = byEntity.get(entity.getUniqueId());
        if (npc == null) return;
        long now = System.currentTimeMillis();
        Long last = lastClick.put(player.getUniqueId(), now);
        if (last != null && now - last < CLICK_COOLDOWN_MS) return;
        npc.onClick().accept(player);
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onInteract(PlayerInteractEntityEvent event) {
        if (!byEntity.containsKey(event.getRightClicked().getUniqueId())) return;
        event.setCancelled(true);
        if (event.getHand() == EquipmentSlot.HAND) click(event.getPlayer(), event.getRightClicked());
    }

    /** Left click: invulnerable entities never reach the damage events, so the attack itself is used. */
    @EventHandler(priority = EventPriority.LOWEST)
    public void onAttack(io.papermc.paper.event.player.PrePlayerAttackEntityEvent event) {
        if (!byEntity.containsKey(event.getAttacked().getUniqueId())) return;
        event.setCancelled(true);
        click(event.getPlayer(), event.getAttacked());
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onDamage(EntityDamageEvent event) {
        if (byEntity.containsKey(event.getEntity().getUniqueId())) event.setCancelled(true);
    }

    @EventHandler
    public void onQuit(org.bukkit.event.player.PlayerQuitEvent event) {
        lastClick.remove(event.getPlayer().getUniqueId());
    }
}
