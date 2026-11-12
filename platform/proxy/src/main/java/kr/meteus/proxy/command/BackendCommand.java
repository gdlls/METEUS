package kr.meteus.proxy.command;

import com.velocitypowered.api.command.CommandSource;
import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.proxy.Player;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;
import kr.meteus.proxy.net.Backends;

/**
 * Console only (tools/run.py drain/restart use it): {@code backend list}, {@code backend drain <id>}
 * (no new players; players already there stay), {@code backend open <id>} and
 * {@code backend evacuate <id>} (moves everyone on it to another server of its game, or a lobby).
 */
public final class BackendCommand implements SimpleCommand {
    private final MeteusProxy plugin;

    public BackendCommand(MeteusProxy plugin) {
        this.plugin = plugin;
    }

    @Override
    public boolean hasPermission(Invocation invocation) {
        return Commands.isConsole(invocation.source());
    }

    @Override
    public void execute(Invocation invocation) {
        CommandSource source = invocation.source();
        String[] args = invocation.arguments();
        String sub = args.length == 0 ? "list" : args[0].toLowerCase(Locale.ROOT);
        if (sub.equals("list")) {
            List<Backends.Backend> all = new ArrayList<>(plugin.backends().all());
            all.sort((a, b) -> a.instance().compareTo(b.instance()));
            for (Backends.Backend b : all) {
                String state = b.drained() ? "DRAINED" : b.routable() ? b.state().name() : b.state().name() + "(stale)";
                plugin.send(source, "backend.line", Messages.arg("server", b.instance()), Messages.arg("role", b.role()),
                    Messages.arg("state", state), Messages.arg("players", b.players()), Messages.arg("soft", b.softCap()),
                    Messages.arg("max", b.maxPlayers()), Messages.arg("mspt", String.format(Locale.ROOT, "%.1f", b.mspt())));
            }
            return;
        }
        if (args.length < 2) {
            plugin.send(source, "backend.usage");
            return;
        }
        String id = args[1];
        Optional<Backends.Backend> backend = plugin.backends().byInstance(id);
        if (backend.isEmpty()) {
            plugin.send(source, "backend.unknown", Messages.arg("server", id));
            return;
        }
        switch (sub) {
            case "drain", "open" -> {
                boolean on = sub.equals("drain");
                plugin.backends().drain(id, on);
                var connection = plugin.link().connection(id);
                if (connection != null) {
                    var body = new com.google.gson.JsonObject();
                    body.addProperty("on", on);
                    try {
                        connection.send("drain", body);
                    } catch (RuntimeException ignored) {
                        // the link is going away; the drain still holds on the proxy side
                    }
                }
                plugin.send(source, on ? "backend.drained" : "backend.opened", Messages.arg("server", id));
            }
            case "evacuate" -> evacuate(source, backend.get());
            default -> plugin.send(source, "backend.usage");
        }
    }

    private void evacuate(CommandSource source, Backends.Backend from) {
        var players = new ArrayList<>(from.server().getPlayersConnected());
        plugin.send(source, "backend.evacuating", Messages.arg("server", from.instance()), Messages.arg("count", players.size()));
        for (Player player : players) {
            Optional<Backends.Backend> next = plugin.backends().pick(from.role(), from.instance(), player.getUniqueId());
            if (next.isEmpty()) next = plugin.backends().pick("lobby", from.instance(), player.getUniqueId());
            next.ifPresent(target -> {
                plugin.send(player, "backend.moved");
                player.createConnectionRequest(target.server()).connect().thenAccept(result -> {
                    if (!result.isSuccessful()) plugin.backends().arrived(player.getUniqueId());
                });
            });
        }
    }

    @Override
    public List<String> suggest(Invocation invocation) {
        String[] args = invocation.arguments();
        if (args.length <= 1) return List.of("list", "drain", "open", "evacuate");
        return plugin.backends().all().stream().map(Backends.Backend::instance).sorted().toList();
    }
}
