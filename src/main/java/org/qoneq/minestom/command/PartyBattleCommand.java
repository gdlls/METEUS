package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.PartyBattleManager;

import java.util.Arrays;

public class PartyBattleCommand extends Command {
    public PartyBattleCommand(PartyBattleManager partyBattleManager) {
        super("partybattle", "pb");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            sendHelp(player);
        });

        var subCommandArg = ArgumentType.Word("sub").from("random", "split", "vs", "accept", "deny");
        var kitArg = ArgumentType.Word("kit")
                .from(java.util.Arrays.stream(PVPKit.values()).map(Enum::name).toArray(String[]::new));
        var targetArg = ArgumentType.String("target");
        var membersArg = ArgumentType.String("members");

        // /partybattle random [kit]
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            PVPKit kit = parseKit(context.getRaw("kit"));
            partyBattleManager.startRandomSplit(player, kit);
        }, ArgumentType.Literal("random"));

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            PVPKit kit = parseKit(context.get(kitArg));
            partyBattleManager.startRandomSplit(player, kit);
        }, ArgumentType.Literal("random"), kitArg);

        // /partybattle vs <leader> [kit]
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            String target = context.get(targetArg);
            PVPKit kit = PVPKit.SWORD;
            partyBattleManager.sendPartyVsPartyInvite(player, target, kit);
        }, ArgumentType.Literal("vs"), targetArg);

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            String target = context.get(targetArg);
            PVPKit kit = parseKit(context.get(kitArg));
            partyBattleManager.sendPartyVsPartyInvite(player, target, kit);
        }, ArgumentType.Literal("vs"), targetArg, kitArg);

        // /partybattle accept
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            // Note: accepting requires a name in PartyBattleManager's current
            // implementation,
            // but the Bukkit version might have handled it differently.
            // I'll keep it simple or adjust manager if needed.
            player.sendMessage(Component.text("사용법: /party battle accept <파티장>", NamedTextColor.RED));
        }, ArgumentType.Literal("accept"));

        // /partybattle accept <name>
        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player))
                return;
            String name = context.get(targetArg);
            partyBattleManager.acceptPartyVsParty(player, name);
        }, ArgumentType.Literal("accept"), targetArg);
    }

    private PVPKit parseKit(String name) {
        if (name == null)
            return PVPKit.SWORD;
        try {
            return PVPKit.valueOf(name.toUpperCase());
        } catch (IllegalArgumentException e) {
            return PVPKit.SWORD;
        }
    }

    private void sendHelp(Player player) {
        player.sendMessage(Component.text("§6§l===== 파티 전투 명령어 ====="));
        player.sendMessage(Component.text("§e/partybattle random [킷] §7- 파티원 랜덤 분배 팀전"));
        player.sendMessage(Component.text("§e/partybattle vs <상대파티장> [킷] §7- 파티 vs 파티"));
        player.sendMessage(Component.text("§e/partybattle accept <파티장> §7- 파티전 수락"));
        player.sendMessage(Component.text("§6§l=========================="));
    }
}
