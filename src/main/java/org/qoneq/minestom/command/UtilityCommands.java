package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.game.FFAMode;
import org.qoneq.minestom.manager.WorldManager;

public class UtilityCommands {
    public static void register(WorldManager worldManager, GameManager gameManager) {
        var commandManager = net.minestom.server.MinecraftServer.getCommandManager();

        commandManager.register(new Command("ffa", "난투") {
            {
                setDefaultExecutor((sender, context) -> {
                    if (!(sender instanceof Player player))
                        return;

                    if (gameManager.getGameMode("ffa") instanceof FFAMode ffa) {
                        gameManager.setPlayerGame(player, ffa);
                        ffa.joinGame(player);
                    } else {
                        player.sendMessage(Component.text("FFA 모드를 찾을 수 없습니다.", NamedTextColor.RED));
                    }
                });
            }
        });

    }
}