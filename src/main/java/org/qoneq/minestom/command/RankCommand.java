package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.RankManager;
import org.qoneq.minestom.rank.Rank;

public class RankCommand extends Command {
    public RankCommand(RankManager rankManager, org.qoneq.minestom.manager.OpManager opManager) {
        super("rank");

        setCondition((sender, commandString) -> {
            if (sender instanceof Player p) {
                return opManager.hasAdminPermission(p, rankManager.getPlayerDataManager());
            }
            return true;
        });

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true);
        var rankArg = ArgumentType.Word("rank_name").from(Rank.names());

        addSyntax((sender, context) -> {
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                sender.sendMessage(Component.text("§c플레이어를 찾을 수 없습니다."));
                return;
            }

            Rank rank;
            try {
                rank = Rank.valueOf(context.get(rankArg).toUpperCase());
            } catch (Exception e) {
                sender.sendMessage(Component.text("§c존재하지 않는 랭크입니다."));
                return;
            }

            rankManager.setPlayerRank(target.getUuid(), rank);
            sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 랭크를 " + rank.name() + "로 설정했습니다."));
            target.sendMessage(Component.text("§a귀하의 랭크가 ").append(rank.getPrefixComponent())
                    .append(Component.text("§a로 변경되었습니다.")));
        }, playerArg, rankArg);
    }
}
