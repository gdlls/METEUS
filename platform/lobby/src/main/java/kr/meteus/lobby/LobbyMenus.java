package kr.meteus.lobby;

import java.util.Map;
import kr.meteus.common.Meteus;
import kr.meteus.common.text.Messages;
import kr.meteus.core.net.Network;
import org.bukkit.entity.Player;

/**
 * The lobby's Dialog menus (shown as chest screens to clients older than 1.21.6): the main menu,
 * the game selector with live counts, the lobby selector and the command guide.
 */
final class LobbyMenus {
    private final MeteusLobby lobby;

    LobbyMenus(MeteusLobby lobby) {
        this.lobby = lobby;
    }

    void main(Player player) {
        var text = lobby.text();
        lobby.core().menus().dialog(text.get("menu.title"))
            .text(text.get("menu.body", Messages.arg("online", Math.max(1, lobby.core().network().total()))))
            .columns(2)
            .button(text.get("menu.games"), text.get("menu.games.tip"), 150, (p, r) -> games(p))
            .button(text.get("menu.lobbies"), text.get("menu.lobbies.tip"), 150, (p, r) -> lobbies(p))
            .button(text.get("menu.friends"), text.get("menu.friends.tip"), 150, (p, r) -> lobby.core().link().runProxyCommand(p, "friend list"))
            .button(text.get("menu.party"), text.get("menu.party.tip"), 150, (p, r) -> lobby.core().partyMenu().open(p))
            .button(text.get("menu.settings"), text.get("menu.settings.tip"), 150, (p, r) -> p.performCommand("settings"))
            .button(text.get("menu.cosmetics"), text.get("menu.cosmetics.tip"), 150, (p, r) -> cosmetics(p))
            .button(text.get("menu.ranking"), text.get("menu.ranking.tip"), 150,
                (p, r) -> lobby.core().leaderboards().open(p, lobby.core().leaderboards().ordered(), 0, null))
            .button(text.get("menu.help"), text.get("menu.help.tip"), 150, (p, r) -> help(p))
            .exit(text.get("menu.close"))
            .open(player);
    }

    /** Game selector: each game with its player count (arcade games share their servers' count). */
    void games(Player player) {
        var text = lobby.text();
        Network network = lobby.core().network();
        var dialog = lobby.core().menus().dialog(text.get("games.title")).text(text.get("games.body")).columns(2);
        for (Game game : Game.values()) {
            int count = game.playerCount(network);
            dialog.button(text.parse(game.title),
                game.ownsRole(network) ? text.get("games.tip", Messages.arg("count", count)) : text.get("games.tip-arcade", Messages.arg("count", count)),
                150, (p, r) -> {
                    if (game.modes().isEmpty()) join(p, game, null);
                    else modes(p, game);
                });
        }
        dialog.exit(text.get("menu.close")).open(player);
    }

    /** A game with modes: its hub, or straight into a match of one mode. */
    void modes(Player player, Game game) {
        var text = lobby.text();
        var dialog = lobby.core().menus().dialog(text.parse(game.title)).text(text.get("modes.body")).columns(2);
        dialog.button(text.get("modes.hub"), text.get("modes.hub.tip"), 150, (p, r) -> join(p, game, null));
        for (String[] mode : game.modes()) {
            dialog.button(text.get("modes.entry", Messages.arg("mode", mode[1])), text.get("modes.entry.tip"), 150, (p, r) -> join(p, game, mode[0]));
        }
        dialog.button(text.get("modes.back"), null, 150, (p, r) -> games(p));
        dialog.exit(text.get("menu.close")).open(player);
    }

    /** Sends the player to a server of the game's role, with the game (and mode) as arrival hint. */
    void join(Player player, Game game, String mode) {
        String hint = mode == null ? game.id() : game.id() + ":" + mode;
        String targetRole = game.targetRole(lobby.core().network());
        if (lobby.core().network().instances().values().stream().noneMatch(i -> i.role().equals(targetRole))) {
            player.sendMessage(lobby.msg("game.unavailable", Messages.styled("game", game.title)));
            return;
        }
        player.sendMessage(lobby.msg("game.sending", Messages.styled("game", game.title)));
        lobby.core().link().transfer(player, "role:" + targetRole, hint).exceptionally(error -> {
            player.sendMessage(lobby.msg("game.failed", Messages.styled("game", game.title)));
            return null;
        });
    }

    /** Lobby selector: every lobby instance with its count; the current one is marked. */
    void lobbies(Player player) {
        var text = lobby.text();
        var dialog = lobby.core().menus().dialog(text.get("lobbies.title")).columns(3);
        for (Map.Entry<String, Network.Instance> e : lobby.core().network().instances().entrySet()) {
            Network.Instance instance = e.getValue();
            if (!instance.role().equals("lobby")) continue;
            String number = instance.id().substring(instance.id().lastIndexOf('-') + 1);
            boolean here = instance.id().equals(Meteus.instance());
            dialog.button(text.get(here ? "lobbies.current" : "lobbies.entry", Messages.arg("number", number)),
                text.get("lobbies.tip", Messages.arg("count", instance.players())), 100, (p, r) -> {
                    if (here) {
                        p.sendMessage(lobby.msg("lobbies.already"));
                        return;
                    }
                    lobby.core().link().transfer(p, "instance:" + instance.id()).exceptionally(error -> {
                        p.sendMessage(lobby.msg("game.failed", Messages.arg("game", "로비 #" + number)));
                        return null;
                    });
                });
        }
        dialog.exit(text.get("menu.close")).open(player);
    }

    void help(Player player) {
        var text = lobby.text();
        lobby.core().menus().dialog(text.get("help.title"))
            .text(text.get("help.body"))
            .exit(text.get("menu.close"))
            .open(player);
    }

    /** Cosmetics arrive with the PvP cosmetic system (P3); until then the menu says so. */
    void cosmetics(Player player) {
        lobby.core().cosmetics().open(player);
    }
}
