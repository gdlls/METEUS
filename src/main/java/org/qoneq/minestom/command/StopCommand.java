package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;

public class StopCommand extends Command {
    public StopCommand() {
        super("stop", "shutdown");

        // 오직 콘솔에서만 실행 가능하도록 설정
        setCondition((sender, commandString) -> !(sender instanceof Player));

        setDefaultExecutor((sender, context) -> {
            System.out.println("서버가 종료됩니다...");
            MinecraftServer.stopCleanly();
            System.exit(0);
        });
    }
}
