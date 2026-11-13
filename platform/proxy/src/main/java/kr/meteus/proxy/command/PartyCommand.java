package kr.meteus.proxy.command;

import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.proxy.Player;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.UUID;
import kr.meteus.common.data.PlayerSettings;
import kr.meteus.common.text.Messages;
import kr.meteus.proxy.MeteusProxy;
import kr.meteus.proxy.party.Parties;
import kr.meteus.proxy.party.Parties.Result;

/**
 * /party (/p, /파티) and /pc. With no arguments the player's server opens the party Dialog.
 * create [password] · invite · accept · deny · join <leader> [password] · leave · kick · transfer ·
 * disband · public · ff · list · chat.
 */
public final class PartyCommand {
    private static final List<String> SUBCOMMANDS = List.of("create", "invite", "accept", "deny", "join", "leave", "kick", "transfer",
        "disband", "public", "ff", "list", "chat");

    private final MeteusProxy plugin;

    /** Sub-command names with the Korean and short aliases of the PvP server. */
    private static final java.util.Map<String, String> ALIASES = FriendCommands.aliases(
        "create", "생성 만들기 new",
        "invite", "초대 inv",
        "accept", "수락 승낙",
        "deny", "거절 reject",
        "join", "참가 입장",
        "leave", "나가기 탈퇴 quit",
        "kick", "추방 강퇴",
        "transfer", "위임 leader",
        "disband", "해산 해체",
        "public", "공개 open",
        "private", "비공개 close",
        "ff", "팀킬",
        "list", "정보 상태 info 목록",
        "chat", "채팅",
        "menu", "메뉴 gui",
        "battle", "배틀 전투",
        "help", "도움말 ? 명령어");

    public PartyCommand(MeteusProxy plugin) {
        this.plugin = plugin;
    }

    private Parties parties() {
        return plugin.parties();
    }

    public SimpleCommand party() {
        return new SimpleCommand() {
            @Override
            public void execute(Invocation invocation) {
                if (!(invocation.source() instanceof Player player)) {
                    plugin.send(invocation.source(), "common.player-only");
                    return;
                }
                String[] args = invocation.arguments();
                if (args.length == 0) {
                    plugin.openScreen(player, "party");
                    return;
                }
                String arg1 = args.length > 1 ? args[1] : null;
                String sub = ALIASES.getOrDefault(args[0].toLowerCase(Locale.ROOT), "");
                switch (sub) {
                    case "create" -> create(player, arg1);
                    case "invite" -> withName(player, arg1, "/party invite <플레이어>", t -> invite(player, t));
                    case "accept" -> accept(player, arg1);
                    case "deny" -> deny(player, arg1);
                    case "join" -> withName(player, arg1, "/party join <파티장> [비밀번호]", t -> join(player, t, args.length > 2 ? args[2] : null));
                    case "leave" -> leave(player);
                    case "kick" -> withName(player, arg1, "/party kick <플레이어>", t -> result(player, parties().kick(player.getUniqueId(), t), () -> {
                        notifyParty(player.getUniqueId(), "party.kicked-notice", Messages.arg("name", name(t)));
                        plugin.proxy().getPlayer(t).ifPresent(k -> plugin.send(k, "party.kicked"));
                        cleared(List.of(t));
                    }));
                    case "transfer" -> withName(player, arg1, "/party transfer <플레이어>", t -> result(player, parties().transfer(player.getUniqueId(), t),
                        () -> notifyParty(player.getUniqueId(), "party.transferred", Messages.arg("name", name(t)))));
                    case "disband" -> disband(player);
                    case "public", "private" -> {
                        // "public" toggles (as before), "private" closes the party.
                        parties().of(player.getUniqueId()).ifPresentOrElse(p -> {
                            boolean open = sub.equals("public") && !p.open();
                            result(player, parties().setOpen(player.getUniqueId(), open),
                                () -> notifyParty(player.getUniqueId(), open ? "party.now-public" : "party.now-private"));
                        }, () -> plugin.send(player, "party.not-in-party"));
                    }
                    case "ff" -> parties().of(player.getUniqueId()).ifPresentOrElse(p -> result(player,
                        parties().setFriendlyFire(player.getUniqueId(), !p.friendlyFire()),
                        () -> notifyParty(player.getUniqueId(), !p.friendlyFire() ? "party.ff-on" : "party.ff-off")),
                        () -> plugin.send(player, "party.not-in-party"));
                    case "list" -> list(player);
                    case "chat" -> chat(player, Commands.join(args, 1));
                    case "menu" -> plugin.openScreen(player, "party");
                    // Party battles are run by the PvP server: the command goes to the server the player is on.
                    case "battle" -> player.spoofChatInput("/pb" + (args.length > 1 ? " " + Commands.join(args, 1) : ""));
                    case "help" -> plugin.send(player, "party.help");
                    default -> {
                        // "/party Name" invites that player, as on the PvP server.
                        if (args.length == 1 && args[0].length() >= 3) withName(player, args[0], "/party invite <플레이어>", t -> invite(player, t));
                        else plugin.send(player, "party.help");
                    }
                }
            }

            @Override
            public List<String> suggest(Invocation invocation) {
                String[] args = invocation.arguments();
                if (args.length <= 1) {
                    String prefix = args.length == 0 ? "" : args[0].toLowerCase(Locale.ROOT);
                    return SUBCOMMANDS.stream().filter(s -> s.startsWith(prefix)).toList();
                }
                return args.length == 2 ? Commands.onlineNames(plugin.proxy(), args[1]) : List.of();
            }
        };
    }

