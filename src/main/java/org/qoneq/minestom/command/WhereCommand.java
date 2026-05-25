package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import net.minestom.server.utils.entity.EntityFinder;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.game.FFAMode;
import org.qoneq.minestom.kit.PVPKit;

public class WhereCommand extends Command {
    public WhereCommand(GameManager gameManager) {
        super("where", "위치");

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true);

        setDefaultExecutor((sender, context) -> {
            sender.sendMessage(Component.text("사용법: /where <플레이어>", NamedTextColor.RED));
        });

        addSyntax((sender, context) -> {
            EntityFinder finder = context.get(playerArg);
            Player target = finder.findFirstPlayer(sender);

            if (target == null) {
                sender.sendMessage(Component.text("해당 플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }

            var gameMode = gameManager.getPlayerGame(target);
            String kitName = "없음";

            if (gameMode instanceof FFAMode ffa) {
                PVPKit kit = ffa.getKit(target);
                if (kit != null) {
                    kitName = kit.getDisplayName();
                }
            }

            sender.sendMessage(Component.text()
                    .append(Component.text(target.getUsername(), NamedTextColor.YELLOW))
                    .append(Component.text(" 님은 현재 ", NamedTextColor.WHITE))
                    .append(Component.text(kitName, NamedTextColor.GREEN))
                    .append(Component.text(" 킷으로 플레이 중입니다.", NamedTextColor.WHITE))
                    .build());

        }, playerArg);
    }
}
