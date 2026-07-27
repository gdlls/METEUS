package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.party.PartyManager;

import org.qoneq.minestom.gui.PartyGUI;

public class PartyCommand extends Command {
    public PartyCommand(PartyManager partyManager, PartyBattleManager partyBattleManager, PartyGUI partyGUI) {
        super("party", "파티", "p");

        setDefaultExecutor((sender, context) -> {
            if (sender instanceof Player player) {
                partyGUI.open(player);
            }
        });

        var playerArg = ArgumentType.Entity("player").onlyPlayers(true).singleEntity(true);
        var playerNameArg = ArgumentType.Word("playerName").setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);
        var subCommandArg = ArgumentType.Word("sub").from("create", "disband", "invite", "accept", "deny", "leave",
                "kick", "battle", "transfer", "join", "public");
        var kitArg = ArgumentType.Word("kit")
                .from(java.util.Arrays.stream(PVPKit.values()).map(Enum::name).toArray(String[]::new));
        var nameArg = ArgumentType.String("name").setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);

        // /party create
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            partyManager.createParty(player);
        }, ArgumentType.Literal("create"));

        // /party invite <player>
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(context.get(playerNameArg));
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            partyManager.invitePlayer(player, target);
        }, ArgumentType.Literal("invite"), playerNameArg);

        // /party accept/deny/leave/kick/disband/public
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            String sub = context.get(subCommandArg);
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
            }
        }, subCommandArg);

        // /party kick <player>
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            partyManager.kickPlayer(player, target);
        }, ArgumentType.Literal("kick"), playerArg);

        // /party transfer <player>
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            partyManager.transferLeader(player, target);
        }, ArgumentType.Literal("transfer"), playerArg);

        // /party join <player>
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            Player target = context.get(playerArg).findFirstPlayer(sender);
            if (target == null) {
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            partyManager.joinPublicParty(player, target);
        }, ArgumentType.Literal("join"), playerArg);

        // /party battle <kit> (Random Split)
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            try {
                PVPKit kit = PVPKit.valueOf(context.get(kitArg).toUpperCase());
                partyBattleManager.startRandomSplit(player, kit);
            } catch (Exception e) {
                player.sendMessage(Component.text("올바르지 않은 킷입니다.", NamedTextColor.RED));
            }
        }, ArgumentType.Literal("battle"), kitArg);

        // /party battle invite <player> <kit>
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
        }, ArgumentType.Literal("battle"), ArgumentType.Literal("invite"), playerArg, kitArg);

        // /party battle accept <name>
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            String name = context.get(nameArg);
            partyBattleManager.acceptPartyVsParty(player, name);
        }, ArgumentType.Literal("battle"), ArgumentType.Literal("accept"), nameArg);

        addSyntax((sender, context) -> {
            if (sender instanceof Player player) {
                partyBattleManager.denyPartyVsParty(player);
            }
        }, ArgumentType.Literal("battle"), ArgumentType.Literal("deny"));
    }

    private void sendHelp(Player player) {
        player.sendMessage(Component.text("=== 파티 도움말 ===", NamedTextColor.LIGHT_PURPLE));
        player.sendMessage(Component.text("/party create - 파티 생성", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party invite <player> - 파티 초대", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party accept/deny - 초대 수락/거절", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party leave - 파티 퇴장", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party kick <player> - 파티원 추방", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party transfer <player> - 파티장 위임", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party battle <kit> - 파티원끼리 팀전", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party battle invite <leader> <kit> - 타 파티와 대결", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party battle accept <leader> - 파티 대결 수락", NamedTextColor.YELLOW));
    }
}
