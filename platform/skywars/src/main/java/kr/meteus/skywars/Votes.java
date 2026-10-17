package kr.meteus.skywars;

import java.util.ArrayList;
import java.util.List;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;

/**
 * SkyWarsReloaded's vote screens as Dialogs: chest, health, time, weather and modifier (VIP and up,
 * like the original's vote permissions given to ranks) and the kit (everyone). Every screen has a
 * random option; the counts are the votes so far.
 */
final class Votes {
    private final MeteusSkyWars plugin;

    Votes(MeteusSkyWars plugin) {
        this.plugin = plugin;
    }

    private static boolean vip(Player p) {
        return MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isAtLeast(Rank.VIP)).orElse(false);
    }

    private static boolean waiting(Game game) {
        return game.state == Game.State.WAITING || game.state == Game.State.STARTING;
    }

    void open(Player player, Game game) {
        if (!waiting(game)) return;
        if (!vip(player)) {
            player.sendMessage(plugin.msg("vote.locked"));
            Sounds.deny(player);
            return;
        }
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("vote.title")).text(plugin.msg("vote.body")).columns(1);
        for (Game.Vote vote : Game.Vote.values()) {
            if (vote == Game.Vote.KIT) continue;
            String mine = game.votes.getOrDefault(player.getUniqueId(), java.util.Map.of()).get(vote);
            dialog.button(plugin.msg("vote.category", Messages.arg("vote", plugin.msg("vote." + vote.key)),
                    Messages.arg("mine", mine == null ? plugin.msg("vote.none") : label(vote, mine))),
                null, 200, (p, r) -> options(p, game, vote));
        }
        dialog.exit(plugin.msg("menu.close")).open(player);
    }

    private Component label(Game.Vote vote, String option) {
        if (option.equals("random")) return plugin.msg("vote.random");
        if (vote == Game.Vote.KIT) {
            Content.Kit kit = plugin.content().kits.get(option);
            return Component.text(kit == null ? option : kit.name());
        }
        return plugin.msg("vote." + vote.key + "." + option);
    }

    private void options(Player player, Game game, Game.Vote vote) {
        if (!waiting(game)) return;
        List<String> options = new ArrayList<>(vote == Game.Vote.KIT ? plugin.content().kits.keySet() : vote.options);
        options.add("random");
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("vote.options.title", Messages.arg("vote", plugin.msg("vote." + vote.key))))
            .columns(2);
        for (String option : options) {
            dialog.button(plugin.msg("vote.option", Messages.arg("option", label(vote, option)), Messages.arg("count", game.count(vote, option))),
                null, 150, (p, r) -> {
                    if (!waiting(game) || game.teamOf(p.getUniqueId()) < 0) return;
                    game.vote(p, vote, option);
                    if (vote != Game.Vote.KIT) open(p, game);
                });
        }
        if (vote == Game.Vote.KIT) dialog.exit(plugin.msg("menu.close"));
        else dialog.exit(plugin.msg("menu.back"), (p, r) -> open(p, game));
        dialog.open(player);
    }

    void kits(Player player, Game game) {
        options(player, game, Game.Vote.KIT);
    }
}
