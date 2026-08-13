package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.guild.Guild;
import org.qoneq.minestom.guild.GuildManager;
import org.qoneq.minestom.party.Party;
import org.qoneq.minestom.party.PartyManager;

import java.util.*;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Pattern;

/**
 * Optimized and Secure ChatManager.
 */
public class ChatManager {
    public enum ChatChannel {
        GLOBAL, GUILD, PARTY, FRIEND
    }

    private final GuildManager guildManager;
    private final PlayerDataManager playerDataManager;
    private final PartyManager partyManager;
    private final FriendManager friendManager;
    private final BanManager banManager;
    private final MuteManager muteManager;
    
    private final Map<UUID, ChatChannel> playerChannels = new ConcurrentHashMap<>();
    private final Map<UUID, Long> lastChatTime = new ConcurrentHashMap<>();
    // VIP+ 채팅 색상 (인메모리). 닉네임 사용 중에는 선택 랭크 기준으로 적용된다.
    private final Map<UUID, NamedTextColor> chatColors = new ConcurrentHashMap<>();
    
    private static final long CHAT_COOLDOWN_MS = 5000L;
    private static final int MAX_MESSAGE_LENGTH = 100;
    
    // High-performance pre-compiled regex pattern for banned words
    private final Pattern bannedPattern;

    public void onDisconnect(Player player) {
        UUID uuid = player.getUuid();
        playerChannels.remove(uuid);
        lastChatTime.remove(uuid);
        chatColors.remove(uuid);
    }

    /**
     * 채팅 색상 설정/해제 (VIP 이상). 닉네임 사용 중에는 선택 랭크가 VIP 미만이면
     * 혜택이 적용되지 않으므로 거부한다. color == null 이면 해제.
     */
    public boolean setChatColor(Player player, NamedTextColor color) {
        org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(player.getUuid());
        boolean allowed = stats != null
                && NickManager.getEffectiveRank(player.getUuid(), stats.getRank())
                        .isAtLeast(org.qoneq.minestom.rank.Rank.VIP);
        if (!allowed) {
            return false;
        }
        if (color == null) {
            chatColors.remove(player.getUuid());
        } else {
            chatColors.put(player.getUuid(), color);
        }
        return true;
    }


