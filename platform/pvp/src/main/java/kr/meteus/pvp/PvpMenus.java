package kr.meteus.pvp;

import io.papermc.paper.registry.data.dialog.input.DialogInput;
import io.papermc.paper.registry.data.dialog.input.SingleOptionDialogInput;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import kr.meteus.common.data.StatsRepository.Rating;
import kr.meteus.common.rank.Tier;
import kr.meteus.common.rating.Elo;
import kr.meteus.common.text.Messages;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;

/** PvP Dialog menus (chest screens for clients before 1.21.6). */
final class PvpMenus {
    private final MeteusPvp pvp;

    PvpMenus(MeteusPvp pvp) {
        this.pvp = pvp;
    }

    private kr.meteus.core.ui.Menus.DialogBuilder dialog(String titleKey) {
        return pvp.core().menus().dialog(pvp.msg(titleKey));
    }

    /** Tier label for a rating, or "배치 중" during placement games. */
    static String tier(Rating rating) {
        return rating.games() < Elo.PLACEMENT_GAMES ? "<gray>배치 중 (" + rating.games() + "/" + Elo.PLACEMENT_GAMES + ")</gray>"
            : Tier.of(rating.elo()).label();
    }

    void ffaKits(Player player) {
        var d = dialog("menu.ffa.title").text(pvp.msg("menu.ffa.body")).columns(3);
        Kit current = pvp.players().get(player).ffaKit;
        for (Kit kit : Kit.values()) {
            d.button(pvp.msg(kit == current ? "menu.kit.selected" : "menu.kit", Messages.arg("kit", kit.display())),
                pvp.msg("menu.ffa.tip", Messages.arg("count", pvp.ffa().players(kit))), 100, (p, r) -> pvp.ffa().select(p, kit));
        }
        d.exit(pvp.msg("menu.close")).open(player);
    }

    /** Ranked queue: "키트를 클릭하여 해당 대기열에 참가하세요!" with counts and the player's rating per kit. */
    void queue(Player player) {
        PvpPlayers.Data data = pvp.players().get(player);
        Kit queued = pvp.duels().queueOf(player).orElse(null);
        var d = dialog("menu.queue.title").text(pvp.msg("menu.queue.body")).columns(3);
        for (Kit kit : Kit.values()) {
            Rating rating = data.rating(kit);
            d.button(pvp.msg(kit == queued ? "menu.kit.selected" : "menu.kit", Messages.arg("kit", kit.display())),
                pvp.msg("menu.queue.tip", Messages.arg("waiting", pvp.duels().queued(kit)), Messages.arg("playing", pvp.duels().playing(kit) * 2),
                    Messages.arg("elo", rating.elo()), Messages.styled("tier", tier(rating))),
                100, (p, r) -> pvp.duels().toggleQueue(p, kit));
        }
        d.button(pvp.msg("menu.queue.custom"), pvp.msg("menu.queue.custom.tip", Messages.arg("waiting", pvp.duels().customQueued())), 100,
            (p, r) -> customQueue(p));
        d.exit(pvp.msg("menu.close")).open(player);
    }

    /** Vanilla kit queue: pick one of your kits (or build one first). */
    void customQueue(Player player) {
        var kits = pvp.players().get(player).customKits;
        if (kits.isEmpty()) {
            player.sendMessage(pvp.msg("menu.queue.custom.none"));
            pvp.vanillaEditor().list(player);
            return;
        }
        var d = dialog("menu.queue.custom").text(pvp.msg("menu.queue.custom.body")).columns(2);
        for (var kit : kits.values()) {
            d.button(pvp.msg("vanilla.list.entry", Messages.arg("name", kit.name())), null, 150,
                (p, r) -> pvp.duels().toggleCustomQueue(p, CustomKits.decode(kit.contents()), kit.name()));
        }
        d.exit(pvp.msg("menu.close")).open(player);
    }

