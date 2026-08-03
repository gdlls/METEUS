package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

public class SpectateCommand extends Command {
    public SpectateCommand(GameManager gameManager, OpManager opManager, PlayerDataManager playerDataManager) {
        super("spectate");

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true);

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage("§c이 명령어는 플레이어만 사용할 수 있습니다.");
                return;
            }

            // 5-5: 권한 검사. OP만 관전 가능 (stealth 우회 방지 + privacy).
            if (opManager == null || !opManager.isOp(player)) {
                player.sendMessage(Component.text("§c관전은 관리자만 사용할 수 있습니다.", NamedTextColor.RED));
                return;
            }

            Player target = context.get(playerArg).findFirstPlayer(player);
            if (target == null) {
                player.sendMessage("§c해당 플레이어를 찾을 수 없습니다.");
                return;
            }

            if (player.equals(target)) {
                player.sendMessage("§c자기 자신을 관전할 수 없습니다.");
                return;
            }

            // 5-5: stealth player는 관전 불가 (은신 가시성 보호).
            PlayerStats targetStats = playerDataManager.getStats(target.getUuid());
            if (targetStats != null && targetStats.isStealthed()) {
                player.sendMessage(Component.text("§c해당 플레이어는 은신 상태로 관전할 수 없습니다.", NamedTextColor.RED));
                return;
            }

            // Simple SPECTATOR mode port for Minestom
            player.setGameMode(GameMode.SPECTATOR);
            player.setInstance(target.getInstance(), target.getPosition());
            player.sendMessage("§a" + target.getUsername() + "님의 플레이를 관전합니다.");
        }, playerArg);
    }
}
