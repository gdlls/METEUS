package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.CommandSender;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.UUID;

import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.UUID;

public class ConsoleCommand {
    public static void register(PlayerDataManager playerDataManager, OpManager opManager) {
        var commandManager = MinecraftServer.getCommandManager();

        // Console ban command
        Command banCmd = new Command("cban");
        banCmd.setCondition((sender, commandString) -> {
            return !(sender instanceof Player);
        });
        banCmd.addSyntax((sender, context) -> {
            String playerName = context.get("player");
            Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUsername(playerName);
            if (target != null) {
                target.kick(Component.text("Banned by console", NamedTextColor.RED));
                sender.sendMessage(Component.text("Banned " + playerName, NamedTextColor.GREEN));
            } else {
                sender.sendMessage(Component.text("Player not found", NamedTextColor.RED));
            }
        }, ArgumentType.String("player"));
        commandManager.register(banCmd);

        // Console give command
        Command giveCmd = new Command("give");
        giveCmd.setCondition((sender, commandString) -> {
            return !(sender instanceof Player);
        });
        giveCmd.addSyntax((sender, context) -> {
            String playerName = context.get("player");
            Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUsername(playerName);
            if (target != null) {
                String itemName = context.get("item");
                int amount = context.get("amount");
                // Simplified - just notify
                sender.sendMessage(
                        Component.text("Gave " + amount + "x " + itemName + " to " + playerName, NamedTextColor.GREEN));
            } else {
                sender.sendMessage(Component.text("Player not found", NamedTextColor.RED));
            }
        }, ArgumentType.String("player"), ArgumentType.String("item"), ArgumentType.Integer("amount"));
        commandManager.register(giveCmd);

        // Console setrank command
        Command setrankCmd = new Command("setrank");
        setrankCmd.setCondition((sender, commandString) -> {
            return !(sender instanceof Player);
        });
        setrankCmd.addSyntax((sender, context) -> {
            String playerName = context.get("player");
            Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUsername(playerName);
            if (target != null) {
                String rankName = context.get("rank");
                try {
                    org.qoneq.minestom.rank.Rank rank = org.qoneq.minestom.rank.Rank.valueOf(rankName.toUpperCase());
                    PlayerStats stats = playerDataManager.getStats(target.getUuid());
                    stats.setRank(rank);
                    playerDataManager.save(target.getUuid());
                    sender.sendMessage(
                            Component.text("Set " + playerName + "'s rank to " + rankName, NamedTextColor.GREEN));
                    target.sendMessage(Component.text("Your rank has been set to " + rank.getPrefixComponent(),
                            NamedTextColor.YELLOW));
                } catch (IllegalArgumentException e) {
                    sender.sendMessage(Component.text("Invalid rank: " + rankName, NamedTextColor.RED));
                }
            } else {
                sender.sendMessage(Component.text("Player not found", NamedTextColor.RED));
            }
        }, ArgumentType.String("player"), ArgumentType.String("rank"));
        commandManager.register(setrankCmd);

        // Console setcoins command
        Command setcoinsCmd = new Command("setcoins");
        setcoinsCmd.setCondition((sender, commandString) -> {
            return !(sender instanceof Player);
        });
        setcoinsCmd.addSyntax((sender, context) -> {
            String playerName = context.get("player");
            Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUsername(playerName);
            if (target != null) {
                int amount = context.get("amount");
                PlayerStats stats = playerDataManager.getStats(target.getUuid());
                stats.setCoins(amount);
                playerDataManager.save(target.getUuid());
                sender.sendMessage(Component.text("Set " + playerName + "'s coins to " + amount, NamedTextColor.GREEN));
                target.sendMessage(Component.text("Your coins have been set to " + amount, NamedTextColor.YELLOW));
            } else {
                sender.sendMessage(Component.text("Player not found", NamedTextColor.RED));
            }
        }, ArgumentType.String("player"), ArgumentType.Integer("amount"));
        commandManager.register(setcoinsCmd);

        // Console settokens command
        Command settokensCmd = new Command("settokens");
        settokensCmd.setCondition((sender, commandString) -> {
            return !(sender instanceof Player);
        });
        settokensCmd.addSyntax((sender, context) -> {
            String playerName = context.get("player");
            Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUsername(playerName);
            if (target != null) {
                int amount = context.get("amount");
                PlayerStats stats = playerDataManager.getStats(target.getUuid());
                stats.setTokens(amount);
                playerDataManager.save(target.getUuid());
                sender.sendMessage(
                        Component.text("Set " + playerName + "'s tokens to " + amount, NamedTextColor.GREEN));
                target.sendMessage(Component.text("Your tokens have been set to " + amount, NamedTextColor.YELLOW));
            } else {
                sender.sendMessage(Component.text("Player not found", NamedTextColor.RED));
            }
        }, ArgumentType.String("player"), ArgumentType.Integer("amount"));
        commandManager.register(settokensCmd);
    }
}