    /** Friendly duel: pick the kit and the number of rounds to win. */
    void invite(Player player, Player target) {
        List<SingleOptionDialogInput.OptionEntry> kits = new ArrayList<>();
        for (Kit kit : Kit.values()) {
            kits.add(SingleOptionDialogInput.OptionEntry.create(kit.id(), Component.text(kit.display()), kit == Kit.SWORD));
        }
        for (var custom : pvp.players().get(player).customKits.values()) {
            kits.add(SingleOptionDialogInput.OptionEntry.create("custom:" + custom.slot(),
                pvp.msg("menu.invite.custom", Messages.arg("name", custom.name())), false));
        }
        List<SingleOptionDialogInput.OptionEntry> rounds = List.of(
            SingleOptionDialogInput.OptionEntry.create("1", pvp.msg("menu.invite.rounds", Messages.arg("n", 1)), true),
            SingleOptionDialogInput.OptionEntry.create("3", pvp.msg("menu.invite.rounds", Messages.arg("n", 3)), false),
            SingleOptionDialogInput.OptionEntry.create("5", pvp.msg("menu.invite.rounds", Messages.arg("n", 5)), false));
        dialog("menu.invite.title")
            .text(pvp.msg("menu.invite.body", Messages.arg("name", target.getName())))
            .input(DialogInput.singleOption("kit", pvp.msg("menu.invite.kit"), kits).width(200).build())
            .input(DialogInput.singleOption("rounds", pvp.msg("menu.invite.score"), rounds).width(200).build())
            .button(pvp.msg("menu.invite.send"), null, 150, (p, r) -> {
                String choice = r.getText("kit") == null ? "sword" : r.getText("kit");
                int n = Integer.parseInt(r.getText("rounds") == null ? "1" : r.getText("rounds"));
                Player t = Bukkit.getPlayer(target.getUniqueId());
                if (t == null) {
                    p.sendMessage(pvp.core().text().get("common.player-offline"));
                } else if (choice.startsWith("custom:")) {
                    var custom = pvp.players().get(p).customKits.get(Integer.parseInt(choice.substring(7)));
                    if (custom != null) pvp.duels().invite(p, t, Kit.VANILLA, n, CustomKits.decode(custom.contents()), custom.name());
                } else {
                    pvp.duels().invite(p, t, Kit.byId(choice).orElse(Kit.SWORD), n);
                }
            })
            .exit(pvp.msg("menu.close"))
            .open(player);
    }

    /** The hub's nether star: the PvP menu. */
    void main(Player player) {
        dialog("menu.main.title").columns(2)
            .button(pvp.msg("menu.main.ffa"), null, 150, (p, r) -> ffaKits(p))
            .button(pvp.msg("menu.main.queue"), null, 150, (p, r) -> queue(p))
            .button(pvp.msg("menu.main.layout"), null, 150, (p, r) -> pvp.kitEditor().choose(p))
            .button(pvp.msg("menu.main.stats"), null, 150, (p, r) -> stats(p, p.getName(), pvp.players().get(p)))
            .button(pvp.msg("menu.main.ranking"), null, 150, (p, r) -> ranking(p, Kit.SWORD))
            .button(pvp.msg("menu.main.party"), null, 150, (p, r) -> party(p))
            .button(pvp.msg("menu.main.settings"), null, 150, (p, r) -> p.performCommand("settings"))
            .button(pvp.msg("menu.main.lobby"), null, 150, (p, r) -> pvp.core().link().runProxyCommand(p, "lobby"))
            .exit(pvp.msg("menu.close"))
            .open(player);
    }

    void stats(Player viewer, String name, PvpPlayers.Data data) {
        long kills = data.count("kills"), deaths = data.count("deaths");
        String kd = deaths == 0 ? String.valueOf(kills) : String.format(Locale.ROOT, "%.2f", (double) kills / deaths);
        var d = dialog("menu.stats.title").text(pvp.msg("menu.stats.body", Messages.arg("name", name), Messages.arg("kills", kills),
            Messages.arg("deaths", deaths), Messages.arg("kd", kd), Messages.arg("best", data.count("best_streak")),
            Messages.arg("wins", data.count("duel_wins")), Messages.arg("losses", data.count("duel_losses"))));
        for (Kit kit : Kit.values()) {
            Rating rating = data.rating(kit);
            if (rating.games() == 0) continue;
            d.text(pvp.msg("menu.stats.kit", Messages.arg("kit", kit.display()), Messages.arg("elo", rating.elo()),
                Messages.styled("tier", tier(rating)), Messages.arg("games", rating.games()), Messages.arg("wins", rating.wins())));
        }
        d.exit(pvp.msg("menu.close")).open(viewer);
    }

