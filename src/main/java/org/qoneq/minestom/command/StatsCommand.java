package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

public class StatsCommand extends Command {
    public StatsCommand(PlayerDataManager playerDataManager, org.qoneq.minestom.gui.StatsGUI statsGUI) {
        super("stats", "통계", "st");

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true)
                .setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            statsGUI.open(player, player);
        });

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            net.minestom.server.utils.entity.EntityFinder finder = context.get(playerArg);
            Player target = finder.findFirstPlayer(sender);
            if (target == null) {
                sender.sendMessage("플레이어를 찾을 수 없습니다.");
                return;
            }
            statsGUI.open(player, target);
        }, playerArg);
    }

    private void displayStats(Player viewer, Player target, PlayerDataManager dataManager) {
        PlayerStats stats = dataManager.getStats(target.getUuid());
        Component message = Component.text("=== ", NamedTextColor.GOLD)
                .append(Component.text(target.getUsername(), NamedTextColor.YELLOW))
                .append(Component.text(" 님의 통계 ===", NamedTextColor.GOLD))
                .append(Component.newline())
                .append(Component.text("킬: ", NamedTextColor.WHITE))
                .append(Component.text(stats.getKills(), NamedTextColor.GREEN))
                .append(Component.newline())
                .append(Component.text("데스: ", NamedTextColor.WHITE))
                .append(Component.text(stats.getDeaths(), NamedTextColor.RED))
                .append(Component.newline())
                .append(Component.text("킬뎃: ", NamedTextColor.WHITE))
                .append(Component.text(String.format("%.2f", stats.getKDRatio()), NamedTextColor.AQUA))
                .append(Component.newline())
                .append(Component.text("코인: ", NamedTextColor.WHITE))
                .append(Component.text(stats.getCoins(), NamedTextColor.YELLOW));

        if (viewer != null)
            viewer.sendMessage(message);
        else
            target.sendMessage(message); // Fallback if console
    }
}
