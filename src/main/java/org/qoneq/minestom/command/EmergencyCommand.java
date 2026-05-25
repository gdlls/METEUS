package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

public class EmergencyCommand extends Command {
    public EmergencyCommand(PlayerDataManager dataManager) {
        super("emergency");

        var toggleArg = ArgumentType.Word("toggle").from("toggle");

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            PlayerStats stats = dataManager.getStats(player.getUuid());
            boolean newState = !stats.isEmergencyEnabled();
            stats.setEmergencyEnabled(newState);

            if (newState) {
                player.sendMessage(Component.text("[Emergency] ", NamedTextColor.GOLD)
                        .append(Component.text("비상 정지 시스템이 ", NamedTextColor.WHITE))
                        .append(Component.text("활성화", NamedTextColor.GREEN))
                        .append(Component.text("되었습니다. 서버 종료 시 참여 중인 게임이 즉시 중단됩니다.", NamedTextColor.WHITE)));
            } else {
                player.sendMessage(Component.text("[Emergency] ", NamedTextColor.RED)
                        .append(Component.text("비상 정지 시스템이 ", NamedTextColor.WHITE))
                        .append(Component.text("비활성화", NamedTextColor.RED))
                        .append(Component.text("되었습니다.", NamedTextColor.WHITE)));
            }
        }, toggleArg);

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            PlayerStats stats = dataManager.getStats(player.getUuid());
            boolean enabled = stats.isEmergencyEnabled();

            player.sendMessage(Component.text("§6=== Emergency System ==="));
            player.sendMessage(Component.text("§f현재 상태: " + (enabled ? "§a활성화" : "§c비활성화")));
            player.sendMessage(Component.text("§e/emergency toggle §f- 설정 변경"));
            player.sendMessage(Component.text("§7이 기능을 켜면 서버가 비정상 종료되거나 리로드될 때,"));
            player.sendMessage(Component.text("§7본인이 참여 중인 모든 게임이 즉시 안전하게 종료됩니다."));
        });
    }
}