    /** Top 10 of a kit plus the viewer's place; ◀ ▶ switch the kit (screenshots 3, 4, 7). */
    void ranking(Player player, Kit kit) {
        var stats = pvp.core().stats();
        stats.topRatings(kit.mode(), 10).thenCombine(stats.ratingPlace(player.getUniqueId(), kit.mode()), (top, place) -> {
            Bukkit.getScheduler().runTask(pvp, () -> {
                if (!player.isOnline()) return;
                var d = dialog("menu.ranking.title").text(pvp.msg("menu.ranking.kit", Messages.arg("kit", kit.display())));
                if (top.isEmpty()) d.text(pvp.msg("menu.ranking.empty"));
                for (int i = 0; i < top.size(); i++) {
                    var e = top.get(i);
                    d.text(pvp.msg("menu.ranking.entry", Messages.arg("place", i + 1), Messages.arg("name", e.name()),
                        Messages.styled("tier", Tier.of((int) e.value()).label()), Messages.arg("elo", e.value())));
                }
                d.text(place > 0 ? pvp.msg("menu.ranking.mine", Messages.arg("place", place)) : pvp.msg("menu.ranking.unranked"));
                Kit prev = Kit.values()[(kit.ordinal() + Kit.values().length - 1) % Kit.values().length];
                Kit next = Kit.values()[(kit.ordinal() + 1) % Kit.values().length];
                d.columns(2)
                    .button(pvp.msg("menu.ranking.prev", Messages.arg("kit", prev.display())), null, 150, (p, r) -> ranking(p, prev))
                    .button(pvp.msg("menu.ranking.next", Messages.arg("kit", next.display())), null, 150, (p, r) -> ranking(p, next))
                    .exit(pvp.msg("menu.close"))
                    .open(player);
            });
            return null;
        }).exceptionally(error -> {
            player.sendMessage(pvp.core().text().get("common.storage-unavailable"));
            return null;
        });
    }

    /**
     * Party battles: the leader picks the mode and the kit; members see who leads. Without a party,
     * the party screen (create or join) opens instead.
     */
    void party(Player player) {
        var party = pvp.core().parties().of(player.getUniqueId()).orElse(null);
        if (party == null) {
            player.sendMessage(pvp.msg("party.none"));
            pvp.core().partyMenu().open(player);
            return;
        }
        if (!party.isLeader(player.getUniqueId())) {
            String leader = java.util.Optional.ofNullable(Bukkit.getOfflinePlayer(party.leader()).getName()).orElse("?");
            dialog("menu.party.title").text(pvp.msg("menu.party.member", Messages.arg("leader", leader)))
                .button(pvp.msg("menu.party.manage"), null, 150, (p, r) -> pvp.core().partyMenu().open(p))
                .exit(pvp.msg("menu.close")).open(player);
            return;
        }
        List<SingleOptionDialogInput.OptionEntry> modes = new ArrayList<>();
        for (PartyFights.Mode mode : PartyFights.Mode.values()) {
            modes.add(SingleOptionDialogInput.OptionEntry.create(mode.name(), Component.text(mode.display), mode == PartyFights.Mode.SPLIT));
        }
        List<SingleOptionDialogInput.OptionEntry> kits = new ArrayList<>();
        for (Kit kit : Kit.values()) {
            if (kit == Kit.VANILLA) continue;
            kits.add(SingleOptionDialogInput.OptionEntry.create(kit.id(), Component.text(kit.display()), kit == Kit.SWORD));
        }
        dialog("menu.party.title")
            .text(pvp.msg("menu.party.body", Messages.arg("count", party.members().size())))
            .input(DialogInput.singleOption("mode", pvp.msg("menu.party.mode"), modes).width(200).build())
            .input(DialogInput.singleOption("kit", pvp.msg("menu.invite.kit"), kits).width(200).build())
            .button(pvp.msg("menu.party.start"), null, 150, (p, r) -> {
                PartyFights.Mode mode = PartyFights.Mode.valueOf(r.getText("mode") == null ? "SPLIT" : r.getText("mode"));
                pvp.partyFights().start(p, mode, Kit.byId(r.getText("kit") == null ? "sword" : r.getText("kit")).orElse(Kit.SWORD));
            })
            .button(pvp.msg("menu.party.manage"), null, 150, (p, r) -> pvp.core().partyMenu().open(p))
            .exit(pvp.msg("menu.close"))
            .open(player);
    }

    /** Arrival from a lobby NPC or menu ("pvp", "pvp:ffa", "pvp:ranked", "pvp:unranked", "pvp:party"). */
    void arrive(Player player, String hint) {
        String mode = hint.contains(":") ? hint.substring(hint.indexOf(':') + 1) : "";
        Bukkit.getScheduler().runTaskLater(pvp, () -> {
            if (!player.isOnline()) return;
            switch (mode) {
                case "ffa" -> ffaKits(player);
                case "ranked" -> queue(player);
                case "unranked" -> player.sendMessage(pvp.msg("arrive.unranked"));
                case "party" -> party(player);
                default -> { }
            }
        }, 10L);
    }
}
