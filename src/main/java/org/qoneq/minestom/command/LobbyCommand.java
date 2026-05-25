package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.manager.LobbyManager;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.manager.ScoreboardManager;

public class LobbyCommand extends Command {
    public LobbyCommand(GameManager gameManager, DuelManager duelManager, PartyBattleManager partyBattleManager,
            LobbyManager lobbyManager, ScoreboardManager scoreboardManager) {
        super("lobby", "로비", "l");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage("플레이어만 사용 가능합니다.");
                return;
            }

            boolean leftSomething = false;

            if (gameManager.isInGame(player)) {
                gameManager.leaveGame(player);
                leftSomething = true;
            }
            if (duelManager.isInDuel(player)) {
                duelManager.leaveDuel(player);
                leftSomething = true;
            }
            if (partyBattleManager.isInBattle(player)) {
                partyBattleManager.leaveBattle(player);
                leftSomething = true;
            }

            duelManager.leaveQueue(player, false);
            lobbyManager.sendToLobby(player).thenRun(() -> {
                if (player.isOnline()) {
                    lobbyManager.giveLobbyItems(player);
                    scoreboardManager.forceUpdate(player);
                }
            });

            if (leftSomething) {
                player.sendMessage(Component.text("게임에서 퇴장했습니다.", NamedTextColor.GREEN));
            } else {
                player.sendMessage(Component.text("로비로 이동했습니다.", NamedTextColor.GREEN));
            }
        });
    }
}
