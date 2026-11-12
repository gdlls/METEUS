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
        // Stage 1 is decided by the server the player is on: the PvP hub answers "lobby.decide" with
        // handled=true when it put the player back in its own hub (a duel, an FFA arena or a party
        // fight). Only when nobody handled it does the proxy do stage 2 and transfer to the lobby.
        var connection = plugin.link().connection(current);
        if (connection == null || !plugin.backends().byInstance(current).map(b -> b.role().equals("pvp")).orElse(false)) {
            toLobby(player, current);
            return;
        }
        var body = new com.google.gson.JsonObject();
        body.addProperty("uuid", player.getUniqueId().toString());
        connection.request("lobby.decide", body).whenComplete((reply, error) -> {
            boolean handled = error == null && reply != null && reply.body().has("handled")
                && reply.body().get("handled").getAsBoolean();
            if (handled) {
                return;
            }
            // The reply arrives on the link's read thread; Velocity connections may only be touched on
            // its own event loop.
            plugin.proxy().getScheduler().buildTask(plugin, () -> toLobby(player, current)).schedule();
        });
    }

    private void toLobby(Player player, String current) {
        plugin.backends().pick("lobby", current, player.getUniqueId()).ifPresentOrElse(lobby -> {
            plugin.send(player, "lobby.sending");
            player.createConnectionRequest(lobby.server()).connect().thenAccept(result -> {
                if (result.isSuccessful()) return;
                plugin.backends().arrived(player.getUniqueId());
                plugin.send(player, "transfer.failed", Messages.arg("server", lobby.instance()));
            });
        }, () -> plugin.send(player, "lobby.none"));
    }
}
