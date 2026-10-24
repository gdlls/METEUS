package kr.meteus.core.ui;

import io.papermc.paper.registry.data.dialog.input.DialogInput;
import java.util.UUID;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.net.PartyView;
import org.bukkit.Bukkit;
import org.bukkit.OfflinePlayer;
import org.bukkit.entity.Player;

/**
 * The party Dialog (screenshots 2 and 6). Without a party: create (optional password) or join a
 * party by its leader's name (and password). In a party: the members, invite, public/private,
 * friendly fire, leave or disband. Every action is a proxy party command.
 */
public final class PartyMenu {
    private final MeteusCore core;

    public PartyMenu(MeteusCore core) {
        this.core = core;
    }

    public void open(Player player) {
        var text = core.text();
        PartyView.Party party = core.parties().of(player.getUniqueId()).orElse(null);
        if (party == null) {
            core.menus().dialog(text.get("party.menu.title"))
                .text(text.get("party.menu.none"))
                .input(DialogInput.text("password", text.get("party.menu.password")).maxLength(16).build())
                .input(DialogInput.text("leader", text.get("party.menu.leader")).maxLength(16).build())
                .columns(2)
                .button(text.get("party.menu.create"), text.get("party.menu.create.tip"), 150, (p, r) ->
                    run(p, "party create " + safe(r.getText("password"))))
                .button(text.get("party.menu.join"), text.get("party.menu.join.tip"), 150, (p, r) -> {
                    String leader = safe(r.getText("leader"));
                    if (leader.isEmpty()) {
                        p.sendMessage(text.get("party.menu.need-leader"));
                        return;
                    }
                    run(p, ("party join " + leader + " " + safe(r.getText("password"))).strip());
                })
                .exit(text.get("party.menu.close"))
                .open(player);
            return;
        }
        boolean leader = party.isLeader(player.getUniqueId());
        StringBuilder members = new StringBuilder();
        for (UUID m : party.members()) {
            OfflinePlayer op = Bukkit.getOfflinePlayer(m);
            String name = party.name(m);
            if ("?".equals(name) && op.getName() != null) name = op.getName();
            members.append(party.isLeader(m) ? "<gold>★ </gold>" : "<gray>• </gray>").append("<white>").append(name).append("</white>\n");
        }
        var dialog = core.menus().dialog(text.get("party.menu.title"))
            .text(text.get("party.menu.members", Messages.arg("count", party.members().size()), Messages.arg("max", party.max()),
                Messages.styled("state", party.open() ? "<green>공개</green>" : "<gray>비공개</gray>"),
                Messages.styled("ff", party.friendlyFire() ? "<red>켜짐</red>" : "<gray>꺼짐</gray>")))
            .text(core.text().parse(members.toString().strip()))
            .columns(2);
        if (leader) {
            dialog.input(DialogInput.text("invite", text.get("party.menu.invite-name")).maxLength(16).build())
                .button(text.get("party.menu.invite"), null, 150, (p, r) -> {
                    String name = safe(r.getText("invite"));
                    if (!name.isEmpty()) run(p, "party invite " + name);
                })
                .button(text.get(party.open() ? "party.menu.make-private" : "party.menu.make-public"), null, 150, (p, r) -> run(p, "party public"))
                .button(text.get("party.menu.ff"), null, 150, (p, r) -> run(p, "party ff"))
                .button(text.get("party.menu.disband"), null, 150, (p, r) -> run(p, "party disband"));
        }
        dialog.button(text.get("party.menu.leave"), null, 150, (p, r) -> run(p, "party leave"))
            .exit(text.get("party.menu.close"))
            .open(player);
    }

    private static String safe(String input) {
        return input == null ? "" : input.strip().replaceAll("[^A-Za-z0-9_가-힣]", "");
    }

    private void run(Player player, String command) {
        core.link().runProxyCommand(player, command);
    }
}
