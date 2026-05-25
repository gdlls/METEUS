package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.command.builder.arguments.ArgumentWord;
import net.minestom.server.command.builder.arguments.minecraft.ArgumentEntity;
import net.minestom.server.command.builder.suggestion.SuggestionEntry;
import net.minestom.server.entity.Player;
import net.minestom.server.utils.entity.EntityFinder;

public class KickCommand extends Command {
    public KickCommand(org.qoneq.minestom.manager.OpManager opManager, org.qoneq.minestom.manager.PlayerDataManager dataManager) {
        super("kick");

        setCondition((sender, commandString) -> {
            if (sender instanceof Player p) {
                return opManager.hasAdminPermission(p, dataManager);
            }
            return true; // Console
        });

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true);
        var reasonArg = ArgumentType.StringArray("reason");

        addSyntax((sender, context) -> {
            EntityFinder finder = context.get(playerArg);
            Player target = finder.findFirstPlayer(sender);
            String[] reasonParts = context.get(reasonArg);
            String reason = reasonParts != null ? String.join(" ", reasonParts) : "관리자에 의해 퇴장되었습니다.";

            if (target != null) {
                target.kick(Component.text(reason, NamedTextColor.RED));
                sender.sendMessage(
                        Component.text(target.getUsername() + "을(를) 퇴장시켰습니다. 사유: " + reason, NamedTextColor.GREEN));
            } else {
                sender.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
            }
        }, playerArg, reasonArg);

        addSyntax((sender, context) -> {
            EntityFinder finder = context.get(playerArg);
            Player target = finder.findFirstPlayer(sender);
            if (target != null) {
                target.kick(Component.text("관리자에 의해 퇴장되었습니다.", NamedTextColor.RED));
                sender.sendMessage(Component.text(target.getUsername() + "을(를) 퇴장시켰습니다.", NamedTextColor.GREEN));
            } else {
                sender.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
            }
        }, playerArg);
    }
}
