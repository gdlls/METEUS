package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

public class GamemodeCommand extends Command {
    public GamemodeCommand(OpManager opManager, PlayerDataManager dataManager) {
        super("gamemode", "gm");

        setCondition((sender, commandString) -> {
            if (sender instanceof Player p) {
                PlayerStats stats = dataManager.getStats(p.getUuid());
                return opManager.isOp(p) || (stats != null && stats.getRank().isAtLeastAdmin());
            }
            return true;
        });

        var modeArg = ArgumentType.Word("mode").from("survival", "creative", "adventure", "spectator", "0", "1", "2", "3");

        setDefaultExecutor((sender, context) -> {
            sender.sendMessage(Component.text("§c사용법: /gamemode <0|1|2|3|survival|creative|adventure|spectator>"));
        });

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            String modeStr = context.get(modeArg).toLowerCase();

            GameMode mode = switch (modeStr) {
                case "0", "survival" -> GameMode.SURVIVAL;
                case "1", "creative" -> GameMode.CREATIVE;
                case "2", "adventure" -> GameMode.ADVENTURE;
                case "3", "spectator" -> GameMode.SPECTATOR;
                default -> GameMode.SURVIVAL;
            };

            player.setGameMode(mode);
            player.sendMessage(Component.text("§a게임 모드가 " + mode.name() + "로 변경되었습니다."));
        }, modeArg);
    }
}