    public SimpleCommand partyChat() {
        return invocation -> {
            if (invocation.source() instanceof Player player) chat(player, Commands.join(invocation.arguments(), 0));
        };
    }

    // ---- actions ---------------------------------------------------------------------------------------

    private void create(Player player, String password) {
        if (parties().of(player.getUniqueId()).isPresent()) {
            plugin.send(player, "party.already");
            return;
        }
        var party = parties().create(player.getUniqueId(), plugin.profiles().rank(player.getUniqueId()), password);
        plugin.send(player, party.hasPassword() ? "party.created-password" : "party.created", Messages.arg("max", party.maxSize()));
        changed(party);
    }

    private void invite(Player player, UUID target) {
        // An invite creates the party when there is none (as on the PvP server's menu).
        if (parties().of(player.getUniqueId()).isEmpty()) create(player, null);
        Optional<Player> online = plugin.proxy().getPlayer(target);
        if (online.isEmpty()) {
            plugin.send(player, "common.player-offline");
            return;
        }
        PlayerSettings.Audience audience = plugin.profiles().get(target).map(r -> r.settings().audience(PlayerSettings.Key.PARTY_INVITES))
            .orElse(PlayerSettings.Audience.ALL);
        if (audience == PlayerSettings.Audience.NONE) {
            plugin.send(player, "party.invites-off", Messages.arg("name", online.get().getUsername()));
            return;
        }
        if (audience == PlayerSettings.Audience.FRIENDS) {
            plugin.social().areFriends(player.getUniqueId(), target).thenAccept(friends -> {
                if (!friends) {
                    plugin.send(player, "party.invites-friends", Messages.arg("name", online.get().getUsername()));
                    return;
                }
                doInvite(player, target, online.get());
            });
            return;
        }
        doInvite(player, target, online.get());
    }

    private void doInvite(Player player, UUID target, Player onlineTarget) {
        result(player, parties().invite(player.getUniqueId(), target), () -> {
            plugin.send(player, "party.invited", Messages.arg("name", onlineTarget.getUsername()));
            plugin.send(onlineTarget, "party.invite", Messages.arg("name", player.getUsername()),
                Messages.click("accept", "/party accept " + player.getUsername()), Messages.click("deny", "/party deny " + player.getUsername()));
        });
    }

    private void accept(Player player, String inviterName) {
        UUID inviter = inviterName == null ? null : plugin.proxy().getPlayer(inviterName).map(Player::getUniqueId).orElse(null);
        result(player, parties().accept(player.getUniqueId(), inviter), () -> {
            notifyParty(player.getUniqueId(), "party.joined", Messages.arg("name", player.getUsername()));
            parties().of(player.getUniqueId()).ifPresent(this::changed);
        });
    }

    private void deny(Player player, String inviterName) {
        UUID inviter = inviterName == null ? null : plugin.proxy().getPlayer(inviterName).map(Player::getUniqueId).orElse(null);
        result(player, parties().deny(player.getUniqueId(), inviter), () -> {
            plugin.send(player, "party.denied");
            if (inviter != null) plugin.proxy().getPlayer(inviter).ifPresent(i -> plugin.send(i, "party.was-denied", Messages.arg("name", player.getUsername())));
        });
    }

    private void join(Player player, UUID leader, String password) {
        result(player, parties().join(player.getUniqueId(), leader, password), () -> {
            notifyParty(player.getUniqueId(), "party.joined", Messages.arg("name", player.getUsername()));
            parties().of(player.getUniqueId()).ifPresent(this::changed);
        });
    }

