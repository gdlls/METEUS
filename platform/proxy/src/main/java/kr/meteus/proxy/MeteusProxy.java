package kr.meteus.proxy;

import com.google.gson.JsonObject;
import com.google.inject.Inject;
import com.velocitypowered.api.command.CommandManager;
import com.velocitypowered.api.command.CommandSource;
import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.event.Subscribe;
import com.velocitypowered.api.event.proxy.ProxyInitializeEvent;
import com.velocitypowered.api.event.proxy.ProxyShutdownEvent;
import com.velocitypowered.api.plugin.annotation.DataDirectory;
import com.velocitypowered.api.proxy.Player;
import com.velocitypowered.api.proxy.ProxyServer;
import java.nio.file.Path;
import java.time.Duration;
import java.time.Instant;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import kr.meteus.common.data.PlayerRepository;
import kr.meteus.common.data.PunishmentRepository;
import kr.meteus.common.data.SocialRepository;
import kr.meteus.common.db.Database;
import kr.meteus.common.db.Migrator;
import kr.meteus.common.link.LinkConnection;
import kr.meteus.common.link.LinkServer;
import kr.meteus.common.text.Durations;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.command.FriendCommands;
import kr.meteus.proxy.command.LobbyCommand;
import kr.meteus.proxy.command.MessageCommands;
import kr.meteus.proxy.command.ModerationCommands;
import kr.meteus.proxy.command.RankCommand;
import kr.meteus.proxy.net.Backends;
import kr.meteus.proxy.net.LinkHandlers;
import kr.meteus.proxy.player.ConnectionListener;
import kr.meteus.proxy.player.Profiles;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.minimessage.tag.resolver.TagResolver;
import org.slf4j.Logger;

/**
 * The METEUS proxy plugin: the one coordinator of the network. It owns routing, friends, private
 * messages, moderation and ranks, and talks to every backend over the loopback control link.
 */
public final class MeteusProxy {
    private final ProxyServer proxy;
    private final Logger logger;
    private final Path dataDirectory;

    private Database database;
    private Messages messages;
    private PlayerRepository players;
    private PunishmentRepository punishments;
    private SocialRepository social;
    private Profiles profiles;
    private Backends backends;
    private LinkServer link;
    private kr.meteus.proxy.party.Parties parties;
    private kr.meteus.proxy.command.PartyCommand partyCommand;
    private kr.meteus.proxy.command.RejoinCommand rejoin;
    private kr.meteus.proxy.command.MessageCommands messageCommands;

    @Inject
    public MeteusProxy(ProxyServer proxy, Logger logger, @DataDirectory Path dataDirectory) {
        this.proxy = proxy;
        this.logger = logger;
        this.dataDirectory = dataDirectory;
    }

    @Subscribe
    public void onInitialize(ProxyInitializeEvent event) throws Exception {
        // The proxy runs from its own folder; meteus.properties sits next to velocity.toml.
        ProxyConfig config = ProxyConfig.load(Path.of("").toAbsolutePath());
        messages = Messages.load(getClass().getClassLoader(), logger::warn, "meteus/lang/ko.properties", "meteus/lang/proxy.properties");
        database = Database.open(config.database(), "meteus-proxy");
        var migrations = Migrator.bundled();
        var applied = database.blocking(c -> Migrator.migrate(c, config.database().schema(), migrations));
        if (!applied.isEmpty()) logger.info("Database migrated: {}", applied);
        players = new PlayerRepository(database);
        punishments = new PunishmentRepository(database);
        social = new SocialRepository(database);
        profiles = new Profiles(players);
        backends = new Backends(proxy, config.lobbySoftCap());
        parties = new kr.meteus.proxy.party.Parties();
        partyCommand = new kr.meteus.proxy.command.PartyCommand(this);
        rejoin = new kr.meteus.proxy.command.RejoinCommand(this);

        LinkHandlers handlers = new LinkHandlers(this);
        link = new LinkServer(config.linkPort(), config.secret(), handlers.handlers(), handlers,
            error -> logger.warn("control link: {}", error.toString()));
        logger.info("Control link listening on 127.0.0.1:{}", config.linkPort());

        proxy.getEventManager().register(this, new ConnectionListener(this, config.hostRoles()));
        CommandManager commands = proxy.getCommandManager();
        register(commands, new LobbyCommand(this), "lobby", "hub", "l", "로비");
        messageCommands = new MessageCommands(this);
        register(commands, messageCommands.msg(), "msg", "w", "tell", "whisper", "m", "귓");
        register(commands, messageCommands.reply(), "r", "reply", "답장");
        FriendCommands friendCommands = new FriendCommands(this);
        register(commands, friendCommands.friend(), "friend", "f", "친구");
        register(commands, friendCommands.block(), "block", "차단");
        register(commands, friendCommands.unblock(), "unblock", "차단해제");
        ModerationCommands moderation = new ModerationCommands(this);
        register(commands, moderation.ban(), "ban");
        register(commands, moderation.unban(), "unban", "pardon");
        register(commands, moderation.mute(), "mute");
        register(commands, moderation.unmute(), "unmute");
        register(commands, moderation.kick(), "kick");
        register(commands, new RankCommand(this), "rank");
        register(commands, new kr.meteus.proxy.command.BackendCommand(this), "backend");
        kr.meteus.proxy.command.ReportCommands reportCommands = new kr.meteus.proxy.command.ReportCommands(this,
            new kr.meteus.common.data.ReportRepository(database));
        register(commands, reportCommands.report(), "report", "신고");
        register(commands, reportCommands.reports(), "reports");
        register(commands, partyCommand.party(), "party", "p", "파티");
        register(commands, rejoin, "rejoin", "리조인");
        register(commands, partyCommand.partyChat(), "pc", "파티채팅");
        // Console only: the proxy's command names (tests/check_commands.py).
        register(commands, new SimpleCommand() {
            @Override
            public void execute(Invocation invocation) {
                invocation.source().sendMessage(Component.text(String.join(" ", commands.getAliases().stream().sorted().toList())));
            }

            @Override
            public boolean hasPermission(Invocation invocation) {
                return invocation.source() instanceof com.velocitypowered.api.proxy.ConsoleCommandSource;
            }
        }, "meteus");

        // The network view only goes out when it changed (someone joined, left or a backend linked);
        // a quiet network refreshes every 10 s so a missed change cannot stay wrong. The frame is
        // encoded once for all backends by LinkServer.broadcast.
        proxy.getScheduler().buildTask(this, new Runnable() {
            private int lastFingerprint = Integer.MIN_VALUE;
            private long lastSent;

            @Override
            public void run() {
                int fingerprint = backends.fingerprint();
                long now = System.currentTimeMillis();
                if (fingerprint == lastFingerprint && now - lastSent < 10_000) return;
                lastFingerprint = fingerprint;
                lastSent = now;
                link.broadcast("network", backends.snapshot());
            }
        }).repeat(1, TimeUnit.SECONDS).schedule();
    }

