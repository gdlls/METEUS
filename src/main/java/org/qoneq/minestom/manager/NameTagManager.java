package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.scoreboard.Team;
import net.minestom.server.scoreboard.TeamManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class NameTagManager {
    private final PlayerDataManager playerDataManager;
    private final org.qoneq.minestom.guild.GuildManager guildManager;
    private org.qoneq.minestom.game.GameManager gameManager;
    private final Map<UUID, NameTagState> cachedStates = new ConcurrentHashMap<>();

    public NameTagManager(PlayerDataManager playerDataManager, org.qoneq.minestom.guild.GuildManager guildManager) {
        this.playerDataManager = playerDataManager;
        this.guildManager = guildManager;
    }

    public void setGameManager(org.qoneq.minestom.game.GameManager gameManager) {
        this.gameManager = gameManager;
    }

    /**
     * 플레이어의 네임태그 정보를 업데이트합니다.
     */
    public void updateNameTag(Player player) {
        updateNameTag(player, false);
    }

    private void updateNameTag(Player player, boolean forcePacket) {
        if (player == null || !player.isOnline()) return;

        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        org.qoneq.minestom.guild.Guild guild = guildManager.getPlayerGuild(player.getUuid());
        // 닉네임 사용 중에는 선택 랭크의 프리픽스만 표시
        Rank rank = NickManager.getEffectiveRank(player.getUuid(), stats.getRank());
        String username = player.getUsername();

        TeamManager teamManager = MinecraftServer.getTeamManager();
        
        // 1. 팀 이름 생성 (마인크래프트 16자 제한 준수)
        // username 기반 → uuid hash 기반. 충돌 불가 + 16자 이내.
        // 64bit XOR → 16 hex char → "T" + 15 hex = 16자.
        String teamName = "T" + Long.toHexString(
                player.getUuid().getMostSignificantBits()
                        ^ player.getUuid().getLeastSignificantBits());

        Team team = teamManager.getTeam(teamName);
        if (team == null) {
            team = teamManager.createTeam(teamName);
        }

        String ffaKit = "";
        if (player.getInstance() != null) {
            Boolean isFfa = player.getInstance().getTag(net.minestom.server.tag.Tag.Boolean("ffa"));
            if (Boolean.TRUE.equals(isFfa)) {
                String kitName = player.getInstance().getTag(net.minestom.server.tag.Tag.String("kit"));
                if (kitName != null) {
                    ffaKit = kitName;
                }
            }
        }
        
        // 3. 팀 생성 적용
        NamedTextColor nameColor = (rank == Rank.DEFAULT) ? NamedTextColor.GRAY : NamedTextColor.WHITE;
        NameTagState newState = new NameTagState(
                teamName,
                username,
                rank.name(),
                stats.getTier().name(),
                stats.isShowTier(),
                stats.isShowGuild(),
                guild != null ? guild.getName() : "",
                guild != null ? guild.getColor().toString() : "",
                nameColor.toString(),
                ffaKit);
        NameTagState previousState = cachedStates.get(player.getUuid());

        if (previousState != null
                && !previousState.memberName().equals(username)) {
            Team oldTeam = teamManager.getTeam(previousState.teamName());
            if (oldTeam != null) {
                oldTeam.removeMember(previousState.memberName());
                if (!previousState.teamName().equals(teamName)
                        && oldTeam.getMembers().isEmpty()) {
                    teamManager.deleteTeam(oldTeam);
                }
            }
        }
        
        boolean membershipChanged = !team.getMembers().contains(username);
        boolean teamChanged = player.getTeam() != team;
        boolean contentChanged = !newState.equals(previousState);
        boolean changed = forcePacket || membershipChanged || teamChanged || contentChanged;

        // 4. 멤버십 및 플레이어 팀 설정
        if (membershipChanged) {
            team.addMember(username);
        }
        
        if (teamChanged) {
            player.setTeam(team);
        }

        if (changed) {
            // Deferred creation of Component objects to save memory allocations when state hasn't changed.
            Component prefix = Component.text("");
            if (rank != Rank.DEFAULT) {
                // MASTER+ 전용 랭크 색상 설정 시 그 색상으로 표시
                prefix = prefix.append(org.qoneq.minestom.manager.RankManager.getRankPrefix(
                                player.getUuid(), rank))
                               .append(Component.text(" "));
            }
            
            if (stats.isShowTier()) {
                prefix = prefix.append(stats.getTier().getPrefixComponent())
                               .append(Component.text(" "));
            }

            Component suffix = Component.empty();
            if (stats.isShowGuild() && guild != null) {
                suffix = Component.text(" [" + guild.getName() + "]", NamedTextColor.GRAY);
            }
            if (!ffaKit.isEmpty()) {
                suffix = suffix.append(Component.text(" [" + ffaKit + "]", NamedTextColor.AQUA));
            }

            // 1.19.3+ 클라이언트는 머리 위 네임태그에 displayName 을 표시하므로,
            // 팀 prefix/suffix 에 같은 장식을 또 넣으면 랭크가 두 번 보인다.
            // 장식은 displayName 하나로만 처리하고, 팀은 색상/충돌/가시성 용도만 사용한다.
            team.setTeamColor(nameColor);
            team.setNameTagVisibility(net.minestom.server.network.packet.server.play.TeamsPacket.NameTagVisibility.ALWAYS);
            team.setCollisionRule(net.minestom.server.network.packet.server.play.TeamsPacket.CollisionRule.NEVER);
            
            // Only send update packet if forcePacket is true or content actually changed
            if (forcePacket || contentChanged) {
                team.sendUpdatePacket();
            }
            
            cachedStates.put(player.getUuid(), newState);

            // 6. Tab 리스트 + 머리 위 네임태그 동기화 (Prefix + Name + Suffix)
            Component displayName = prefix.append(Component.text(username, nameColor)).append(suffix);
            player.setDisplayName(displayName);
        }
    }

    public void initPlayerNameTags(Player player) {
        // 본인 정보만 업데이트. 타인 정보는 미니스톰이 접속 시 자동으로 전송함.
        updateNameTag(player, true);
    }

    public void removeSelfNameTag(Player player) {
        NameTagState state = cachedStates.remove(player.getUuid());
        if (state == null) return;
        TeamManager teamManager = MinecraftServer.getTeamManager();
        Team team = teamManager.getTeam(state.teamName());
        if (team == null) return;
        team.removeMember(state.memberName());
        if (team.getMembers().isEmpty()) teamManager.deleteTeam(team);
    }

    public void updateHealth(Player player) {}

    private record NameTagState(String teamName, String memberName,
                                String rankName, String tierName, boolean showTier,
                                boolean showGuild, String guildName, String guildColor, String nameColor, String ffaKit) {
    }
}
