package com.meteus.platform;

import com.meteus.MeteusPlugin;
import com.meteus.data.Database;
import com.meteus.gui.FriendMenu;
import com.meteus.gui.PartyMenu;
import com.meteus.rank.RankService;
import com.meteus.social.PartyService;
import com.meteus.social.SocialServices;
import com.meteus.staff.MuteService;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.logging.Level;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.net.NetworkChangeEvent;
import kr.meteus.core.net.PartyView;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;

/**
 * METEUS: puts the PvP plugin on the network.
 *
 * <ul>
 *   <li>Parties are the proxy's: the plugin's party service mirrors the core's copy of them and turns
 *       party actions into proxy commands.</li>
 *   <li>Friends, blocks, ranks and mutes are stored in the network's tables; when the proxy or another
 *       server changes them, the plugin's caches re-read the players concerned.</li>
 *   <li>The network's /friend and /party (owned by the proxy) open this plugin's menus here.</li>
 *   <li>The plugin draws its own sidebar, name tags and tab names, so the core's are turned off here.</li>
 *   <li>The network leaderboards get the PvP records ({@link NetworkLeaderboards}).</li>
 * </ul>
 */
public final class NetworkBridge implements Listener {
    private final MeteusPlugin plugin;
    private final SocialServices social;
    private final RankService ranks;
    private final MuteService mutes;

    private NetworkBridge(MeteusPlugin plugin, SocialServices social, RankService ranks, MuteService mutes) {
        this.plugin = plugin;
        this.social = social;
        this.ranks = ranks;
        this.mutes = mutes;
    }

    /** Main thread, once the plugin's services exist. Does nothing off the network (the plugin's tests). */
    public static void install(MeteusPlugin plugin, Database database, SocialServices social, RankService ranks, MuteService mutes) {
        if (database.dialect() != Database.Dialect.POSTGRES) return;
        Network.start(database, plugin.getLogger());
        PartyService.network = Network::proxyCommand;
        MeteusCore core = MeteusCore.get();
        core.sidebars().disable();
        core.nameTags().disable();
        core.screen("friends", player -> FriendMenu.open(social, player));
        core.screen("party", player -> new PartyMenu(social, player).open(player));
        NetworkBridge bridge = new NetworkBridge(plugin, social, ranks, mutes);
        Bukkit.getPluginManager().registerEvents(bridge, plugin);
        leaderboards = new NetworkLeaderboards(plugin, database);
        leaderboards.start();
        for (PartyView.Party party : core.parties().all()) bridge.mirror(party);
        for (org.bukkit.World world : Bukkit.getWorlds()) noLocatorBar(world);
    }

    /**
     * The locator bar (1.21.6+ player dots on the experience bar) is off in every world of the network
     * (the core's worlds, and the PvP server's before this plugin). The server keeps a connection per
     * pair of players and recomputes it on every move: with the PvP hub's crowd that was over a tenth of
     * the tick. Off here too, the PvP server looks as it did on the network before.
     */
    private static void noLocatorBar(org.bukkit.World world) {
        world.setGameRule(org.bukkit.GameRules.LOCATOR_BAR, false);
    }

    @EventHandler
    public void onWorldLoad(org.bukkit.event.world.WorldLoadEvent event) {
        noLocatorBar(event.getWorld());
    }

    /**
     * Two-stage /lobby (the proxy owns the command): the proxy first asks this server. A player in a
     * game here (an arena, UHC, POT, spectating) goes back to the PvP hub, as with the plugin's /hub,
     * and stays on this server; a player fighting is told to finish first; only a player already in
     * the hub is left to the proxy, which moves them to the network lobby.
     */
    public static void lobbyDecide(MeteusPlugin plugin, com.meteus.game.FFAManager ffa,
                                   com.meteus.combat.CombatTagService combat, com.meteus.lobby.LobbyService lobby) {
        if (!Network.active()) return;
        MeteusCore.get().link().on("lobby.decide", (connection, message) -> {
            java.util.concurrent.CompletableFuture<com.google.gson.JsonObject> reply = new java.util.concurrent.CompletableFuture<>();
            UUID uuid = UUID.fromString(message.body().get("uuid").getAsString());
            Bukkit.getScheduler().runTask(plugin, () -> {
                boolean handled = false;
                Player player = Bukkit.getPlayer(uuid);
                try {
                    if (player != null) {
                        if (ffa.isInFight(player) || (combat != null && combat.isInCombat(player))) {
                            player.sendMessage(com.meteus.util.Text.mini("<red>전투 중에는 로비로 이동할 수 없습니다!</red>"));
                            handled = true;
                        } else {
                            boolean inHub = lobby != null && lobby.lobbySpawn() != null
                                    && lobby.isLobbyWorld(player.getWorld()) && !ffa.isSpectating(player);
                            if (!inHub) {
                                if (ffa.isSpectating(player)) ffa.toggleSpectate(player);
                                if (lobby != null && lobby.lobbySpawn() != null) lobby.teleportToLobby(player);
                                else ffa.returnToHub(player);
                                handled = true;
                            }
                        }
                    }
                } finally {
                    com.google.gson.JsonObject body = new com.google.gson.JsonObject();
                    body.addProperty("handled", handled);
                    reply.complete(body);
                }
            });
            return reply;
        });
    }

