package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.builder.CommandExecutor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.party.PartyManager;

import org.qoneq.minestom.gui.PartyGUI;

import org.qoneq.minestom.manager.TournamentManager;

public class PartyCommand extends Command {
    public PartyCommand(PartyManager partyManager, PartyBattleManager partyBattleManager, PartyGUI partyGUI, TournamentManager tournamentManager) {
        super("party", "파티", "p");

        setDefaultExecutor((sender, context) -> {
            if (sender instanceof Player player) {
                partyGUI.open(player);
            }
        });

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true)
                .setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);
        var playerNameArg = ArgumentType.Word("playerName").setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);
        var subCommandArg = ArgumentType.Word("sub").from("create", "disband", "invite", "accept", "deny", "leave",
                "kick", "fight", "transfer", "join", "public", "help",
                "해체", "수락", "거절", "나가기", "추방", "참가", "공개", "도움말");
        var kitArg = ArgumentType.Word("kit")
                .from(java.util.Arrays.stream(PVPKit.values()).map(Enum::name).toArray(String[]::new));
        var battleModeArg = ArgumentType.Word("mode").from("relay", "tournament", "릴레이", "토너먼트");
        var nameArg = ArgumentType.String("name").setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);

        // /party create | /party 생성
        CommandExecutor createExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            partyManager.createParty(player);
        };
        addSyntax(createExec, ArgumentType.Literal("create"));
        addSyntax(createExec, ArgumentType.Literal("생성"));

        // /party invite <player> | /party 초대 <player>
        CommandExecutor inviteExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(context.get(playerNameArg));
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            partyManager.invitePlayer(player, target);
        };
        addSyntax(inviteExec, ArgumentType.Literal("invite"), playerNameArg);
        addSyntax(inviteExec, ArgumentType.Literal("초대"), playerNameArg);

        // /party accept/deny/leave/kick/disband/public/help
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            String sub = toSubEnglish(context.get(subCommandArg));
            if (sub.equals("accept")) {
                partyManager.acceptInvite(player);
            } else if (sub.equals("deny")) {
                partyManager.denyInvite(player);
            } else if (sub.equals("leave")) {
                partyManager.leaveParty(player);
            } else if (sub.equals("disband")) {
                org.qoneq.minestom.party.Party party = partyManager.getPlayerParty(player.getUuid());
                if (party != null && party.isLeader(player.getUuid())) {
                    partyManager.disbandParty(party);
                } else {
                    player.sendMessage(Component.text("파티장만 파티를 해체할 수 있습니다.", NamedTextColor.RED));
                }
            } else if (sub.equals("public")) {
                partyManager.setPartyPublic(player);
            } else if (sub.equals("kick")) {
                player.sendMessage(Component.text("사용법: /party kick <플레이어>", NamedTextColor.RED));
            } else if (sub.equals("join")) {
                player.sendMessage(Component.text("사용법: /party join <플레이어>", NamedTextColor.RED));
            } else if (sub.equals("help")) {
                sendHelp(player);
            }
        }, subCommandArg);

        // /party kick <player> | /party 추방 <player>
        CommandExecutor kickExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            partyManager.kickPlayer(player, target);
        };
        addSyntax(kickExec, ArgumentType.Literal("kick"), playerArg);
        addSyntax(kickExec, ArgumentType.Literal("추방"), playerArg);

        // /party transfer <player> | /party 위임 <player>
        CommandExecutor transferExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            partyManager.transferLeader(player, target);
        };
        addSyntax(transferExec, ArgumentType.Literal("transfer"), playerArg);
        addSyntax(transferExec, ArgumentType.Literal("위임"), playerArg);

        // /party join <player> | /party 참가 <player>
        CommandExecutor joinExec = (sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            partyManager.joinPublicParty(player, target);
        };
        addSyntax(joinExec, ArgumentType.Literal("join"), playerArg);
        addSyntax(joinExec, ArgumentType.Literal("참가"), playerArg);

        // /party fight <kit> (Random Split)
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            try {
                PVPKit kit = PVPKit.valueOf(context.get(kitArg).toUpperCase());
                partyBattleManager.startRandomSplit(player, kit);
            } catch (Exception e) {
                player.sendMessage(Component.text("올바르지 않은 킷입니다.", NamedTextColor.RED));
            }
        }, ArgumentType.Literal("fight"), kitArg);
        
        // /party fight <mode> <kit> (relay/tournament)
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            try {
                String modeStr = context.get(battleModeArg);
                PVPKit kit = PVPKit.valueOf(context.get(kitArg).toUpperCase());
                if (modeStr.equalsIgnoreCase("relay") || modeStr.equalsIgnoreCase("릴레이")) {
                    // 릴레이는 랜덤 스플릿의 KOF 버전으로 가정, 혹은 팀전 KOF
                    // 일단 Random Split 기반 KOF
                    org.qoneq.minestom.party.Party party = partyManager.getPlayerParty(player.getUuid());
                    if (party == null || !party.isLeader(player.getUuid())) {
                        player.sendMessage(Component.text("파티장만 게임을 시작할 수 있습니다.", NamedTextColor.RED));
                        return;
                    }
                    java.util.List<Player> members = new java.util.ArrayList<>();
                    for (java.util.UUID uuid : party.getMembers()) {
                        Player p = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
                        if (p != null && p.isOnline() && !partyBattleManager.isInBattle(p)) members.add(p);
                    }
                    if (members.size() < 2) {
                        player.sendMessage(Component.text("참여 인원이 부족합니다.", NamedTextColor.RED));
                        return;
                    }
                    java.util.Collections.shuffle(members);
                    java.util.List<Player> team1 = new java.util.ArrayList<>();
                    java.util.List<Player> team2 = new java.util.ArrayList<>();
                    for (int i = 0; i < members.size(); i++) {
                        if (i % 2 == 0) team1.add(members.get(i));
                        else team2.add(members.get(i));
                    }
                    partyBattleManager.startMultiTeamBattle(java.util.List.of(team1, team2), kit, "릴레이전", PartyBattleManager.BattleMode.RELAY);
                } else if (modeStr.equalsIgnoreCase("tournament") || modeStr.equalsIgnoreCase("토너먼트")) {
                    tournamentManager.startIntraPartyTournament(player, kit);
                }
            } catch (Exception e) {
                player.sendMessage(Component.text("올바르지 않은 킷입니다.", NamedTextColor.RED));
            }
        }, ArgumentType.Literal("fight"), battleModeArg, kitArg);

        // /party fight invite <player> <kit>
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            try {
                PVPKit kit = PVPKit.valueOf(context.get(kitArg).toUpperCase());
                partyBattleManager.sendPartyVsPartyInvite(player, target.getUsername(), kit);
            } catch (Exception e) {
                player.sendMessage(Component.text("올바르지 않은 킷입니다.", NamedTextColor.RED));
            }
        }, ArgumentType.Literal("fight"), ArgumentType.Literal("invite"), playerArg, kitArg);

        // /party fight accept <name>
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            String name = context.get(nameArg);
            partyBattleManager.acceptPartyVsParty(player, name);
        }, ArgumentType.Literal("fight"), ArgumentType.Literal("accept"), nameArg);

        addSyntax((sender, context) -> {
            if (sender instanceof Player player) {
                partyBattleManager.denyPartyVsParty(player);
            }
        }, ArgumentType.Literal("fight"), ArgumentType.Literal("deny"));
    }

    private static String toSubEnglish(String sub) {
        return switch (sub) {
            case "해체" -> "disband";
            case "수락" -> "accept";
            case "거절" -> "deny";
            case "나가기" -> "leave";
            case "추방" -> "kick";
            case "참가" -> "join";
            case "공개" -> "public";
            case "도움말" -> "help";
            default -> sub;
        };
    }

    private void sendHelp(Player player) {
        player.sendMessage(Component.text("=== 파티 도움말 ===", NamedTextColor.LIGHT_PURPLE));
        player.sendMessage(Component.text("/party create - 파티 생성", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party invite <player> - 파티 초대", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party accept/deny - 초대 수락/거절", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party leave - 파티 퇴장", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party kick <player> - 파티원 추방", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party transfer <player> - 파티장 위임", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party fight <kit> - 파티원끼리 난투전", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party fight relay <kit> - 파티원끼리 릴레이전(KOF)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party fight tournament <kit> - 파티 내 토너먼트", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party fight invite <leader> <kit> - 타 파티와 대결", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party fight accept <leader> - 파티 대결 수락", NamedTextColor.YELLOW));
    }
}
