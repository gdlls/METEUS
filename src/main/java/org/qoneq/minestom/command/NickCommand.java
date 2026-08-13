package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.command.builder.suggestion.SuggestionEntry;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.NickManager;
import org.qoneq.minestom.rank.Rank;

public class NickCommand extends Command {
    public NickCommand(NickManager nickManager) {
        super("nick", "nickname", "unnick", "닉");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            if (context.getCommandName().equalsIgnoreCase("unnick")) {
                nickManager.clearNickname(player);
                return;
            }

            player.sendMessage(Component.text("/nick <name> [rank]", NamedTextColor.YELLOW));
            player.sendMessage(Component.text("/nick off", NamedTextColor.YELLOW));
            player.sendMessage(Component.text("§7[rank] 미지정 시 본인 랭크 유지, 지정 시 자기보다 낮은 랭크만 선택 가능 (그 랭크의 혜택만 적용)", NamedTextColor.GRAY));
        });

        var nickArg = ArgumentType.String("nickname")
                .setSuggestionCallback((sender, context, suggestion) -> {
                    suggestion.addEntry(new SuggestionEntry("off"));
                    suggestion.addEntry(new SuggestionEntry("reset"));
                    suggestion.addEntry(new SuggestionEntry("clear"));
                });
        var rankArg = ArgumentType.Word("rank")
                .setSuggestionCallback((sender, context, suggestion) -> {
                    if (sender instanceof Player p) {
                        for (String rankName : nickManager.getLowerRankNames(p)) {
                            suggestion.addEntry(new SuggestionEntry(rankName));
                        }
                    }
                });

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            applyNick(player, nickManager, context.get(nickArg));
        }, nickArg);

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            String nick = context.get(nickArg);
            if (isClearCommand(nick)) {
                nickManager.clearNickname(player);
                return;
            }
            String rankName = context.get(rankArg);
            Rank chosen = null;
            if (rankName != null && !rankName.isBlank()) {
                try {
                    chosen = Rank.valueOf(rankName.toUpperCase());
                } catch (IllegalArgumentException e) {
                    player.sendMessage(Component.text(
                            "알 수 없는 랭크입니다: " + rankName, NamedTextColor.RED));
                    return;
                }
            }
            nickManager.setNickname(player, nick, chosen);
        }, nickArg, rankArg);
    }

    private static void applyNick(Player player, NickManager nickManager, String nick) {
        if (isClearCommand(nick)) {
            nickManager.clearNickname(player);
            return;
        }
        nickManager.setNickname(player, nick);
    }

    private static boolean isClearCommand(String nick) {
        return nick.equalsIgnoreCase("off")
                || nick.equalsIgnoreCase("reset")
                || nick.equalsIgnoreCase("clear");
    }
}