    private static NetworkLeaderboards leaderboards;

    public static void uninstall() {
        if (leaderboards != null) leaderboards.stop();
        leaderboards = null;
        PartyService.network = null;
        Network.stop();
    }

    /**
     * The lobby's PvP NPCs send players here with a mode (arrival hint "pvp:<mode>"): the player then
     * lands where that NPC promised, as if they had used the PvP server's own command: FFA is the open
     * world arena (/uhc), a friendly duel the practice hub (/ffa), ranked the ranked menu, party the
     * party battle menu. Players who still have to accept the rules see the rules first.
     */
    @EventHandler(priority = org.bukkit.event.EventPriority.MONITOR)
    public void onJoin(org.bukkit.event.player.PlayerJoinEvent event) {
        Player player = event.getPlayer();
        String hint = MeteusCore.get().link().takeArrivalHint(player).orElse("");
        String command = switch (hint) {
            case "pvp:ffa" -> "uhc";
            case "pvp:unranked" -> "ffa";
            case "pvp:ranked" -> "랭크";
            case "pvp:party" -> "pb";
            default -> null;
        };
        if (command == null) return;
        // After the plugin's own join handling (lobby teleport, hotbar) has run.
        Bukkit.getScheduler().runTaskLater(plugin, () -> {
            if (!player.isOnline()) return;
            var rules = plugin.ruleService();
            if (rules != null && !rules.isAccepted(player)) return;
            // Without a party the party menu comes first (create or join one there).
            if (command.equals("pb") && social.parties().partyOf(player) == null) new PartyMenu(social, player).open(player);
            else player.performCommand(command);
        }, 20L);
    }

    @EventHandler
    public void onChange(NetworkChangeEvent event) {
        Set<UUID> players = event.players();
        switch (event.kind()) {
            case "party" -> parties(players);
            case "friend", "block" -> async(() -> {
                for (UUID uuid : players) social.friends().refresh(uuid);
            }, () -> social.visibility().refreshAll());
            case "rank" -> async(() -> {
                for (UUID uuid : players) ranks.load(uuid);
            }, () -> {
                for (UUID uuid : players) {
                    Player online = Bukkit.getPlayer(uuid);
                    if (online != null) ranks.refresh(online);
                }
            });
            case "mute" -> async(() -> {
                for (UUID uuid : players) mutes.refresh(uuid);
            }, null);
            default -> {
            }
        }
    }

    private void parties(Set<UUID> players) {
        PartyView view = MeteusCore.get().parties();
        Set<UUID> mirrored = new java.util.HashSet<>();
        for (UUID uuid : players) {
            var party = view.of(uuid);
            if (party.isEmpty()) {
                social.parties().unmirror(uuid);
            } else if (mirrored.add(party.get().id())) {
                mirror(party.get());
            }
        }
        // Open party menus show the change right away.
        for (UUID uuid : players) {
            Player online = Bukkit.getPlayer(uuid);
            if (online != null && online.getOpenInventory().getTopInventory().getHolder() instanceof PartyMenu) {
                new PartyMenu(social, online).open(online);
            }
        }
    }

    private void mirror(PartyView.Party party) {
        Map<UUID, String> ordered = new LinkedHashMap<>();
        for (UUID member : party.members()) ordered.put(member, party.name(member));
        social.parties().mirror(party.id(), party.leader(), ordered, party.open());
    }

    private void async(Runnable work, Runnable thenOnMain) {
        Bukkit.getScheduler().runTaskAsynchronously(plugin, () -> {
            try {
                work.run();
            } catch (Throwable t) {
                plugin.getLogger().log(Level.WARNING, "[Meteus] network data refresh failed", t);
            }
            if (thenOnMain != null && plugin.isEnabled()) Bukkit.getScheduler().runTask(plugin, thenOnMain);
        });
    }
}
