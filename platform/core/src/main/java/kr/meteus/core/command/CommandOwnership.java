package kr.meteus.core.command;

import java.util.List;
import java.util.Map;
import kr.meteus.common.ProxyCommands;
import kr.meteus.core.MeteusCore;
import org.bukkit.Bukkit;
import org.bukkit.command.Command;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.server.ServerLoadEvent;

/**
 * One command, one owner: once every command is registered, the server drops its own commands whose
 * names the proxy owns (vanilla /tell, /kick, /ban ... and their minecraft: forms).
 */
public final class CommandOwnership implements Listener {
    private final MeteusCore core;

    public CommandOwnership(MeteusCore core) {
        this.core = core;
    }

    @EventHandler
    public void onLoad(ServerLoadEvent event) {
        Map<String, Command> known = Bukkit.getCommandMap().getKnownCommands();
        List<String> removed = known.keySet().stream()
            .filter(name -> ProxyCommands.NAMES.contains(name.substring(name.indexOf(':') + 1)))
            .sorted().toList();
        removed.forEach(known::remove);
        if (!removed.isEmpty()) core.getLogger().info("Commands owned by the proxy, removed here: " + removed);
    }

    /** Console only: {@code meteuscore commands} prints this server's root commands. */
    public void register(io.papermc.paper.command.brigadier.Commands commands) {
        commands.register(io.papermc.paper.command.brigadier.Commands.literal("meteuscore")
            .requires(source -> source.getSender() instanceof org.bukkit.command.ConsoleCommandSender
                || source.getSender() instanceof org.bukkit.command.RemoteConsoleCommandSender)
            .then(io.papermc.paper.command.brigadier.Commands.literal("commands").executes(ctx -> {
                ctx.getSource().getSender().sendMessage(String.join(" ", roots()));
                return com.mojang.brigadier.Command.SINGLE_SUCCESS;
            })).build(), "METEUS core diagnostics");
    }

    /** Root command names without a namespace (for tests/check_commands.py). */
    public static List<String> roots() {
        return Bukkit.getCommandMap().getKnownCommands().keySet().stream().filter(n -> !n.contains(":")).sorted().toList();
    }
}
