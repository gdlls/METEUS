package kr.meteus.proxy.command;

import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.proxy.Player;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;
import kr.meteus.proxy.net.Backends;

/**
 * /rejoin: back to the match a player left (game servers report it over the link with how long the
 * seat is kept). Logging in again with a seat kept also goes straight back to that server; the game
 * server puts the player back in the match on arrival.
 */
public final class RejoinCommand implements SimpleCommand {
    private record Seat(String instance, long until) {}

    private final MeteusProxy plugin;
    private final Map<UUID, Seat> seats = new ConcurrentHashMap<>();

    public RejoinCommand(MeteusProxy plugin) {
        this.plugin = plugin;
    }

    /** A game server kept (seconds > 0) or freed (0) a player's seat. */
    public void seat(UUID uuid, String instance, int seconds) {
        if (seconds <= 0) seats.remove(uuid);
        else seats.put(uuid, new Seat(instance, System.currentTimeMillis() + seconds * 1000L));
    }

    public void sweep() {
        long now = System.currentTimeMillis();
        seats.values().removeIf(seat -> now > seat.until());
    }

    /** The server holding the player's seat, if it is kept and that server is up. */
    public Optional<Backends.Backend> seatOf(UUID uuid) {
        Seat seat = seats.get(uuid);
        if (seat == null) return Optional.empty();
        if (System.currentTimeMillis() > seat.until()) {
            seats.remove(uuid, seat);
            return Optional.empty();
        }
        return plugin.backends().byInstance(seat.instance());
    }

    @Override
    public void execute(Invocation invocation) {
        if (!(invocation.source() instanceof Player player)) {
            plugin.send(invocation.source(), "common.player-only");
            return;
        }
        seatOf(player.getUniqueId()).ifPresentOrElse(backend -> {
            String current = player.getCurrentServer().map(s -> s.getServerInfo().getName()).orElse("");
            if (current.equals(backend.instance())) {
                plugin.openScreen(player, "rejoin"); // still on that server: it puts the player back
                return;
            }
            plugin.send(player, "rejoin.sending");
            player.createConnectionRequest(backend.server()).connect().thenAccept(result -> {
                if (!result.isSuccessful()) plugin.send(player, "transfer.failed", Messages.arg("server", backend.instance()));
            });
        }, () -> plugin.send(player, "rejoin.none"));
    }
}