    private void leave(Player player) {
        var party = parties().leave(player.getUniqueId());
        if (party == null) {
            plugin.send(player, "party.not-in-party");
            return;
        }
        plugin.send(player, "party.left");
        cleared(List.of(player.getUniqueId()));
        if (party.members().isEmpty()) return;
        notifyParty(party.leader(), "party.member-left", Messages.arg("name", player.getUsername()));
        changed(party);
    }

    /** A disconnecting player leaves their party (the leader role moves on). */
    public void disconnected(Player player) {
        var party = parties().leave(player.getUniqueId());
        cleared(List.of(player.getUniqueId()));
        if (party == null || party.members().isEmpty()) return;
        notifyParty(party.leader(), "party.member-left", Messages.arg("name", player.getUsername()));
        changed(party);
    }

    private void disband(Player player) {
        Optional<Parties.Party> party = parties().of(player.getUniqueId());
        if (party.isEmpty()) {
            plugin.send(player, "party.not-in-party");
            return;
        }
        if (!party.get().leader().equals(player.getUniqueId())) {
            plugin.send(player, "party.not-leader");
            return;
        }
        List<UUID> members = parties().disband(player.getUniqueId());
        for (UUID m : members) plugin.proxy().getPlayer(m).ifPresent(p -> plugin.send(p, "party.disbanded"));
        cleared(members);
    }

    private void list(Player player) {
        parties().of(player.getUniqueId()).ifPresentOrElse(party -> {
            plugin.send(player, "party.list.header", Messages.arg("count", party.members().size()), Messages.arg("max", party.maxSize()));
            for (UUID m : party.members()) {
                boolean online = plugin.proxy().getPlayer(m).isPresent();
                plugin.send(player, m.equals(party.leader()) ? "party.list.leader" : "party.list.member", Messages.arg("name", name(m)),
                    Messages.arg("server", plugin.proxy().getPlayer(m).flatMap(Player::getCurrentServer).map(s -> s.getServerInfo().getName()).orElse(online ? "-" : "오프라인")));
            }
        }, () -> plugin.send(player, "party.not-in-party"));
    }

    private void chat(Player player, String text) {
        if (text.isBlank()) return;
        var mute = plugin.profiles().mute(player.getUniqueId());
        if (mute.isPresent()) {
            plugin.send(player, "muted.chat", Messages.arg("remaining", MeteusProxy.remaining(mute.get().expiresAt())),
                Messages.arg("reason", mute.get().reason()));
            return;
        }
        parties().of(player.getUniqueId()).ifPresentOrElse(
            party -> notifyParty(player.getUniqueId(), "party.chat", Messages.arg("name", player.getUsername()), Messages.arg("message", text)),
            () -> plugin.send(player, "party.not-in-party"));
    }

    // ---- helpers ------------------------------------------------------------------------------------------

    private void withName(Player player, String name, String usage, java.util.function.Consumer<UUID> action) {
        if (name == null) {
            plugin.send(player, "common.usage", Messages.arg("usage", usage));
            return;
        }
        plugin.resolve(name).thenAccept(found -> found.ifPresentOrElse(e -> action.accept(e.uuid()),
            () -> plugin.send(player, "common.player-not-found")));
    }

    private String name(UUID uuid) {
        return plugin.proxy().getPlayer(uuid).map(Player::getUsername)
            .orElseGet(() -> plugin.profiles().get(uuid).map(r -> r.name()).orElse("?"));
    }

    private void result(Player player, Result result, Runnable ok) {
        if (result == Result.OK) {
            ok.run();
            parties().of(player.getUniqueId()).ifPresent(this::changed);
            return;
        }
        plugin.send(player, "party.result." + result.name().toLowerCase(Locale.ROOT));
    }

    private void notifyParty(UUID anyMember, String key, net.kyori.adventure.text.minimessage.tag.resolver.TagResolver... args) {
        parties().of(anyMember).ifPresent(party -> {
            for (UUID m : party.members()) plugin.proxy().getPlayer(m).ifPresent(p -> plugin.send(p, key, args));
        });
    }

    /** Tells every server the party's new state. */
    void changed(Parties.Party party) {
        plugin.link().broadcast("party", party.toJson(this::name));
    }

    private void cleared(List<UUID> players) {
        com.google.gson.JsonObject body = new com.google.gson.JsonObject();
        com.google.gson.JsonArray list = new com.google.gson.JsonArray();
        players.forEach(u -> list.add(u.toString()));
        body.add("players", list);
        plugin.link().broadcast("party.clear", body);
    }
}
