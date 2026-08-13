package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.command.builder.suggestion.SuggestionEntry;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.ChatManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.util.ColorNames;

public class ChatColorCommand extends Command {
    public ChatColorCommand(ChatManager chatManager, PlayerDataManager playerDataManager) {
        super("chatcolor", "채팅색");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            PlayerStats stats = playerDataManager.getStats(player.getUuid());
            boolean allowed = stats != null && org.qoneq.minestom.manager.NickManager
                    .getEffectiveRank(player.getUuid(), stats.getRank())
                    .isAtLeast(org.qoneq.minestom.rank.Rank.VIP);
            if (!allowed) {
                player.sendMessage(Component.text(
                        "§c채팅 색상은 VIP 랭크 이상만 사용할 수 있습니다.", NamedTextColor.RED));
                return;
            }
            player.sendMessage(Component.text("/채팅색 <색상>", NamedTextColor.YELLOW));
            player.sendMessage(Component.text("§7색상: " + String.join(", ", ColorNames.names()), NamedTextColor.GRAY));
            player.sendMessage(Component.text("§7none 을 입력하면 기본 색상으로 복구됩니다.", NamedTextColor.GRAY));
        });

        var colorArg = ArgumentType.Word("color")
                .setSuggestionCallback((sender, context, suggestion) -> {
                    for (String name : ColorNames.names()) {
                        suggestion.addEntry(new SuggestionEntry(name));
                    }
                });

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            String colorName = context.get(colorArg);

            if (ColorNames.isClearName(colorName)) {
                if (chatManager.setChatColor(player, null)) {
                    player.sendMessage(Component.text("§a채팅 색상이 기본 색상으로 복구되었습니다."));
                } else {
                    player.sendMessage(Component.text(
                            "§c채팅 색상은 VIP 랭크 이상만 사용할 수 있습니다.", NamedTextColor.RED));
                }
                return;
            }
            NamedTextColor color = ColorNames.parse(colorName);
            if (color == null) {
                player.sendMessage(Component.text("§c알 수 없는 색상입니다: " + colorName, NamedTextColor.RED));
                player.sendMessage(Component.text("§7사용 가능: " + String.join(", ", ColorNames.names()), NamedTextColor.GRAY));
                return;
            }
            if (chatManager.setChatColor(player, color)) {
                player.sendMessage(Component.text("§a채팅 색상이 '" + colorName + "'(으)로 설정되었습니다."));
            } else {
                player.sendMessage(Component.text(
                        "§c채팅 색상은 VIP 랭크 이상만 사용할 수 있습니다.", NamedTextColor.RED));
            }
        }, colorArg);
    }
}
