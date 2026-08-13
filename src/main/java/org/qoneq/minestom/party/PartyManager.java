package org.qoneq.minestom.party;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.event.ClickEvent;
import net.kyori.adventure.text.event.HoverEvent;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;

import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class PartyManager {
    private final Map<UUID, Party> playerParties = new ConcurrentHashMap<>();
    private static final java.time.Duration INVITE_LIFETIME = java.time.Duration.ofSeconds(60);
    private final Map<UUID, PartyInvite> pendingInvites = new ConcurrentHashMap<>();

    public void onDisconnect(Player player) {
        pendingInvites.remove(player.getUuid());
        pendingInvites.entrySet().removeIf(entry ->
                entry.getValue().inviter().equals(player.getUuid()));
        
        Party party = playerParties.get(player.getUuid());
        if (party != null) {
            if (party.isLeader(player.getUuid())) {
                MinecraftServer.getSchedulerManager().buildTask(() -> {
                    Party currentParty = playerParties.get(player.getUuid());
                    if (currentParty != null && currentParty.isLeader(player.getUuid())) {
                        Player onlineLeader = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(player.getUuid());
                        if (onlineLeader == null || !onlineLeader.isOnline()) {
                            disbandParty(currentParty);
                        }
                    }
                }).delay(java.time.Duration.ofMinutes(5)).schedule();
            } else {
                leaveParty(player);
            }
        }
    }
    private final org.qoneq.minestom.manager.PlayerDataManager playerDataManager;

    public PartyManager(org.qoneq.minestom.manager.PlayerDataManager playerDataManager) {
        this.playerDataManager = playerDataManager;
    }

    public Party createParty(Player leader) {
        if (playerParties.containsKey(leader.getUuid()))
            return null;
        
        int maxSize = 4;
        org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(leader.getUuid());
        if (stats != null) {
            // 닉네임 사용 중에는 선택 랭크 기준 파티 제한
            maxSize = org.qoneq.minestom.manager.NickManager.getEffectiveRank(
                    leader.getUuid(), stats.getRank()).getMaxPartyMembers();
        }

        Party party = new Party(leader.getUuid(), maxSize);
        playerParties.put(leader.getUuid(), party);
        leader.sendMessage(Component.text("파티를 생성했습니다. (최대 인원: " + maxSize + "명)", NamedTextColor.GREEN));
        return party;
    }

    public void disbandParty(Party party) {
        for (UUID memberUuid : party.getMembers()) {
            playerParties.remove(memberUuid);
            Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
            if (player != null) {
                player.sendMessage(Component.text("파티가 해체되었습니다.", NamedTextColor.RED));
            }
        }
    }

    public void invitePlayer(Player inviter, Player target) {
        if (inviter.getUuid().equals(target.getUuid())) {
            inviter.sendMessage(Component.text("자기 자신을 초대할 수 없습니다.", NamedTextColor.RED));
            return;
        }
        Party party = playerParties.get(inviter.getUuid());
        if (party == null) {
            party = createParty(inviter);
            if (party == null) return;
        } else if (!party.isLeader(inviter.getUuid())) {
            inviter.sendMessage(Component.text("파티장만 초대할 수 있습니다.", NamedTextColor.RED));
            return;
        }
        if (party.isFull()) {
            inviter.sendMessage(Component.text("파티가 가득 찼습니다.", NamedTextColor.RED));
            return;
        }
        if (playerParties.containsKey(target.getUuid())) {
            inviter.sendMessage(Component.text("이 플레이어는 이미 파티에 속해 있습니다.", NamedTextColor.RED));
            return;
        }

        PartyInvite invite = new PartyInvite(inviter.getUuid(), System.currentTimeMillis() + INVITE_LIFETIME.toMillis());
        pendingInvites.put(target.getUuid(), invite);
        MinecraftServer.getSchedulerManager().buildTask(() ->
                pendingInvites.remove(target.getUuid(), invite))
                .delay(INVITE_LIFETIME).schedule();

        target.sendMessage(Component.text(""));
        target.sendMessage(Component.text("=== 파티 초대 ===", NamedTextColor.LIGHT_PURPLE));
        target.sendMessage(Component.text(inviter.getUsername() + " 님이 파티에 초대했습니다.", NamedTextColor.GRAY));

        Component acceptBtn = Component.text("[수락]", NamedTextColor.GREEN)
                .clickEvent(ClickEvent.runCommand("/party accept"))
                .hoverEvent(HoverEvent.showText(Component.text("클릭하여 수락")));

        Component denyBtn = Component.text("[거절]", NamedTextColor.RED)
                .clickEvent(ClickEvent.runCommand("/party deny"))
                .hoverEvent(HoverEvent.showText(Component.text("클릭하여 거절")));

        target.sendMessage(acceptBtn.append(Component.text("   ")).append(denyBtn));
        inviter.sendMessage(Component.text(target.getUsername() + " 님에게 초대장을 보냈습니다.", NamedTextColor.GREEN));
    }

    public void denyInvite(Player player) {
        PartyInvite invite = pendingInvites.remove(player.getUuid());
        if (invite == null || System.currentTimeMillis() > invite.expiresAt()) {
            player.sendMessage(Component.text("받은 초대가 없습니다.", NamedTextColor.RED));
            return;
        }
        player.sendMessage(Component.text("초대를 거절했습니다.", NamedTextColor.YELLOW));
        Player inviter = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(invite.inviter());
        if (inviter != null) {
            inviter.sendMessage(Component.text(player.getUsername() + " 님이 파티 초대를 거절했습니다.",
                    NamedTextColor.YELLOW));
        }
    }

    public void acceptInvite(Player player) {
        PartyInvite invite = pendingInvites.remove(player.getUuid());
        if (invite == null || System.currentTimeMillis() > invite.expiresAt()) {
            player.sendMessage(Component.text("받은 초대가 없거나 만료되었습니다.", NamedTextColor.RED));
            return;
        }

        Party party = playerParties.get(invite.inviter());
        if (playerParties.containsKey(player.getUuid())) {
            player.sendMessage(Component.text("이미 파티에 속해 있습니다.", NamedTextColor.RED));
            return;
        }
        if (party == null || !party.isLeader(invite.inviter()) || party.isFull()) {
            player.sendMessage(Component.text("파티가 존재하지 않거나 가득 찼습니다.", NamedTextColor.RED));
            return;
        }

        if (!party.addMember(player.getUuid())) {
            player.sendMessage(Component.text("파티가 가득 찼습니다.", NamedTextColor.RED));
            return;
        }
        playerParties.put(player.getUuid(), party);

        for (UUID memberUuid : party.getMembers()) {
            Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
            if (p != null) {
                p.sendMessage(Component.text(player.getUsername() + " 님이 파티에 가입했습니다.", NamedTextColor.GREEN));
            }
        }
    }

    public void leaveParty(Player player) {
        Party party = playerParties.get(player.getUuid());
        if (party == null)
            return;

        if (party.isLeader(player.getUuid())) {
            if (party.getSize() > 1) {
                UUID nextLeader = null;
                for (UUID member : party.getMembers()) {
                    if (!member.equals(player.getUuid())) {
                        nextLeader = member;
                        break;
                    }
                }
                if (nextLeader != null) {
                    party.setLeader(nextLeader);
                    party.removeMember(player.getUuid());
                    playerParties.remove(player.getUuid());
                    String nextLeaderName = "오프라인 플레이어";
                    Player nextLeaderPlayer = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(nextLeader);
                    if (nextLeaderPlayer != null) nextLeaderName = nextLeaderPlayer.getUsername();
                    for (UUID memberUuid : party.getMembers()) {
                        Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
                        if (p != null) {
                            p.sendMessage(Component.text(player.getUsername() + " 님이 파티를 떠났습니다. " + nextLeaderName + " 님이 새 파티장이 되었습니다.", NamedTextColor.YELLOW));
                        }
                    }
                    player.sendMessage(Component.text("파티를 떠났습니다.", NamedTextColor.RED));
                } else {
                    disbandParty(party);
                }
            } else {
                disbandParty(party);
            }
        } else {
            party.removeMember(player.getUuid());
            playerParties.remove(player.getUuid()); // Fix: Remove from map
            for (UUID memberUuid : party.getMembers()) {
                Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
                if (p != null) {
                    p.sendMessage(Component.text(player.getUsername() + " 님이 파티를 떠났습니다.", NamedTextColor.YELLOW));
                }
            }
            player.sendMessage(Component.text("파티를 떠났습니다.", NamedTextColor.RED));
        }
    }

    public void kickPlayer(Player leader, Player target) {
        Party party = playerParties.get(leader.getUuid());
        if (party == null || !party.isLeader(leader.getUuid())) {
            leader.sendMessage(Component.text("파티장만 추방할 수 있습니다.", NamedTextColor.RED));
            return;
        }

        if (!party.isMember(target.getUuid())) {
            leader.sendMessage(Component.text("해당 플레이어는 파티원이 아닙니다.", NamedTextColor.RED));
            return;
        }

        if (leader.equals(target)) {
            leader.sendMessage(Component.text("자기 자신을 추방할 수 없습니다.", NamedTextColor.RED));
            return;
        }

        party.removeMember(target.getUuid());
        playerParties.remove(target.getUuid());

        target.sendMessage(Component.text("파티에서 추방되었습니다.", NamedTextColor.RED));
        for (UUID memberUuid : party.getMembers()) {
            Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
            if (p != null) {
                p.sendMessage(Component.text(target.getUsername() + " 님이 파티에서 추방되었습니다.", NamedTextColor.YELLOW));
            }
        }
    }

    public boolean areInSameParty(UUID u1, UUID u2) {
        Party p1 = playerParties.get(u1);
        Party p2 = playerParties.get(u2);
        return p1 != null && p1 == p2;
    }

    public Party getPlayerParty(UUID uuid) {
        return playerParties.get(uuid);
    }

    private record PartyInvite(UUID inviter, long expiresAt) {
    }

    public void transferLeader(Player leader, Player target) {
        Party party = playerParties.get(leader.getUuid());
        if (party == null || !party.isLeader(leader.getUuid())) {
            leader.sendMessage(Component.text("파티장만 파티장을 위임할 수 있습니다.", NamedTextColor.RED));
            return;
        }

        if (!party.isMember(target.getUuid())) {
            leader.sendMessage(Component.text("해당 플레이어는 파티원이 아닙니다.", NamedTextColor.RED));
            return;
        }

        if (leader.equals(target)) {
            leader.sendMessage(Component.text("자기 자신에게 위임할 수 없습니다.", NamedTextColor.RED));
            return;
        }

        party.setLeader(target.getUuid());
        
        for (UUID memberUuid : party.getMembers()) {
            Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
            if (p != null) {
                p.sendMessage(Component.text("파티장이 " + target.getUsername() + " 님으로 변경되었습니다.", NamedTextColor.GREEN));
            }
        }
    }

    public void setPartyPublic(Player leader) {
        Party party = playerParties.get(leader.getUuid());
        if (party == null || !party.isLeader(leader.getUuid())) {
            leader.sendMessage(Component.text("파티장만 파티 공개 여부를 변경할 수 있습니다.", NamedTextColor.RED));
            return;
        }

        party.setPublic(!party.isPublic());
        String status = party.isPublic() ? "공개" : "비공개";
        
        for (UUID memberUuid : party.getMembers()) {
            Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
            if (p != null) {
                p.sendMessage(Component.text("파티가 " + status + " 모드로 변경되었습니다.", NamedTextColor.YELLOW));
            }
        }
    }

    public void joinPublicParty(Player player, Player targetLeader) {
        if (playerParties.containsKey(player.getUuid())) {
            player.sendMessage(Component.text("이미 파티에 속해 있습니다.", NamedTextColor.RED));
            return;
        }

        Party party = playerParties.get(targetLeader.getUuid());
        if (party == null) {
            player.sendMessage(Component.text("존재하지 않는 파티입니다.", NamedTextColor.RED));
            return;
        }

        if (!party.isPublic()) {
            player.sendMessage(Component.text("공개 파티가 아닙니다. 초대가 필요합니다.", NamedTextColor.RED));
            return;
        }

        if (party.isFull()) {
            player.sendMessage(Component.text("파티가 가득 찼습니다.", NamedTextColor.RED));
            return;
        }

        if (!party.addMember(player.getUuid())) {
            player.sendMessage(Component.text("파티가 가득 찼습니다.", NamedTextColor.RED));
            return;
        }
        playerParties.put(player.getUuid(), party);

        for (UUID memberUuid : party.getMembers()) {
            Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
            if (p != null) {
                p.sendMessage(Component.text(player.getUsername() + " 님이 공개 파티에 참가했습니다.", NamedTextColor.GREEN));
            }
        }
    }
}
