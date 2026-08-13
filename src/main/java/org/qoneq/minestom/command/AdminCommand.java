package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.CommandSender;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.BanManager;
import org.qoneq.minestom.manager.EconomyManager;
import org.qoneq.minestom.manager.MotdManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.manager.RankManager;
import org.qoneq.minestom.manager.StealthManager;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;
import org.qoneq.minestom.util.MessageUtils;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.game.FFAMode;
import net.minestom.server.utils.entity.EntityFinder;
import net.minestom.server.MinecraftServer;

/**
 * 관리자 전용 명령어 단일 진입점 (/admin, /a, /관리자).
 *
 * <p>과거에 별도 최상위 명령어로 등록되어 있던 관리자 명령어 (op, deop, kick, gamemode,
 * stealth, spectate, proxy-rotate-secret 등) 를 모두 이 아래 서브명령어로 통합했다.
 * 콘솔 전용(/stop, cban/give/...)과 플레이어 기능(/where)은 의도적으로 제외한다.</p>
 */
public class AdminCommand extends Command {
    private final OpManager opManager;
    private final PlayerDataManager dataManager;

    public AdminCommand(BanManager banManager, PlayerDataManager dataManager, EconomyManager economyManager,
            RankManager rankManager, MotdManager motdManager, StealthManager stealthManager, OpManager opManager,
            org.qoneq.minestom.guild.GuildManager guildManager,
            org.qoneq.minestom.manager.MuteManager muteManager, GameManager gameManager) {
        super("admin", "a", "관리자");
        this.opManager = opManager;
        this.dataManager = dataManager;

        setCondition((sender, commandString) -> isModerator(sender));

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true)
                .setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);
        var playerOfflineArg = ArgumentType.String("player_name").setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);
        var reasonArg = ArgumentType.StringArray("reason");
        var durationArg = ArgumentType.String("duration").setSuggestionCallback((sender, context, suggestion) -> {
            suggestion.addEntry(new net.minestom.server.command.builder.suggestion.SuggestionEntry("10m"));
            suggestion.addEntry(new net.minestom.server.command.builder.suggestion.SuggestionEntry("1h"));
            suggestion.addEntry(new net.minestom.server.command.builder.suggestion.SuggestionEntry("1d"));
            suggestion.addEntry(new net.minestom.server.command.builder.suggestion.SuggestionEntry("30d"));
        });
        var amountArg = ArgumentType.Integer("amount");
        var actionArg = ArgumentType.Word("action").from("add", "set", "remove");
        var rankEnumArg = ArgumentType.Word("rank_name").from(Rank.names());
        var gmArg = ArgumentType.Word("mode").from("survival", "creative", "adventure", "spectator", "0", "1", "2", "3");
        var statArg = ArgumentType.Word("stat").from("kills", "deaths", "wins", "losses", "killstreak", "winstreak");

        var clanArg = ArgumentType.String("clan_name");
        var clanStatArg = ArgumentType.Word("stat").from("kills", "deaths");
        var clanActionArg = ArgumentType.Word("action").from("add", "set");

        setDefaultExecutor((sender, context) -> {
            sender.sendMessage(Component.text("§8§l━━━━━━ ").append(MessageUtils.getMeteusComponent()).append(Component.text(" 관리자 메뉴 §8§l━━━━━━")));
            sender.sendMessage(Component.text("§e/a ban §7<P> <사유> §f| §e/a tempban §7<P> <기간> <사유>"));
            sender.sendMessage(Component.text("§e/a unban §7<이름>    §f| §e/a ipban §7<P> <사유>"));
            sender.sendMessage(Component.text("§e/a unmute §7<P>     §f| §e/a kick §7<P> [사유]"));
            sender.sendMessage(Component.text("§e/a rank §7<P> <R>   §f| §e/a gm §7<M> [P]"));
            sender.sendMessage(Component.text("§e/a coin §7<A> <P> <V>     §f| §e/a boost §7<on/off> [분]"));
            sender.sendMessage(Component.text("§e/a mute §7<P> <K> <S> §f| §e/a clanstatedit §7<길드> <A> <S> <V>"));
            sender.sendMessage(Component.text("§e/a op/deop §7<P>   §f| §e/a spectate §7<P>"));
            sender.sendMessage(Component.text("§e/a motd §7<T>       §f| §e/a stealth §f(은신)"));
            sender.sendMessage(Component.text("§e/a perf §f(성능)     §f| §e/a axeshield §f(토글)"));
            sender.sendMessage(Component.text("§e/a axeshield §f(토글) §f| §e/a proxysecret §7<16자+>"));
            sender.sendMessage(Component.text("§e/a elo §7<P> <set/add> <KIT> <Score>"));
            sender.sendMessage(Component.text("§e/a ac §f(상태) §7| §e/a ac reset/toggle §7<...>"));
            sender.sendMessage(Component.text("§8§l━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"));
        });

        // --- Mute / Unmute ---
        addSubcommand(new Command("mute", "뮤트") {{
            setCondition((sender, commandString) -> isModerator(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                String duration = context.get(durationArg);
                String reason = String.join(" ", context.get(reasonArg));
                long durationMs = parseDuration(duration);
                if (durationMs < 0) {
                    sender.sendMessage(Component.text("잘못된 기간입니다. 예: 10m, 1h, 1d", NamedTextColor.RED));
                    return;
                }
                long expiry = System.currentTimeMillis() + durationMs;
                muteManager.mute(target.getUuid(), expiry, reason);
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님을 " + duration + " 동안 뮤트했습니다."));
                target.sendMessage(Component.text("§c관리자에 의해 채팅이 금지되었습니다. (기간: " + duration + ", 사유: " + reason + ")"));
            }, playerArg, durationArg, reasonArg);
        }});

        addSubcommand(new Command("unmute", "뮤트해제") {{
            setCondition((sender, commandString) -> isModerator(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                muteManager.unmute(target.getUuid());
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 뮤트를 해제했습니다."));
                target.sendMessage(Component.text("§a관리자에 의해 채팅 금지가 해제되었습니다."));
            }, playerArg);
        }});

        // --- Ban / Unban / TempBan / IPBan ---
        addSubcommand(new Command("ipban", "아이피밴") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                String reason = String.join(" ", context.get(reasonArg));
                String ip = extractIp(target);
                banManager.ipBan(ip, -1, reason);
                target.kick(banManager.formatBanMessage(reason + " (IP 차단)", null));
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 IP (" + ip + ")를 영구 차단했습니다."));
            }, playerArg, reasonArg);
        }});

        addSubcommand(new Command("unbanip", "아이피밴해제") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            addSyntax((sender, context) -> {
                String ip = context.get(playerOfflineArg);
                banManager.unbanIp(ip);
                sender.sendMessage(Component.text("§aIP " + ip + "의 차단을 해제했습니다."));
            }, playerOfflineArg);
        }});

        addSubcommand(new Command("ban", "밴") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                String reason = String.join(" ", context.get(reasonArg));
                banManager.ban(target.getUuid(), -1, reason);
                target.kick(banManager.formatBanMessage(reason, null));
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님을 영구 차단했습니다."));
            }, playerArg, reasonArg);
        }});

        addSubcommand(new Command("tempban", "임시밴") {{
            setCondition((sender, commandString) -> isModerator(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                String duration = context.get(durationArg);
                String reason = String.join(" ", context.get(reasonArg));
                long durationMs = parseDuration(duration);
                if (durationMs < 0) {
                    sender.sendMessage(Component.text("잘못된 기간입니다. 예: 10m, 1h, 1d", NamedTextColor.RED));
                    return;
                }
                long expiry = System.currentTimeMillis() + durationMs;
                java.util.Date expiryDate = new java.util.Date(expiry);
                banManager.ban(target.getUuid(), expiry, reason);
                target.kick(banManager.formatBanMessage(reason, expiryDate));
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님을 " + duration + " 동안 차단했습니다."));
            }, playerArg, durationArg, reasonArg);
        }});

        addSubcommand(new Command("unban", "밴해제") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            addSyntax((sender, context) -> {
                String targetName = context.get(playerOfflineArg);
                banManager.unban(targetName);
                sender.sendMessage(Component.text("§a" + targetName + "님의 차단을 해제했습니다."));
            }, playerOfflineArg);
        }});

        // --- Kick ---
        addSubcommand(new Command("kick", "퇴장") {{
            setCondition((sender, commandString) -> isModerator(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                String reason = String.join(" ", context.get(reasonArg));
                target.kick(Component.text(reason, NamedTextColor.RED));
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님을 퇴장시켰습니다."));
            }, playerArg, reasonArg);
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                target.kick(Component.text("관리자에 의해 퇴장되었습니다.", NamedTextColor.RED));
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님을 퇴장시켰습니다."));
            }, playerArg);
        }});

        // --- GameMode ---
        addSubcommand(new Command("gm", "게임모드") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            addSyntax((sender, context) -> {
                if (!(sender instanceof Player player)) return;
                player.setGameMode(parseGameMode(context.get(gmArg)));
                sender.sendMessage(Component.text("§a게임 모드를 변경했습니다."));
            }, gmArg);
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                target.setGameMode(parseGameMode(context.get(gmArg)));
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 게임 모드를 변경했습니다."));
            }, gmArg, playerArg);
        }});

        // --- Economy (Coin) ---
        addSubcommand(new Command("coin", "코인") {{
            setCondition((sender, commandString) -> isOwner(sender));
            addSyntax((sender, context) -> {
                String action = context.get(actionArg);
                Player target = context.get(playerArg).findFirstPlayer(sender);
                int amount = context.get(amountArg);
                if (target == null) return;
                if (action.equals("add")) economyManager.addCoins(target, amount);
                else if (action.equals("set")) economyManager.setCoins(target, amount);
                else if (action.equals("remove")) economyManager.removeCoins(target, amount);
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 코인을 " + action + "했습니다."));
            }, actionArg, playerArg, amountArg);
        }});

        // --- Rank ---
        addSubcommand(new Command("rank", "랭크") {{
            setCondition((sender, commandString) -> isOwner(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                Rank rank = Rank.valueOf(context.get(rankEnumArg).toUpperCase());
                rankManager.setPlayerRank(target.getUuid(), rank);
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 랭크를 " + rank.name() + "로 설정했습니다."));
            }, playerArg, rankEnumArg);
        }});

        // --- Stat Edit ---
        addSubcommand(new Command("statedit", "스탯수정") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                String stat = context.get(statArg).toLowerCase();
                int val = context.get(amountArg);
                PlayerStats stats = dataManager.getStats(target.getUuid());
                switch (stat) {
                    case "kills" -> stats.setKills(val);
                    case "deaths" -> stats.setDeaths(val);
                    case "wins" -> stats.setTotalWins(val);
                    case "losses" -> stats.setDuelLosses(val);
                    case "killstreak" -> stats.setBestKillstreak(val);
                    case "winstreak" -> stats.setBestWinStreak(val);
                }
                dataManager.save(target.getUuid());
                sender.sendMessage(Component.text("§a스탯 수정 완료."));
            }, playerArg, statArg, amountArg);
        }});

        // --- ELO Edit ---
        addSubcommand(new Command("elo", "엘로") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            var eloActionArg = ArgumentType.Word("action").from("set", "add");
            var kitEnumArg = ArgumentType.Word("kit_name").from(java.util.Arrays.stream(org.qoneq.minestom.kit.PVPKit.values()).map(Enum::name).toArray(String[]::new));
            var scoreArg = ArgumentType.Integer("score");

            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                String action = context.get(eloActionArg);
                String kitStr = context.get(kitEnumArg);
                int score = context.get(scoreArg);

                org.qoneq.minestom.kit.PVPKit kit;
                try {
                    kit = org.qoneq.minestom.kit.PVPKit.valueOf(kitStr.toUpperCase());
                } catch (IllegalArgumentException e) {
                    sender.sendMessage(Component.text("§c올바르지 않은 킷 이름입니다."));
                    return;
                }

                PlayerStats stats = dataManager.getStats(target.getUuid());
                if (stats == null) {
                    sender.sendMessage(Component.text("§c플레이어 스탯을 찾을 수 없습니다."));
                    return;
                }

                int currentElo = stats.getKitElo(kit);
                int newElo = action.equals("set") ? score : currentElo + score;
                stats.setKitElo(kit, newElo);
                dataManager.save(target.getUuid());

                // Update NameTag immediately (Scoreboard is updated automatically via dirty flags)
                if (org.qoneq.minestom.Main.getNameTagManager() != null) {
                    org.qoneq.minestom.Main.getNameTagManager().updateNameTag(target);
                }
                // 어드민 ELO 변경도 scoreboard 즉시 반영
                var sb = org.qoneq.minestom.Main.getScoreboardManager();
                if (sb != null && target.isOnline()) {
                    sb.markDirty(target.getUuid());
                }

                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 " + kit.name() + " ELO를 " + action + " 완료 (새 점수: " + stats.getKitElo(kit) + ")"));
            }, playerArg, eloActionArg, kitEnumArg, scoreArg);
        }});

        // --- Clan Stat Edit ---
        addSubcommand(new Command("clanstatedit", "길드스탯수정") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            addSyntax((sender, context) -> {
                String clanName = context.get(clanArg);
                String action = context.get(clanActionArg);
                String stat = context.get(clanStatArg).toLowerCase();
                int val = context.get(amountArg);

                org.qoneq.minestom.guild.Guild guild = guildManager.getGuild(clanName);
                if (guild == null) {
                    sender.sendMessage(Component.text("§c해당 길드를 찾을 수 없습니다."));
                    return;
                }

                switch (stat) {
                    case "kills" -> {
                        if (action.equals("set")) {
                            guildManager.setGuildKills(clanName, val);
                        } else {
                            guildManager.addGuildKills(clanName, val);
                        }
                    }
                    case "deaths" -> {
                        if (action.equals("set")) {
                            guildManager.setGuildDeaths(clanName, val);
                        } else {
                            guildManager.addGuildDeaths(clanName, val);
                        }
                    }
                }
                sender.sendMessage(Component.text("§a길드 스탯 수정 완료. 현재 킬: " + guild.getKills() + ", 데스: " + guild.getDeaths()));
            }, clanArg, clanActionArg, clanStatArg, amountArg);
        }});

        // --- OP / DeOP ---
        addSubcommand(new Command("op", "오피") {{
            setCondition((sender, commandString) -> isOwner(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) {
                    sender.sendMessage(Component.text("§c해당 플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                    return;
                }
                opManager.addOp(target.getUuid());
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님에게 관리자(OP) 권한을 부여했습니다."));
                target.sendMessage(Component.text("§a당신은 이제 관리자(OP)입니다."));
            }, playerArg);
        }});

        addSubcommand(new Command("deop", "오피박탈") {{
            setCondition((sender, commandString) -> isOwner(sender));
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) {
                    sender.sendMessage(Component.text("§c해당 플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                    return;
                }
                opManager.removeOp(target.getUuid());
                // OP 박탈 후에도 랭크가 있으면 그 랭크의 표시 레벨을 즉시 재적용
                PlayerStats targetStats = dataManager.getStats(target.getUuid());
                if (targetStats != null) {
                    target.setPermissionLevel(targetStats.getRank().getPermissionLevel());
                    target.refreshCommands();
                }
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 관리자(OP) 권한을 박탈했습니다."));
                target.sendMessage(Component.text("§c당신의 관리자(OP) 권한이 박탈되었습니다."));
            }, playerArg);
        }});

        // --- Spectate ---
        addSubcommand(new Command("spectate", "관전") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            setDefaultExecutor((sender, context) -> {
                sender.sendMessage(Component.text("§c사용법: /a spectate <플레이어>"));
            });
            addSyntax((sender, context) -> {
                if (!(sender instanceof Player player)) {
                    sender.sendMessage(Component.text("§c이 명령어는 플레이어만 사용할 수 있습니다."));
                    return;
                }
                Player target = context.get(playerArg).findFirstPlayer(player);
                if (target == null) {
                    player.sendMessage(Component.text("§c해당 플레이어를 찾을 수 없습니다."));
                    return;
                }
                if (player.equals(target)) {
                    player.sendMessage(Component.text("§c자기 자신을 관전할 수 없습니다."));
                    return;
                }
                // stealth player는 관전 불가 (은신 가시성 보호).
                PlayerStats targetStats = dataManager.getStats(target.getUuid());
                if (targetStats != null && targetStats.isStealthed()) {
                    player.sendMessage(Component.text("§c해당 플레이어는 은신 상태로 관전할 수 없습니다.", NamedTextColor.RED));
                    return;
                }
                player.setGameMode(GameMode.SPECTATOR);
                player.setInstance(target.getInstance(), target.getPosition());
                player.sendMessage(Component.text("§a" + target.getUsername() + "님의 플레이를 관전합니다."));
            }, playerArg);
        }});

        // --- Proxy secret rotation ---
        addSubcommand(new Command("proxysecret", "시크릿교체") {{
            setCondition((sender, commandString) -> isOwner(sender));
            setDefaultExecutor((sender, context) -> {
                sender.sendMessage(Component.text("§c사용법: /a proxysecret <newSecret> (16자 이상)", NamedTextColor.RED));
            });
            var secretArg = ArgumentType.String("newSecret");
            addSyntax((sender, context) -> {
                String newSecret = context.get(secretArg);
                if (newSecret == null || newSecret.length() < 16) {
                    sender.sendMessage(Component.text("§c[PROXY] secret은 16자 이상이어야 합니다.", NamedTextColor.RED));
                    return;
                }
                try {
                    org.qoneq.minestom.proxy.ProxyLauncher.stageRotationSecret(
                            java.nio.file.Paths.get("proxy-runtime"), newSecret);
                    sender.sendMessage(Component.text("§a[PROXY] 새 secret staging 완료. Velocity를 재시작하세요.", NamedTextColor.GREEN));
                    sender.sendMessage(Component.text("§7[PROXY] 다운타임 예상: 30-60초", NamedTextColor.GRAY));
                } catch (Exception e) {
                    sender.sendMessage(Component.text("§c[PROXY] " + e.getMessage(), NamedTextColor.RED));
                }
            }, secretArg);
        }});

        // --- Others ---
        addSubcommand(new Command("motd", "모트드") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            addSyntax((sender, context) -> {
                motdManager.setMotd(String.join(" ", context.get(reasonArg)));
                sender.sendMessage(Component.text("§aMOTD 변경 완료."));
            }, reasonArg);
        }});
        addSubcommand(new Command("stealth", "은신") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            setDefaultExecutor((sender, context) -> {
                if (sender instanceof Player p) stealthManager.toggleStealth(p);
            });
        }});
        addSubcommand(new Command("perf", "성능") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            setDefaultExecutor((sender, context) -> {
                sender.sendMessage(Component.text(org.qoneq.minestom.manager.PerformanceMonitor.getCurrentStats(), NamedTextColor.YELLOW));
            });
        }});
        addSubcommand(new Command("axeshield", "도끼방패") {{
            setCondition((sender, commandString) -> isAdmin(sender));
            addSyntax((sender, context) -> {
                boolean currentState = io.github.togar2.pvp.feature.block.VanillaBlockFeature.isAxeShieldDisableEnabled();
                boolean newState = !currentState;
                io.github.togar2.pvp.feature.block.VanillaBlockFeature.setAxeShieldDisableEnabled(newState);
                sender.sendMessage(Component.text("§a[!] 도끼 방패 격파/스턴 기능이 " + (newState ? "§e[활성화]" : "§c[비활성화]") + "§a 상태로 스왑(변경)되었습니다."));
            });
        }});

        // --- Where ---
        addSubcommand(new Command("where", "위치") {{
            setCondition((sender, commandString) -> isModerator(sender));
            setDefaultExecutor((sender, context) -> {
                sender.sendMessage(Component.text("사용법: /a where <플레이어>", NamedTextColor.RED));
            });
            addSyntax((sender, context) -> {
                EntityFinder finder = context.get(playerArg);
                Player target = finder.findFirstPlayer(sender);

                if (target == null) {
                    sender.sendMessage(Component.text("해당 플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                    return;
                }

                var gameMode = gameManager.getPlayerGame(target);
                String kitName = "없음";

                if (gameMode instanceof FFAMode ffa) {
                    org.qoneq.minestom.kit.PVPKit kit = ffa.getKit(target);
                    if (kit != null) {
                        kitName = kit.getDisplayName();
                    }
                }

                sender.sendMessage(Component.text()
                        .append(Component.text(target.getUsername(), NamedTextColor.YELLOW))
                        .append(Component.text(" 님은 현재 ", NamedTextColor.WHITE))
                        .append(Component.text(kitName, NamedTextColor.GREEN))
                        .append(Component.text(" 킷으로 플레이 중입니다.", NamedTextColor.WHITE))
                        .build());

            }, playerArg);
        }});

        // --- Stop ---
        addSubcommand(new Command("stop", "종료") {{
            setCondition((sender, commandString) -> isOwner(sender) || !(sender instanceof Player));
            setDefaultExecutor((sender, context) -> {
                System.out.println("서버가 종료됩니다...");
                if (sender instanceof Player p) {
                    p.sendMessage(Component.text("서버가 종료됩니다...", NamedTextColor.RED));
                }
                MinecraftServer.stopCleanly();
                System.exit(0);
            });
        }});

    }

    public static long parseDuration(String input) {
        if (input == null || input.length() < 2) return -1;
        String normalized = input.toLowerCase(java.util.Locale.ROOT);
        long multiplier = switch (normalized.charAt(normalized.length() - 1)) {
            case 'm' -> 60_000L;
            case 'h' -> 3_600_000L;
            case 'd' -> 86_400_000L;
            default -> -1L;
        };
        if (multiplier < 0) return -1;
        try {
            long amount = Long.parseLong(normalized.substring(0, normalized.length() - 1));
            if (amount <= 0) return -1;
            return Math.multiplyExact(amount, multiplier);
        } catch (NumberFormatException | ArithmeticException ignored) {
            return -1;
        }
    }

    private GameMode parseGameMode(String mode) {
        return switch (mode.toLowerCase()) {
            case "1", "creative" -> GameMode.CREATIVE;
            case "2", "adventure" -> GameMode.ADVENTURE;
            case "3", "spectator" -> GameMode.SPECTATOR;
            default -> GameMode.SURVIVAL;
        };
    }

    // ── fail-closed 권한 헬퍼 (콘솔은 항상 허용) ──
    // 매트릭스 단일 진실의 원천은 OpManager.canModerate/canAdmin/canOwner.

    private boolean isModerator(CommandSender sender) {
        if (!(sender instanceof Player p)) return true;
        return OpManager.canModerate(opManager.isOp(p), rankOf(p));
    }

    private boolean isAdmin(CommandSender sender) {
        if (!(sender instanceof Player p)) return true;
        return OpManager.canAdmin(opManager.isOp(p), rankOf(p));
    }

    private boolean isOwner(CommandSender sender) {
        if (!(sender instanceof Player p)) return true;
        return OpManager.canOwner(opManager.isOp(p), rankOf(p));
    }

    private Rank rankOf(Player p) {
        try {
            PlayerStats stats = dataManager.getStats(p.getUuid());
            return stats != null ? stats.getRank() : null;
        } catch (Exception ignored) {
            return null; // DB 조회 실패 시 fail-closed (권한 거부)
        }
    }

    /**
     * 원격 주소에서 IP만 안전하게 추출. IPv4/IPv6/hostname 형식 모두 처리하며
     * 예외를 던지지 않는다. (기존 split("/")[1].split(":")[0] 은 IPv6에서 잘못된 값을 뽑았음)
     */
    private static String extractIp(Player player) {
        java.net.SocketAddress address = player.getPlayerConnection().getRemoteAddress();
        if (address instanceof java.net.InetSocketAddress inet) {
            java.net.InetAddress inetAddress = inet.getAddress();
            if (inetAddress != null) return inetAddress.getHostAddress();
            return inet.getHostString();
        }
        return address != null ? address.toString() : "unknown";
    }
}
