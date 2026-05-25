package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;

public class MiscCommands {
    public static void register() {
        var commandManager = net.minestom.server.MinecraftServer.getCommandManager();

        // Misc utility commands not covered elsewhere can stay here.
        // But currently most are handled by dedicated classes.
    }
}