    public ChatManager(GuildManager guildManager, PlayerDataManager playerDataManager, PartyManager partyManager,
            FriendManager friendManager, BanManager banManager, MuteManager muteManager) {
        this.guildManager = guildManager;
        this.playerDataManager = playerDataManager;
        this.partyManager = partyManager;
        this.friendManager = friendManager;
        this.banManager = banManager;
        this.muteManager = muteManager;

        List<String> rawBanned = Arrays.asList(
            "ㅅㅂ", "시발", "씨발", "병신", "ㅂㅅ", "애미", "느금마", "니애미", "ㄴㄱㅁ", "느금 ㅄ",
            "지랄", "ㅈㄹ", "개새끼", "ㄱㅅㄲ", "장애", "좆", "ㅈㄴ", "존나", "버러지", "앰창", "엠창",
            "fuck", "shit", "bitch", "asshole", "ez", "cunt", "retard",
            "stfu", "nigger", "faggot", "suck my");
        // "ㅇㅁ" 자체(예: "엄마")는 일상적으로 쓰일 수 있으므로 단독으론 차단하지 않는다.
        // 다만 "ㅇㅁ없네"(애미없네), "ㅇㅁ뒤졌네"(애미뒤졌네)처럼 뒤에 욕설 어미가 붙은
        // 비속어 축약형만 차단한다.
        String omInsultPattern = "ㅇㅁ(?:없|뒤[졌짐져]|죽[었어은]|디[졌짐져])";
        
        // Escape and join for regex.
        // 짧은 영문 단어(예: "ez")는 부분일치로 인해 freeze/squeeze/breeze 같은
        // 무고한 단어가 자동 7일 제재당하지 않도록 단어 경계(\\b)로만 매칭한다.
        // (한글 금지어는 단어 경계가 의미 없으므로 기존처럼 부분일치 유지)
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < rawBanned.size(); i++) {
            String word = rawBanned.get(i);
            boolean shortAscii = word.length() <= 3 && word.chars().allMatch(c -> c < 128);
            if (shortAscii) {
                sb.append("\\b").append(Pattern.quote(word)).append("\\b");
            } else {
                sb.append(Pattern.quote(word));
            }
            sb.append("|");
        }
        sb.append(omInsultPattern);
        this.bannedPattern = Pattern.compile(sb.toString(), Pattern.CASE_INSENSITIVE);
    }

    public void setChannel(Player player, ChatChannel channel) {
        playerChannels.put(player.getUuid(), channel);
        player.sendMessage(Component.text("채팅 채널이 " + channel.name() + " (으)로 변경되었습니다.", NamedTextColor.GREEN));
    }

    public void handleChat(Player player, String message) {
        if (message == null || message.isBlank()) return;

        if (muteManager.isMuted(player.getUuid())) {
            MuteManager.MuteInfo info = muteManager.getMuteInfo(player.getUuid());
            player.sendMessage(Component.text("§c현재 채팅 금지 상태입니다. §7(남은 시간: " + muteManager.formatTimeLeft(info.getExpiry()) + ")"));
            player.sendMessage(Component.text("§c사유: §f" + info.getReason()));
            return;
        }
        
        if (message.length() > MAX_MESSAGE_LENGTH) {
            player.sendMessage(Component.text("메시지가 너무 깁니다. (최대 " + MAX_MESSAGE_LENGTH + "자)", NamedTextColor.RED));
            return;
        }

        long now = System.currentTimeMillis();
        long last = lastChatTime.getOrDefault(player.getUuid(), 0L);
        
        // Skip cooldown for VIP or higher (닉네임 사용 중에는 선택 랭크 기준)
        org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(player.getUuid());
        boolean skipCooldown = stats != null
                && NickManager.getEffectiveRank(player.getUuid(), stats.getRank())
                        .isAtLeast(org.qoneq.minestom.rank.Rank.VIP);

        if (!skipCooldown && now - last < CHAT_COOLDOWN_MS) {
            long remaining = CHAT_COOLDOWN_MS - (now - last);
            double seconds = remaining / 1000.0;
            player.sendMessage(Component.text(
                    "§c채팅이 너무 빠릅니다! §7(남은 시간: " + String.format(java.util.Locale.ROOT, "%.1f", seconds) + "초)", NamedTextColor.RED));
            player.sendMessage(Component.text("§e§lTIP: §fVIP 등급 이상은 채팅 쿨타임이 없습니다."));
            return;
        }
        lastChatTime.put(player.getUuid(), now);

        // O(N) performance check via single regex pass
        var matcher = bannedPattern.matcher(message);
        if (matcher.find()) {
            handleToxicBehavior(player, matcher.group());
            return;
        }

        String guildChatMode = guildManager.getChatMode(player.getUuid());
        if ("CLAN".equals(guildChatMode)) {
            sendGuildChat(player, message);
            return;
        } else if ("ALLY".equals(guildChatMode)) {
            sendAllyChat(player, message);
            return;
        }

        ChatChannel channel = playerChannels.getOrDefault(player.getUuid(), ChatChannel.GLOBAL);
        switch (channel) {
            case GUILD:
                sendGuildChat(player, message);
                break;
            case PARTY:
                sendPartyChat(player, message);
                break;
            case FRIEND:
                sendFriendChat(player, message);
                break;
            case GLOBAL:
            default:
                sendGlobalChat(player, message);
                break;
        }
    }

    private void handleToxicBehavior(Player player, String trigger) {
        player.sendMessage(Component.text("§c부적절한 언어 사용이 감지되어 서버에서 차단되었습니다.", NamedTextColor.RED));
        
        // Secure programmatic ban (Prevents command injection)
        long duration = 7L * 24 * 60 * 60 * 1000; // 7 days
        long expiry = System.currentTimeMillis() + duration;
        String reason = "부적절한 언어 사용 (자동 제재: " + trigger + ")";
        
        banManager.ban(player.getUuid(), expiry, reason);
        player.kick(banManager.formatBanMessage(reason, new Date(expiry)));
    }

    private void sendGlobalChat(Player player, String message) {
        org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(player.getUuid());
        org.qoneq.minestom.guild.Guild guild = guildManager.getPlayerGuild(player.getUuid());
        // 닉네임 사용 중에는 선택 랭크의 프리픽스만 표시
        org.qoneq.minestom.rank.Rank rank = NickManager.getEffectiveRank(player.getUuid(), stats.getRank());

        Component format = Component.empty();

        if (rank.isAtLeast(org.qoneq.minestom.rank.Rank.VIP)) {
            format = format.append(rank.getPrefixComponent())
                    .append(Component.space())
                    .append(Component.text(player.getUsername(), NamedTextColor.WHITE))
                    .append(Component.text(": ", NamedTextColor.WHITE));
        } else {
            format = format.append(Component.text(player.getUsername(), NamedTextColor.GRAY))
                    .append(Component.text(": ", NamedTextColor.WHITE));
        }

        // VIP+ 채팅 색상 (닉네임 사용 중에는 선택 랭크가 VIP 미만이면 미적용)
        NamedTextColor chatColor = chatColors.get(player.getUuid());
        if (chatColor != null && rank.isAtLeast(org.qoneq.minestom.rank.Rank.VIP)) {
            format = format.append(Component.text(message, chatColor));
        } else {
            format = format.append(Component.text(message, NamedTextColor.WHITE));
        }

        Component finalFormat = format;
        MinecraftServer.getConnectionManager().getOnlinePlayers().forEach(p -> {
            p.sendMessage(finalFormat);
        });
    }

    public void sendGuildChat(Player player, String message) {
        Guild guild = guildManager.getPlayerGuild(player.getUuid());
        if (guild == null) {
            player.sendMessage(Component.text("가입된 길드가 없습니다. 글로벌 채널로 전환합니다.", NamedTextColor.RED));
            setChannel(player, ChatChannel.GLOBAL);
            return;
        }

        Component format = Component.text("[길드] ", NamedTextColor.GOLD)
                .append(Component.text(player.getUsername() + ": ", NamedTextColor.WHITE))
                .append(Component.text(message, NamedTextColor.WHITE));

        for (var memberUuid : guild.getMembers()) {
            Player member = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
            if (member != null) member.sendMessage(format);
        }
    }

    public void sendAllyChat(Player player, String message) {
        Guild guild = guildManager.getPlayerGuild(player.getUuid());
        if (guild == null) {
            player.sendMessage(Component.text("가입된 길드가 없습니다. 글로벌 채널로 전환합니다.", NamedTextColor.RED));
            guildManager.setChatMode(player.getUuid(), null);
            return;
        }

        Component format = Component.text("[동맹] ", NamedTextColor.LIGHT_PURPLE)
                .append(Component.text(player.getUsername() + ": ", NamedTextColor.WHITE))
                .append(Component.text(message, NamedTextColor.WHITE));

        guildManager.broadcastToAllies(guild.getName(), format);
        // Ensure player also sees it if they aren't strictly broadcasted to by allies (though broadcastToAllies includes own guild)
    }

    public void sendPartyChat(Player player, String message) {
        Party party = partyManager.getPlayerParty(player.getUuid());
        if (party == null) {
            player.sendMessage(Component.text("참여 중인 파티가 없습니다. 글로벌 채널로 전환합니다.", NamedTextColor.RED));
            setChannel(player, ChatChannel.GLOBAL);
            return;
        }

        Component format = Component.text("[파티] ", NamedTextColor.AQUA)
                .append(Component.text(player.getUsername() + ": ", NamedTextColor.WHITE))
                .append(Component.text(message, NamedTextColor.WHITE));

        for (var memberUuid : party.getMembers()) {
            Player member = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUuid);
            if (member != null) member.sendMessage(format);
        }
    }

    public void sendFriendChat(Player player, String message) {
        Set<UUID> friends = friendManager.getFriends(player.getUuid());
        Component format = Component.text("[친구] ", NamedTextColor.GREEN)
                .append(Component.text(player.getUsername() + ": ", NamedTextColor.WHITE))
                .append(Component.text(message, NamedTextColor.WHITE));

        player.sendMessage(format);
        for (UUID friendUuid : friends) {
            Player friend = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(friendUuid);
            if (friend != null) friend.sendMessage(format);
        }
    }
}
