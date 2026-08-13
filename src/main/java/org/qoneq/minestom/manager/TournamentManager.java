package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.party.Party;
import org.qoneq.minestom.party.PartyManager;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class TournamentManager {
    private final PartyManager partyManager;
    private final PartyBattleManager partyBattleManager;
    private final Map<UUID, Tournament> activeTournaments = new ConcurrentHashMap<>();

    public TournamentManager(PartyManager partyManager, PartyBattleManager partyBattleManager) {
        this.partyManager = partyManager;
        this.partyBattleManager = partyBattleManager;
    }

    public boolean startIntraPartyTournament(Player leader, PVPKit kit) {
        Party party = partyManager.getPlayerParty(leader.getUuid());
        if (party == null || !party.isLeader(leader.getUuid())) {
            leader.sendMessage(Component.text("파티장만 토너먼트를 시작할 수 있습니다.", NamedTextColor.RED));
            return false;
        }

        List<Player> members = new ArrayList<>();
        for (UUID uuid : party.getMembers()) {
            Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (player != null && player.isOnline() && !partyBattleManager.isInBattle(player)) {
                members.add(player);
            }
        }

        if (members.size() < 2) {
            leader.sendMessage(Component.text("참여 가능한 파티원이 최소 2명 필요합니다.", NamedTextColor.RED));
            return false;
        }

        Collections.shuffle(members);
        
        Tournament tournament = new Tournament(party.getLeader(), members, kit);
        activeTournaments.put(party.getLeader(), tournament);
        
        // Broadcast
        for (Player p : members) {
            p.sendMessage(Component.text("파티 내 토너먼트가 시작됩니다!", NamedTextColor.GOLD));
        }
        
        startNextMatch(tournament);
        return true;
    }
    
    private void startNextMatch(Tournament tournament) {
        // 홀수 인원: 현재 브래킷에 혼자 남은 플레이어는 부전승으로 다음 라운드에 자동 진출.
        if (tournament.currentBracket.size() == 1) {
            tournament.nextBracket.add(tournament.currentBracket.get(0));
            tournament.currentBracket.clear();
        }

        if (tournament.currentBracket.isEmpty()) {
            if (tournament.nextBracket.size() == 1) {
                // 마지막으로 남은 한 명이 우승자.
                // (마지막 매치의 승자는 currentBracket이 아니라 nextBracket에 들어간다.)
                Player winner = tournament.nextBracket.get(0);
                for (Player p : tournament.allPlayers) {
                    if (p.isOnline()) {
                        p.sendMessage(Component.text("토너먼트 우승: " + winner.getUsername() + "!", NamedTextColor.GOLD));
                    }
                }
                activeTournaments.remove(tournament.partyLeader);
                return;
            }
            if (tournament.nextBracket.isEmpty()) {
                // 전원 오프라인 등으로 더 진행할 수 없는 경우 — 조용히 정리.
                activeTournaments.remove(tournament.partyLeader);
                return;
            }
            // 다음 라운드로 이동.
            tournament.currentBracket = new ArrayList<>(tournament.nextBracket);
            tournament.nextBracket.clear();
        }
        
        Player p1 = tournament.currentBracket.remove(0);
        Player p2 = tournament.currentBracket.remove(0);
        
        if (!p1.isOnline() && !p2.isOnline()) {
            startNextMatch(tournament);
            return;
        }
        if (!p1.isOnline()) {
            tournament.nextBracket.add(p2);
            startNextMatch(tournament);
            return;
        }
        if (!p2.isOnline()) {
            tournament.nextBracket.add(p1);
            startNextMatch(tournament);
            return;
        }

        for (Player p : tournament.allPlayers) {
            if (p.isOnline()) p.sendMessage(Component.text("다음 매치: " + p1.getUsername() + " VS " + p2.getUsername(), NamedTextColor.YELLOW));
        }
        
        partyBattleManager.startMultiTeamBattle(List.of(List.of(p1), List.of(p2)), tournament.kit, "토너먼트 매치", PartyBattleManager.BattleMode.ALL_OUT);
        
        PartyBattleManager.PartyBattle initialBattle = partyBattleManager.getPlayerBattle(p1);
        if (initialBattle == null) {
            for (Player p : tournament.allPlayers) {
                if (p.isOnline()) p.sendMessage(Component.text("매치 생성에 실패하여 두 플레이어 모두 다음 라운드로 진출합니다.", NamedTextColor.RED));
            }
            tournament.nextBracket.add(p1);
            tournament.nextBracket.add(p2);
            startNextMatch(tournament);
            return;
        }

        // Wait for match to finish
        MinecraftServer.getSchedulerManager().submitTask(new java.util.function.Supplier<net.minestom.server.timer.TaskSchedule>() {
            @Override
            public net.minestom.server.timer.TaskSchedule get() {
                PartyBattleManager.PartyBattle battle = partyBattleManager.getPlayerBattle(p1);
                if (battle == null) battle = partyBattleManager.getPlayerBattle(p2);
                
                if (battle == null || battle.isTeamEliminated(0) || battle.isTeamEliminated(1)) {
                    // Match ended
                    boolean p1Alive = p1.isOnline() && (battle == null || !battle.isTeamEliminated(0));
                    boolean p2Alive = p2.isOnline() && (battle == null || !battle.isTeamEliminated(1));
                    
                    if (p1Alive) tournament.nextBracket.add(p1);
                    else if (p2Alive) tournament.nextBracket.add(p2);
                    
                    startNextMatch(tournament);
                    return net.minestom.server.timer.TaskSchedule.stop();
                }
                return net.minestom.server.timer.TaskSchedule.seconds(1);
            }
        });
    }

    private static class Tournament {
        UUID partyLeader;
        List<Player> allPlayers;
        List<Player> currentBracket;
        List<Player> nextBracket = new ArrayList<>();
        PVPKit kit;

        public Tournament(UUID partyLeader, List<Player> players, PVPKit kit) {
            this.partyLeader = partyLeader;
            this.allPlayers = players;
            this.currentBracket = new ArrayList<>(players);
            this.kit = kit;
        }
    }
}
