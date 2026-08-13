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

public class SitCommand extends Command {
    public static final net.minestom.server.tag.Tag<Boolean> SIT_TAG = net.minestom.server.tag.Tag.Boolean("is_sitting");

    public SitCommand() {
        super("sit", "앉기");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage("§c플레이어만 사용 가능합니다.");
                return;
            }

            if (Boolean.TRUE.equals(player.getTag(SIT_TAG))) {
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

        player.setTag(SIT_TAG, true);
        player.sendMessage(Component.text("§a앉았습니다! 다시 /sit을 입력하거나 움직이면 일어납니다."));
    }

    public static void unsit(Player player) {
        if (Boolean.TRUE.equals(player.getTag(SIT_TAG))) {
            player.removeTag(SIT_TAG);
            Entity vehicle = player.getVehicle();
            if (vehicle != null && vehicle.getEntityType() == EntityType.ARMOR_STAND) {
                vehicle.removePassenger(player);
                vehicle.remove();
            }
        }
    }
}
