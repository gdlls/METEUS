package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.api.party.Party;
import java.util.List;
import java.util.Objects;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.net.PartyView;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;

/**
 * METEUS: parties belong to the proxy (/party works everywhere); BedWars only reads them, so a
 * leader joining an arena brings the members who are on this server. Changing a party from inside
 * BedWars is not possible (its own /party command is gone).
 */
public final class MeteusParty implements Party {
    private static PartyView.Party of(Player p) {
        return MeteusCore.get().parties().of(p.getUniqueId()).filter(party -> party.members().size() > 1).orElse(null);
    }

    @Override
    public boolean hasParty(Player p) {
        return of(p) != null;
    }

    @Override
    public int partySize(Player p) {
        PartyView.Party party = of(p);
        return party == null ? 0 : party.members().size();
    }

    @Override
    public boolean isOwner(Player p) {
        PartyView.Party party = of(p);
        return party != null && party.isLeader(p.getUniqueId());
    }

    /** The members on this server. */
    @Override
    public List<Player> getMembers(Player owner) {
        PartyView.Party party = of(owner);
        if (party == null) return List.of();
        return party.members().stream().map(Bukkit::getPlayer).filter(Objects::nonNull).toList();
    }

    @Override
    public void createParty(Player owner, Player... members) {
    }

    @Override
    public void addMember(Player owner, Player member) {
    }

    @Override
    public void removeFromParty(Player member) {
    }

    @Override
    public void disband(Player owner) {
    }

    @Override
    public boolean isMember(Player owner, Player check) {
        PartyView.Party party = of(owner);
        return party != null && party.members().contains(check.getUniqueId());
    }

    @Override
    public void removePlayer(Player owner, Player target) {
    }

    @Override
    public boolean isInternal() {
        return false;
    }
}
