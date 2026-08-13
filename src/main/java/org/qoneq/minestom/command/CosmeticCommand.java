package org.qoneq.minestom.command;

import net.minestom.server.command.builder.CommandExecutor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.CosmeticMenuGUI;
import org.qoneq.minestom.manager.CosmeticManager;

import org.qoneq.minestom.gui.KillMessageGUI;
import net.minestom.server.command.builder.arguments.ArgumentType;

public class CosmeticCommand extends Command {
    public CosmeticCommand(CosmeticManager cosmeticManager, CosmeticMenuGUI cosmeticMenuGUI, KillMessageGUI killMessageGUI) {
        super("cosmetic", "cosmetics", "치장", "치장품", "c");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            cosmeticMenuGUI.open(player);
        });

        CommandExecutor killMsgExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            killMessageGUI.open(player);
        };
        addSyntax(killMsgExec, ArgumentType.Literal("killmessage"));
        addSyntax(killMsgExec, ArgumentType.Literal("킬메시지"));
    }
}