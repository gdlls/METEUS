package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.Locale;

/**
 * 콘솔 전용 관리 명령어 모음. 모든 명령어는 {@code !(sender instanceof Player)} 조건으로
 * 게임 내 플레이어가 사용할 수 없도록 차단한다.
 */
public class ConsoleCommand {
    public static void register(PlayerDataManager playerDataManager) {
        var commandManager = MinecraftServer.getCommandManager();

        // Console ban command
        Command banCmd = new Command("cban", "콘솔밴");
        banCmd.setCondition((sender, commandString) -> !(sender instanceof Player));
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

        // Console give command — 실제 아이템 지급 (기존에는 메시지만 출력하는 가짜 구현이었음)
        Command giveCmd = new Command("give", "지급");
        giveCmd.setCondition((sender, commandString) -> !(sender instanceof Player));
        giveCmd.addSyntax((sender, context) -> {
            String playerName = context.get("player");
            Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUsername(playerName);
            if (target == null) {
                sender.sendMessage(Component.text("Player not found", NamedTextColor.RED));
                return;
            }
            String itemName = context.get("item");
            int amount = Math.max(1, Math.min(context.get("amount"), 64 * 9));

            Material material;
            try {
                String key = itemName.contains(":") ? itemName.toLowerCase(Locale.ROOT)
                        : "minecraft:" + itemName.toLowerCase(Locale.ROOT);
                material = Material.fromKey(key);
            } catch (Exception e) {
                material = null;
            }
            if (material == null || material == Material.AIR) {
                sender.sendMessage(Component.text("Invalid item: " + itemName, NamedTextColor.RED));
                return;
            }

            ItemStack stack = ItemStack.of(material, amount);
            boolean added = target.getInventory().addItemStack(stack);
            if (!added) {
                sender.sendMessage(Component.text(
                        "Cannot give " + amount + "x " + itemName + " to " + playerName + " (inventory full)",
                        NamedTextColor.RED));
            } else {
                sender.sendMessage(Component.text(
                        "Gave " + amount + "x " + itemName + " to " + playerName, NamedTextColor.GREEN));
            }
        }, ArgumentType.String("player"), ArgumentType.String("item"), ArgumentType.Integer("amount"));
        commandManager.register(giveCmd);

        // Console setrank command
        Command setrankCmd = new Command("setrank", "랭크설정");
        setrankCmd.setCondition((sender, commandString) -> !(sender instanceof Player));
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
        Command setcoinsCmd = new Command("setcoins", "코인설정");
        setcoinsCmd.setCondition((sender, commandString) -> !(sender instanceof Player));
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
    }
}
