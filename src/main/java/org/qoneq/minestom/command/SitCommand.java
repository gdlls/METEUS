package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.metadata.other.ArmorStandMeta;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class SitCommand extends Command {
    public static final Map<UUID, Entity> SITTING_PLAYERS = new ConcurrentHashMap<>();

    public SitCommand() {
        super("sit");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage("§c플레이어만 사용 가능합니다.");
                return;
            }

            if (SITTING_PLAYERS.containsKey(player.getUuid())) {
                unsit(player);
                return;
            }

            sit(player);
        });
    }

    private void sit(Player player) {
        Instance instance = player.getInstance();
        if (instance == null)
            return;

        Pos pos = player.getPosition().add(0, -0.7, 0);
        Entity armorStand = new Entity(EntityType.ARMOR_STAND);
        ArmorStandMeta meta = (ArmorStandMeta) armorStand.getEntityMeta();
        meta.setHasNoGravity(true);
        meta.setInvisible(true);
        meta.setSmall(true); // Small so it's less intrusive

        armorStand.setInstance(instance, pos);

        armorStand.addViewer(player);
        armorStand.addPassenger(player);

        SITTING_PLAYERS.put(player.getUuid(), armorStand);
        player.sendMessage(Component.text("§a앉았습니다! 다시 /sit을 입력하거나 움직이면 일어납니다."));
    }

    public static void unsit(Player player) {
        Entity armorStand = SITTING_PLAYERS.remove(player.getUuid());
        if (armorStand != null) {
            armorStand.removePassenger(player);
            armorStand.remove();
        }
    }
}
