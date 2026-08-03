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
import org.qoneq.minestom.manager.OpManager;

public class WhereCommand extends Command {
    public WhereCommand(GameManager gameManager, OpManager opManager) {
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

            // 5-5: 권한 검사. 자기 자신 또는 OP만 다른 player의 위치 조회 가능.
            // stealth 우회 + privacy 보호.
            if (sender instanceof Player requester && requester != target
                    && (opManager == null || !opManager.isOp(requester))) {
                requester.sendMessage(Component.text("§c다른 플레이어의 위치는 관리자만 조회할 수 있습니다.", NamedTextColor.RED));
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
