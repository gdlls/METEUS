package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.game.FFAMode;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.manager.PartyBattleManager;

public class LeaveCommand extends Command {
    public LeaveCommand(GameManager gameManager, DuelManager duelManager, PartyBattleManager partyBattleManager) {
        super("leave", "exit", "quit", "나가기");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) {
                sender.sendMessage("플레이어만 사용 가능합니다.");
                return;
            }

            boolean leftSomething = false;

            // Duel
            if (duelManager.isInDuel(player)) {
                duelManager.leaveDuel(player);
                leftSomething = true;
            }
            // Party Battle
            if (partyBattleManager.isInBattle(player)) {
                partyBattleManager.leaveBattle(player);
                leftSomething = true;
            }
            // FFA - if in active combat, end the fight and return to waiting state
            // If just waiting (no active combat), do nothing
            if (!leftSomething && gameManager.isInGame(player)) {
                org.qoneq.minestom.game.AbstractGameMode mode = gameManager.getPlayerGame(player);
                if (mode instanceof FFAMode ffa) {
                    if (ffa.isInCombat(player)) {
                        // End the active fight - this resets the player to waiting state
                        // The opponent gets the win
                        Player opponent = gameManager.getCombatOpponent(player);
                        if (opponent != null) {
                            ffa.handleLeaveInCombat(player, opponent);
                        } else {
                            ffa.forceResetToWaiting(player);
                        }
                        player.sendMessage(Component.text("전투를 포기했습니다.", NamedTextColor.YELLOW));
                        leftSomething = true;
                    }
                    // If just waiting in FFA, no need to "leave" - they're already in the lobby-like state
                }
            }

            if (!leftSomething) {
                player.sendMessage(Component.text("현재 진행 중인 게임이 없습니다.", NamedTextColor.YELLOW));
            }
        });
    }
}
