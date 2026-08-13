package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

public class AgreeCommand extends Command {
    public AgreeCommand(PlayerDataManager playerDataManager) {
        super("agree", "동의");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) return;

            PlayerStats stats = playerDataManager.getStats(player.getUuid());
            if (stats == null) {
                player.sendMessage(Component.text("데이터를 불러오는 중입니다. 잠시 후 다시 시도해주세요.", NamedTextColor.RED));
                return;
            }

            if (stats.hasAgreedToRules()) {
                player.sendMessage(Component.text("이미 규칙에 동의하셨습니다.", NamedTextColor.YELLOW));
                return;
            }

            stats.setHasAgreedToRules(true);
            playerDataManager.save(player.getUuid());
            player.sendMessage(Component.text("§a서버 규칙에 동의하셨습니다. 즐거운 시간 되세요!"));
        });
    }
}
