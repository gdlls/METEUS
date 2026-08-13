package org.qoneq.minestom.command;

import net.minestom.server.command.builder.CommandExecutor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.gui.KitSelectorGUI;

import org.qoneq.minestom.manager.KitCustomizationManager;
import org.qoneq.minestom.gui.KitCustomizationGUI;
import net.minestom.server.command.builder.arguments.ArgumentType;

public class KitCommand extends Command {
    public KitCommand(KitSelectorGUI kitSelectorGUI, KitCustomizationManager manager) {
        super("kit", "킷", "k");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            kitSelectorGUI.open(player);
        });

        var subCommandArg = ArgumentType.Word("sub").from("custom", "커스텀");
        
        CommandExecutor customExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            KitCustomizationGUI.open(player, manager);
        };
        addSyntax(customExec, ArgumentType.Literal("custom"));
        addSyntax(customExec, ArgumentType.Literal("커스텀"));
    }
}
