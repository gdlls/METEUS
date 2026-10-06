package kr.meteus.proxy.command;

import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.proxy.Player;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;

/** /lobby, /hub, /l: works from every server because the proxy owns it. */
public final class LobbyCommand implements SimpleCommand {
    private final MeteusProxy plugin;

    public LobbyCommand(MeteusProxy plugin) {
        this.plugin = plugin;
    }

    @Override
    public void execute(Invocation invocation) {
        if (!(invocation.source() instanceof Player player)) {
            plugin.send(invocation.source(), "common.player-only");
            return;
        }
        String current = player.getCurrentServer().map(s -> s.getServerInfo().getName()).orElse("");
        boolean onLobby = plugin.backends().byInstance(current).map(b -> b.role().equals("lobby")).orElse(false);
        if (onLobby) {
            plugin.send(player, "lobby.already");
            return;
        }
        plugin.backends().pick("lobby", current).ifPresentOrElse(lobby -> {
            plugin.send(player, "lobby.sending");
            player.createConnectionRequest(lobby.server()).connect().thenAccept(result -> {
                if (!result.isSuccessful()) plugin.send(player, "transfer.failed", Messages.arg("server", lobby.instance()));
            });
        }, () -> plugin.send(player, "lobby.none"));
    }
}
