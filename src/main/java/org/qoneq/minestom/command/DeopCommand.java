package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import net.minestom.server.utils.entity.EntityFinder;

public class DeopCommand extends Command {
    public DeopCommand(OpManager opManager, PlayerDataManager dataManager) {
        super("deop");

        setCondition((sender, commandString) -> {
            if (sender instanceof Player p) {
                PlayerStats stats = dataManager.getStats(p.getUuid());
                return opManager.isOp(p) || (stats != null && stats.getRank().isAtLeastAdmin());
            }
            return true;
        });

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true);

        setDefaultExecutor((sender, context) -> {
            sender.sendMessage(Component.text("§c사용법: /deop <플레이어>"));
        });

        addSyntax((sender, context) -> {
            EntityFinder finder = context.get(playerArg);
            Player target = finder.findFirstPlayer(sender);

            if (target != null) {
                opManager.removeOp(target.getUuid());
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 관리자(OP) 권한을 박탈했습니다."));
                target.sendMessage(Component.text("§c당신의 관리자(OP) 권한이 박탈되었습니다."));
            } else {
                sender.sendMessage(Component.text("§c해당 플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
            }
        }, playerArg);
    }
}
