package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.WorldManager;

public class SpawnCommand extends Command {
    public SpawnCommand(WorldManager worldManager) {
        super("spawn", "스폰");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;

            // Assume lobby is at 0, 42, 0 if not explicitly set in WorldManager
            org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(player, worldManager.getLobby(), worldManager.getLobbySpawn());
            player.sendMessage(Component.text("§a스폰으로 이동했습니다."));
        });
    }
}
