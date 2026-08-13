package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.CommandExecutor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.DuelManager;

public class DuelCommand extends Command {
    public DuelCommand(DuelManager duelManager) {
        super("duel", "듀얼", "d");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            sendHelp(player);
        });

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true)
                .setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);
        var kitArg = ArgumentType.Word("kit").from(java.util.Arrays.stream(PVPKit.values()).map(Enum::name).toArray(String[]::new));
        var subCommandArg = ArgumentType.Word("sub").from("accept", "deny", "leave");
        var nameArg = ArgumentType.String("name").setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);

        // /duel queue <kit> | /duel 큐 <kit>
        CommandExecutor queueExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            try {
                PVPKit kit = PVPKit.valueOf(context.get(kitArg).toUpperCase());
                duelManager.joinQueue(player, kit);
            } catch (Exception e) {
                player.sendMessage(Component.text("올바르지 않은 킷입니다.", NamedTextColor.RED));
            }
        };
        addSyntax(queueExec, ArgumentType.Literal("queue"), kitArg);
        addSyntax(queueExec, ArgumentType.Literal("큐"), kitArg);

        // /duel accept <name> | /duel 수락 <name>
        CommandExecutor acceptExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            String name = context.get(nameArg);
            duelManager.acceptInvite(player, name);
        };
        addSyntax(acceptExec, ArgumentType.Literal("accept"), nameArg);
        addSyntax(acceptExec, ArgumentType.Literal("수락"), nameArg);

        // /duel deny <name> | /duel 거절 <name>
        CommandExecutor denyExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            String name = context.get(nameArg);
            duelManager.denyInvite(player, name);
        };
        addSyntax(denyExec, ArgumentType.Literal("deny"), nameArg);
        addSyntax(denyExec, ArgumentType.Literal("거절"), nameArg);

        // /duel leave | /duel 나가기
        CommandExecutor leaveExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            duelManager.leaveDuel(player);
        };
        addSyntax(leaveExec, ArgumentType.Literal("leave"));
        addSyntax(leaveExec, ArgumentType.Literal("나가기"));

        // /duel <player> <kit>
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            try {
                PVPKit kit = PVPKit.valueOf(context.get(kitArg).toUpperCase());
                duelManager.sendInvite(player, target, kit);
            } catch (Exception e) {
                player.sendMessage(Component.text("올바르지 않은 킷입니다.", NamedTextColor.RED));
            }
        }, playerArg, kitArg);

        // /duel <player> (Default to SWORD)
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            duelManager.sendInvite(player, target, PVPKit.SWORD);
        }, playerArg);
    }

    private void sendHelp(Player player) {
        player.sendMessage(Component.text("=== 듀얼 도움말 ===", NamedTextColor.GOLD));
        player.sendMessage(Component.text("/duel queue <kit> - 큐 참여", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/duel <player> [kit] - 듀얼 신청", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/duel accept <player> - 초대 수락", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/duel deny <player> - 초대 거절", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/duel leave - 듀얼 퇴장", NamedTextColor.YELLOW));
    }
}
