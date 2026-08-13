package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.event.ClickEvent;
import net.kyori.adventure.text.event.HoverEvent;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.util.MessageUtils;

public class RulesCommand extends Command {
    private final PlayerDataManager playerDataManager;

    public RulesCommand(PlayerDataManager playerDataManager) {
        super("rules", "규칙");
        this.playerDataManager = playerDataManager;

        setDefaultExecutor((sender, context) -> {
            sender.sendMessage(Component.text(""));
            sender.sendMessage(Component.text("§8§l━━━━━━ ").append(MessageUtils.getMeteusKoreanComponent()).append(Component.text(" 서버 규칙 §8§l━━━━━━")));
            sender.sendMessage(Component.text("§e1. §f서버에 들어오면 규칙에 동의한 것으로 간주됩니다."));
            sender.sendMessage(Component.text("§e2. §f욕설, 무단홍보, 차별적 발언등 서버내 분쟁을 조장할만한 발언 및 행동은 금지됩니다."));
            sender.sendMessage(Component.text("§e3. §f티밍과 러닝, 트롤링등 플레이를 고의적으로 방해하고 해치는 행동은 금지됩니다."));
            sender.sendMessage(Component.text("§e6. §f버그를 악용하는 것또한 금지됩니다 바로 신고해주십시오."));
            sender.sendMessage(Component.text("§e7. §f핵을 포함한 비인가 프로그램의 사용은 금지됩니다."));
            sender.sendMessage(Component.text("§e8. §f상대방의 동의 없이 지속적으로 공격하는 무단공격은 금지됩니다."));
            sender.sendMessage(Component.text("§e9. §f운영진은 합당한 증거나 이유 없이 합리적 판단을 통해 처벌할 권한이 있습니다."));
            sender.sendMessage(Component.text("§8§l━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"));

            if (sender instanceof Player player) {
                PlayerStats stats = playerDataManager.getStats(player.getUuid());
                if (stats != null && !stats.hasAgreedToRules()) {
                    Component agreeButton = Component.text(" [여기를 클릭하여 규칙에 동의합니다] ", NamedTextColor.GREEN, TextDecoration.BOLD)
                            .clickEvent(ClickEvent.runCommand("/agree"))
                            .hoverEvent(HoverEvent.showText(Component.text("클릭 시 서버 규칙에 동의합니다.", NamedTextColor.YELLOW)));
                    player.sendMessage(Component.text(""));
                    player.sendMessage(agreeButton);
                    player.sendMessage(Component.text("§7또는 채팅창에 §e/동의§7 를 입력해주세요."));
                }
            }
        });
    }
}