    private void register(CommandManager manager, SimpleCommand command, String name, String... aliases) {
        manager.register(manager.metaBuilder(name).aliases(aliases).plugin(this).build(), command);
    }

    @Subscribe
    public void onShutdown(ProxyShutdownEvent event) throws Exception {
        if (link != null) link.close();
        if (database != null) database.close();
    }

    // ---- shared helpers ------------------------------------------------------------------------

    public ProxyServer proxy() { return proxy; }

    public Logger logger() { return logger; }

    public Messages messages() { return messages; }

    public PlayerRepository players() { return players; }

    public PunishmentRepository punishments() { return punishments; }

    public SocialRepository social() { return social; }

    public Profiles profiles() { return profiles; }

    public Backends backends() { return backends; }

    public LinkServer link() { return link; }

    public kr.meteus.proxy.party.Parties parties() { return parties; }

    public kr.meteus.proxy.command.PartyCommand partyCommand() { return partyCommand; }

    public kr.meteus.proxy.command.RejoinCommand rejoin() { return rejoin; }

    public kr.meteus.proxy.command.MessageCommands messageCommands() { return messageCommands; }

    /** Asks the player's server to open one of its screens ("party", "friends", ...). */
    public void openScreen(Player player, String screen) {
        player.getCurrentServer().map(s -> link.connection(s.getServerInfo().getName())).ifPresent(connection -> {
            JsonObject body = new JsonObject();
            body.addProperty("uuid", player.getUniqueId().toString());
            body.addProperty("screen", screen);
            connection.send("open", body);
        });
    }

    public Component msg(String key, TagResolver... args) {
        return messages.get(key, args);
    }

    public void send(CommandSource to, String key, TagResolver... args) {
        to.sendMessage(messages.get(key, args));
    }

    /** "3일 4시간" or "영구". */
    public static String remaining(Instant expiresAt) {
        return expiresAt == null ? "영구" : Durations.korean(Duration.between(Instant.now(), expiresAt));
    }

    /** An online player by exact name, else a player who joined before (from the database). */
    public CompletableFuture<Optional<PlayerRepository.NameEntry>> resolve(String name) {
        Optional<Player> online = proxy.getPlayer(name);
        if (online.isPresent()) {
            return CompletableFuture.completedFuture(Optional.of(new PlayerRepository.NameEntry(online.get().getUniqueId(), online.get().getUsername())));
        }
        return players.findByName(name);
    }

    /** Tells every backend that cached state of a player changed (rank, mute, settings...). */
    public void invalidate(String kind, UUID uuid) {
        JsonObject body = new JsonObject();
        body.addProperty("kind", kind);
        body.addProperty("uuid", uuid.toString());
        link.broadcast("invalidate", body);
    }

    public Map<String, LinkConnection> linkConnections() {
        return link.connections();
    }
}
