package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import net.minestom.server.utils.entity.EntityFinder;
import org.qoneq.minestom.manager.BanManager;
import org.qoneq.minestom.manager.EconomyManager;
import org.qoneq.minestom.manager.MotdManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.manager.RankManager;
import org.qoneq.minestom.manager.StealthManager;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.util.MessageUtils;

public class AdminCommand extends Command {
    public AdminCommand(BanManager banManager, PlayerDataManager dataManager, EconomyManager economyManager,
            RankManager rankManager, MotdManager motdManager, StealthManager stealthManager, OpManager opManager,
            org.qoneq.minestom.manager.WorldManager worldManager, org.qoneq.minestom.manager.BoostManager boostManager,
            org.qoneq.minestom.guild.GuildManager guildManager, org.qoneq.minestom.manager.MuteManager muteManager) {
        super("admin", "a");

        setCondition((sender, commandString) -> {
            if (sender instanceof Player p) {
                if (opManager.isOp(p)) return true;
                PlayerStats stats = dataManager.getStats(p.getUuid());
                return stats != null && stats.getRank().isAtLeastModerator();
            }
            return true;
        });

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true);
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
        var rankEnumArg = ArgumentType.Word("rank_name").from(org.qoneq.minestom.rank.Rank.names());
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
            sender.sendMessage(Component.text("§e/a coin/token §7<A> <P> <V>"));
            sender.sendMessage(Component.text("§e/a mute §7<P> <K> <S> §f| §e/a clanstatedit §7<길드> <A> <S> <V>"));
            sender.sendMessage(Component.text("§e/a motd §7<T>       §f| §e/a stealth §f(은신)"));
            sender.sendMessage(Component.text("§e/a boost §f(메뉴)    §f| §e/a map §7<이름>"));
            sender.sendMessage(Component.text("§e/a perf §f(성능)     §f| §e/a axeshield §f(토글)"));
            sender.sendMessage(Component.text("§e/a elo §7<P> <set/add> <KIT> <Score>"));
            sender.sendMessage(Component.text("§8§l━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"));
        });

        // --- Mute / Unmute ---
        addSubcommand(new Command("mute") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastModerator();
                return true;
            });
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

        addSubcommand(new Command("unmute") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastModerator();
                return true;
            });
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                muteManager.unmute(target.getUuid());
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 뮤트를 해제했습니다."));
                target.sendMessage(Component.text("§a관리자에 의해 채팅 금지가 해제되었습니다."));
            }, playerArg);
        }});

        // --- Ban / Unban / TempBan / IPBan ---
        addSubcommand(new Command("ipban") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                String reason = String.join(" ", context.get(reasonArg));
                String ip = target.getPlayerConnection().getRemoteAddress().toString().split("/")[1].split(":")[0];
                banManager.ipBan(ip, -1, reason);
                target.kick(banManager.formatBanMessage(reason + " (IP 차단)", null));
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 IP (" + ip + ")를 영구 차단했습니다."));
            }, playerArg, reasonArg);
        }});

        addSubcommand(new Command("unbanip") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
            addSyntax((sender, context) -> {
                String ip = context.get(playerOfflineArg);
                banManager.unbanIp(ip);
                sender.sendMessage(Component.text("§aIP " + ip + "의 차단을 해제했습니다."));
            }, playerOfflineArg);
        }});

        addSubcommand(new Command("ban") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                String reason = String.join(" ", context.get(reasonArg));
                banManager.ban(target.getUuid(), -1, reason);
                target.kick(banManager.formatBanMessage(reason, null));
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님을 영구 차단했습니다."));
            }, playerArg, reasonArg);
        }});

        addSubcommand(new Command("tempban") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastModerator();
                return true;
            });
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

        addSubcommand(new Command("unban") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
            addSyntax((sender, context) -> {
                String targetName = context.get(playerOfflineArg);
                banManager.unban(targetName);
                sender.sendMessage(Component.text("§a" + targetName + "님의 차단을 해제했습니다."));
            }, playerOfflineArg);
        }});

        // --- Kick ---
        addSubcommand(new Command("kick") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastModerator();
                return true;
            });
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
        addSubcommand(new Command("gm") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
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

        // --- Economy (Coin/Token) ---
        addSubcommand(new Command("coin") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isOwner();
                return true;
            });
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
        addSubcommand(new Command("token") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isOwner();
                return true;
            });
            addSyntax((sender, context) -> {
                String action = context.get(actionArg);
                Player target = context.get(playerArg).findFirstPlayer(sender);
                int amount = context.get(amountArg);
                if (target == null) return;
                if (action.equals("add")) economyManager.addTokens(target, amount);
                else if (action.equals("set")) economyManager.setTokens(target, amount);
                else if (action.equals("remove")) economyManager.removeTokens(target, amount);
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 토큰을 " + action + "했습니다."));
            }, actionArg, playerArg, amountArg);
        }});

        // --- Rank ---
        addSubcommand(new Command("rank") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isOwner();
                return true;
            });
            addSyntax((sender, context) -> {
                Player target = context.get(playerArg).findFirstPlayer(sender);
                if (target == null) return;
                org.qoneq.minestom.rank.Rank rank = org.qoneq.minestom.rank.Rank.valueOf(context.get(rankEnumArg).toUpperCase());
                rankManager.setPlayerRank(target.getUuid(), rank);
                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 랭크를 " + rank.name() + "로 설정했습니다."));
            }, playerArg, rankEnumArg);
        }});

        // --- Stat Edit ---
        addSubcommand(new Command("statedit") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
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
                }
                dataManager.save(target.getUuid());
                sender.sendMessage(Component.text("§a스탯 수정 완료."));
            }, playerArg, statArg, amountArg);
        }});

        // --- ELO Edit ---
        addSubcommand(new Command("elo") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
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
                // 4-1: 어드민 ELO 변경도 scoreboard 즉시 반영
                var sb = org.qoneq.minestom.Main.getScoreboardManager();
                if (sb != null && target.isOnline()) {
                    sb.markDirty(target.getUuid());
                }

                sender.sendMessage(Component.text("§a" + target.getUsername() + "님의 " + kit.name() + " ELO를 " + action + " 완료 (새 점수: " + stats.getKitElo(kit) + ")"));
            }, playerArg, eloActionArg, kitEnumArg, scoreArg);
        }});

        // --- Clan Stat Edit ---
        addSubcommand(new Command("clanstatedit") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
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

        // --- Others ---
        addSubcommand(new Command("motd") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
            addSyntax((sender, context) -> {
                motdManager.setMotd(String.join(" ", context.get(reasonArg)));
                sender.sendMessage(Component.text("§aMOTD 변경 완료."));
            }, reasonArg);
        }});
        addSubcommand(new Command("stealth") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
            setDefaultExecutor((sender, context) -> {
                if (sender instanceof Player p) stealthManager.toggleStealth(p);
            });
        }});
        addSubcommand(new Command("boost") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
            setDefaultExecutor((sender, context) -> {
                if (sender instanceof Player p) boostManager.openBoostMenu(p);
            });
        }});
        addSubcommand(new Command("perf") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
            setDefaultExecutor((sender, context) -> {
                sender.sendMessage(Component.text(org.qoneq.minestom.manager.PerformanceMonitor.getCurrentStats(), NamedTextColor.YELLOW));
            });
        }});
        addSubcommand(new Command("axeshield") {{
            setCondition((sender, commandString) -> {
                if (sender instanceof Player p) return opManager.isOp(p) || dataManager.getStats(p.getUuid()).getRank().isAtLeastAdmin();
                return true;
            });
            addSyntax((sender, context) -> {
                boolean currentState = io.github.togar2.pvp.feature.block.VanillaBlockFeature.isAxeShieldDisableEnabled();
                boolean newState = !currentState;
                io.github.togar2.pvp.feature.block.VanillaBlockFeature.setAxeShieldDisableEnabled(newState);
                sender.sendMessage(Component.text("§a[!] 도끼 방패 격파/스턴 기능이 " + (newState ? "§e[활성화]" : "§c[비활성화]") + "§a 상태로 스왑(변경)되었습니다."));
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

    private net.minestom.server.entity.GameMode parseGameMode(String mode) {
        return switch (mode.toLowerCase()) {
            case "1", "creative" -> net.minestom.server.entity.GameMode.CREATIVE;
            case "2", "adventure" -> net.minestom.server.entity.GameMode.ADVENTURE;
            case "3", "spectator" -> net.minestom.server.entity.GameMode.SPECTATOR;
            default -> net.minestom.server.entity.GameMode.SURVIVAL;
        };
    }
}
