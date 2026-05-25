package org.qoneq.minestom.command;

import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.WorldManager;

public class TeleportCommands {
    public static void register(WorldManager worldManager) {
        var commandManager = net.minestom.server.MinecraftServer.getCommandManager();

        // Dedicated command classes (LobbyCommand, SpawnCommand) handle these now.
    }
}
