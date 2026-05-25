package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.KillMessageGUI;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;

public class KillMessageCommand extends Command {
    public KillMessageCommand(KillMessageGUI gui, PlayerDataManager playerDataManager) {
        super("killmessage", "킬메시지", "km");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage(Component.text("§c이 명령어는 플레이어만 사용할 수 있습니다."));
                return;
            }

            PlayerStats stats = playerDataManager.getStats(player.getUuid());

            if (stats == null || !stats.getRank().isAtLeast(Rank.ELITE)) {
                player.sendMessage(Component.text("§c이 기능을 사용하려면 §a[ELITE] §c등급 이상이 필요합니다."));
                return;
            }

            gui.open(player);
        });
    }
}
