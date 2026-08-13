package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.guild.Guild;
import org.qoneq.minestom.guild.GuildManager;
import org.qoneq.minestom.gui.GuildGUI;
import org.qoneq.minestom.util.PlayerUtils;

public class GuildCommand extends Command {
    public GuildCommand(GuildManager guildManager, GuildGUI guildGUI, org.qoneq.minestom.manager.PlayerDataManager playerDataManager) {
        super("guild", "길드");

        setDefaultExecutor((sender, context) -> {
            if (sender instanceof Player player) {
                guildGUI.open(player);
            }
        });

        var subCommand = ArgumentType.Word("sub").from("help", "accept", "deny", "leave", "delete", "chat", "list", "create", "invite", "transfer", "kick", "promote", "demote", "stats", "ally", "set", "도움말", "수락", "거절", "나가기", "삭제", "채팅", "목록", "생성", "초대", "위임", "추방", "승급", "강등", "전적", "동맹", "설정");
        var nameArg = ArgumentType.Word("name").setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);
        var subSubArg = ArgumentType.Word("subsub").from("rename", "color", "add", "remove", "accept", "deny", "이름변경", "색상", "추가", "제거", "수락", "거절");
        var subSubNameArg = ArgumentType.Word("subsubname").setSuggestionCallback(org.qoneq.minestom.util.PlayerUtils::suggestOnlinePlayers);

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            String sub = toEnglish(context.get(subCommand).toLowerCase());
            Guild guild = guildManager.getPlayerGuild(player.getUuid());

            switch (sub) {
                case "help":
                    sendHelp(player);
                    break;
                case "accept":
                    String invite = guildManager.getInvite(player.getUuid());
                    if (invite == null) {
                        player.sendMessage(Component.text("받은 초대가 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    if (guild != null) {
                        player.sendMessage(Component.text("이미 길드에 가입되어 있습니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.addMember(invite, player.getUuid());
                    guildManager.removeInvite(player.getUuid());
                    player.sendMessage(Component.text(invite + " 길드에 가입했습니다.", NamedTextColor.GREEN));
                    break;
                case "deny":
                    if (guildManager.getInvite(player.getUuid()) != null) {
                        guildManager.removeInvite(player.getUuid());
                        player.sendMessage(Component.text("초대를 거절했습니다.", NamedTextColor.YELLOW));
                    } else {
                        player.sendMessage(Component.text("받은 초대가 없습니다.", NamedTextColor.RED));
                    }
                    break;
                case "leave":
                    if (guild == null) {
                        player.sendMessage(Component.text("가입된 길드가 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    if (guild.isOwner(player.getUuid())) {
                        player.sendMessage(Component.text("길드장은 탈퇴할 수 없습니다. /guild delete 를 사용하세요.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.removeMember(player.getUuid());
                    player.sendMessage(Component.text("길드에서 탈퇴했습니다.", NamedTextColor.GREEN));
                    break;
                case "delete":
                    if (guild == null || !guild.isOwner(player.getUuid())) {
                        player.sendMessage(Component.text("길드장만 길드를 삭제할 수 있습니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.disbandGuild(guild.getName());
                    player.sendMessage(Component.text("길드를 삭제했습니다.", NamedTextColor.GREEN));
                    break;
                case "chat":
                    if (guild == null) {
                        player.sendMessage(Component.text("가입된 길드가 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    String currentChat = guildManager.getChatMode(player.getUuid());
                    if ("CLAN".equals(currentChat)) {
                        guildManager.setChatMode(player.getUuid(), null);
                        player.sendMessage(Component.text("길드 채팅을 비활성화했습니다.", NamedTextColor.YELLOW));
                    } else {
                        guildManager.setChatMode(player.getUuid(), "CLAN");
                        player.sendMessage(Component.text("길드 채팅을 활성화했습니다.", NamedTextColor.GREEN));
                    }
                    break;
                case "list":
                    if (guild == null) {
                        player.sendMessage(Component.text("가입된 길드가 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    player.sendMessage(Component.text("=== " + guild.getName() + " 길드 정보 ===", NamedTextColor.GOLD));
                    player.sendMessage(Component.text("전적: " + guild.getKills() + "킬 " + guild.getDeaths() + "데스", NamedTextColor.WHITE));
                    player.sendMessage(Component.text("길드원 (" + guild.getMembers().size() + "명):", NamedTextColor.YELLOW));
                    for (java.util.UUID u : guild.getMembers()) {
                        Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(u);
                        String role = guild.isOwner(u) ? "[리더] " : (guild.isAdmin(u) ? "[관리자] " : "");
                        String pName = p != null ? p.getUsername() : u.toString().substring(0, 8);
                        player.sendMessage(Component.text("- " + role + pName, NamedTextColor.WHITE));
                    }
                    player.sendMessage(Component.text("동맹 길드: " + String.join(", ", guild.getAllies()), NamedTextColor.AQUA));
                    break;
            }
        }, subCommand);

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            String sub = toEnglish(context.get(subCommand).toLowerCase());
            String name = context.get(nameArg);
            Guild guild = guildManager.getPlayerGuild(player.getUuid());

            switch (sub) {
                case "create":
                    if (name.length() < 3 || name.length() > 12) {
                        player.sendMessage(Component.text("길드 이름은 3~12자 사이여야 합니다.", NamedTextColor.RED));
                        return;
                    }
                    if (!name.matches("^[a-zA-Z0-9_가-힣]+$")) {
                        player.sendMessage(Component.text("특수문자는 사용할 수 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.createGuild(name, player.getUuid());
                    break;
                case "invite":
                    if (guild == null || !guild.isAdmin(player.getUuid())) {
                        player.sendMessage(Component.text("권한이 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    Player target = PlayerUtils.getOnlinePlayerByUsername(name);
                    if (target == null) {
                        player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.invitePlayer(target.getUuid(), guild.getName());
                    player.sendMessage(Component.text(target.getUsername() + "님을 초대했습니다.", NamedTextColor.GREEN));
                    target.sendMessage(Component.text("§a" + guild.getName() + " 길드에서 초대했습니다. ")
                        .append(Component.text("§a§l[수락]")
                            .clickEvent(net.kyori.adventure.text.event.ClickEvent.runCommand("/guild accept"))
                            .hoverEvent(net.kyori.adventure.text.event.HoverEvent.showText(Component.text("§a클릭하여 길드 초대를 수락합니다."))))
                        .append(Component.text(" §7| "))
                        .append(Component.text("§c§l[거절]")
                            .clickEvent(net.kyori.adventure.text.event.ClickEvent.runCommand("/guild deny"))
                            .hoverEvent(net.kyori.adventure.text.event.HoverEvent.showText(Component.text("§c클릭하여 길드 초대를 거절합니다.")))));
                    break;
                case "transfer":
                    if (guild == null || !guild.isOwner(player.getUuid())) {
                        player.sendMessage(Component.text("길드장만 이양할 수 있습니다.", NamedTextColor.RED));
                        return;
                    }
                    Player tPlayer = PlayerUtils.getOnlinePlayerByUsername(name);
                    if (tPlayer == null || !guild.isMember(tPlayer.getUuid())) {
                        player.sendMessage(Component.text("해당 플레이어가 길드에 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.transferLeader(guild.getName(), tPlayer.getUuid());
                    guildManager.broadcastToGuild(guild.getName(), Component.text("길드장이 " + tPlayer.getUsername() + "님으로 변경되었습니다.", NamedTextColor.YELLOW));
                    break;
                case "kick":
                    if (guild == null || !guild.isAdmin(player.getUuid())) {
                        player.sendMessage(Component.text("권한이 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    Player kPlayer = PlayerUtils.getOnlinePlayerByUsername(name);
                    if (kPlayer == null || !guild.isMember(kPlayer.getUuid())) {
                        player.sendMessage(Component.text("해당 플레이어가 길드에 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    if (guild.isOwner(kPlayer.getUuid()) || (guild.isAdmin(kPlayer.getUuid()) && !guild.isOwner(player.getUuid()))) {
                        player.sendMessage(Component.text("해당 플레이어를 추방할 수 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.removeMember(kPlayer.getUuid());
                    guildManager.broadcastToGuild(guild.getName(), Component.text(kPlayer.getUsername() + "님이 길드에서 추방되었습니다.", NamedTextColor.RED));
                    kPlayer.sendMessage(Component.text("길드에서 추방되었습니다.", NamedTextColor.RED));
                    break;
                case "promote":
                    if (guild == null || !guild.isOwner(player.getUuid())) {
                        player.sendMessage(Component.text("권한이 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    Player pPlayer = PlayerUtils.getOnlinePlayerByUsername(name);
                    if (pPlayer == null || !guild.isMember(pPlayer.getUuid())) {
                        player.sendMessage(Component.text("해당 플레이어가 길드에 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.promoteMember(guild.getName(), pPlayer.getUuid());
                    player.sendMessage(Component.text(pPlayer.getUsername() + "님을 관리자로 승급했습니다.", NamedTextColor.GREEN));
                    break;
                case "demote":
                    if (guild == null || !guild.isOwner(player.getUuid())) {
                        player.sendMessage(Component.text("권한이 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    Player dPlayer = PlayerUtils.getOnlinePlayerByUsername(name);
                    if (dPlayer == null || !guild.isMember(dPlayer.getUuid())) {
                        player.sendMessage(Component.text("해당 플레이어가 길드에 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.demoteMember(guild.getName(), dPlayer.getUuid());
                    player.sendMessage(Component.text(dPlayer.getUsername() + "님을 일반 멤버로 강등했습니다.", NamedTextColor.GREEN));
                    break;
                case "stats":
                    Guild targetGuild = guildManager.getGuild(name);
                    if (targetGuild == null) {
                        player.sendMessage(Component.text("존재하지 않는 길드입니다.", NamedTextColor.RED));
                        return;
                    }
                    player.sendMessage(Component.text("=== " + targetGuild.getName() + " 전적 ===", NamedTextColor.GOLD));
                    player.sendMessage(Component.text("킬: " + targetGuild.getKills() + " / 데스: " + targetGuild.getDeaths(), NamedTextColor.WHITE));
                    break;
                case "ally":
                    // Handle '/guild ally chat' | '/guild 동맹 채팅'
                    if (name.equalsIgnoreCase("chat") || name.equalsIgnoreCase("채팅")) {
                        if (guild == null) {
                            player.sendMessage(Component.text("가입된 길드가 없습니다.", NamedTextColor.RED));
                            return;
                        }
                        String currentChat = guildManager.getChatMode(player.getUuid());
                        if ("ALLY".equals(currentChat)) {
                            guildManager.setChatMode(player.getUuid(), null);
                            player.sendMessage(Component.text("동맹 채팅을 비활성화했습니다.", NamedTextColor.YELLOW));
                        } else {
                            guildManager.setChatMode(player.getUuid(), "ALLY");
                            player.sendMessage(Component.text("동맹 채팅을 활성화했습니다.", NamedTextColor.GREEN));
                        }
                    }
                    break;
            }
        }, subCommand, nameArg);

        addSyntax((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            String sub = toEnglish(context.get(subCommand).toLowerCase());
            String subsub = toEnglish(context.get(subSubArg).toLowerCase());
            String arg = context.get(subSubNameArg);
            Guild guild = guildManager.getPlayerGuild(player.getUuid());

            if (sub.equals("set")) {
                if (guild == null || !guild.isOwner(player.getUuid())) {
                    player.sendMessage(Component.text("권한이 없습니다.", NamedTextColor.RED));
                    return;
                }
                if (subsub.equals("rename")) {
                    if (arg.length() < 3 || arg.length() > 12) {
                        player.sendMessage(Component.text("길드 이름은 3~12자 사이여야 합니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.renameGuild(guild.getName(), arg, player);
                } else if (subsub.equals("color")) {
                    player.sendMessage(Component.text("이 기능은 /guild set color 커맨드보다는 GUI를 권장합니다. (색상 업데이트 됨)", NamedTextColor.YELLOW));
                }
            } else if (sub.equals("ally")) {
                if (guild == null || !guild.isAdmin(player.getUuid())) {
                    player.sendMessage(Component.text("권한이 없습니다.", NamedTextColor.RED));
                    return;
                }

                if (subsub.equals("accept")) {
                    String pendingGuild = guildManager.getAllyInvite(player.getUuid());
                    if (pendingGuild == null) {
                        player.sendMessage(Component.text("받은 동맹 요청이 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    if (guild.isAlly(pendingGuild)) {
                        player.sendMessage(Component.text("이미 동맹인 길드입니다.", NamedTextColor.RED));
                        guildManager.removeAllyInvite(player.getUuid());
                        return;
                    }
                    guildManager.addAlly(guild.getName(), pendingGuild);
                    guildManager.broadcastToGuild(guild.getName(), Component.text(pendingGuild + " 길드와 동맹을 맺었습니다.", NamedTextColor.GREEN));
                    guildManager.broadcastToGuild(pendingGuild, Component.text(guild.getName() + " 길드와 동맹을 맺었습니다.", NamedTextColor.GREEN));
                    guildManager.removeAllyInvite(player.getUuid());
                    return;
                }

                if (subsub.equals("deny")) {
                    String pendingGuild = guildManager.getAllyInvite(player.getUuid());
                    if (pendingGuild == null) {
                        player.sendMessage(Component.text("받은 동맹 요청이 없습니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.removeAllyInvite(player.getUuid());
                    player.sendMessage(Component.text(pendingGuild + " 길드의 동맹 요청을 거절했습니다.", NamedTextColor.YELLOW));
                    return;
                }

                Guild targetGuild = guildManager.getGuild(arg);
                if (targetGuild == null) {
                    player.sendMessage(Component.text("존재하지 않는 길드입니다.", NamedTextColor.RED));
                    return;
                }

                if (subsub.equals("add")) {
                    if (guild.isAlly(targetGuild.getName())) {
                        player.sendMessage(Component.text("이미 동맹인 길드입니다.", NamedTextColor.RED));
                        return;
                    }

                    java.util.UUID targetOwnerUuid = targetGuild.getOwnerUUID();
                    Player targetOwner = null;
                    if (targetOwnerUuid != null) {
                        Player onlineP = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(targetOwnerUuid);
                        if (onlineP != null) {
                            targetOwner = PlayerUtils.getOnlinePlayerByUsername(onlineP.getUsername());
                        }
                    }

                    if (targetOwner == null) {
                        player.sendMessage(Component.text("상대 길드장이 온라인이 아닙니다.", NamedTextColor.RED));
                        return;
                    }

                    guildManager.inviteAlly(targetOwner.getUuid(), guild.getName());
                    player.sendMessage(Component.text(targetGuild.getName() + " 길드장에게 동맹 요청을 보냈습니다.", NamedTextColor.GREEN));

                    targetOwner.sendMessage(Component.text("§a" + guild.getName() + " 길드에서 동맹을 요청했습니다. ")
                        .append(Component.text("§a§l[수락]")
                            .clickEvent(net.kyori.adventure.text.event.ClickEvent.runCommand("/guild ally accept"))
                            .hoverEvent(net.kyori.adventure.text.event.HoverEvent.showText(Component.text("§a클릭하여 동맹 요청을 수락합니다."))))
                        .append(Component.text(" §7| "))
                        .append(Component.text("§c§l[거절]")
                            .clickEvent(net.kyori.adventure.text.event.ClickEvent.runCommand("/guild ally deny"))
                            .hoverEvent(net.kyori.adventure.text.event.HoverEvent.showText(Component.text("§c클릭하여 동맹 요청을 거절합니다.")))));

                } else if (subsub.equals("remove")) {
                    if (!guild.isAlly(targetGuild.getName())) {
                        player.sendMessage(Component.text("동맹이 아닙니다.", NamedTextColor.RED));
                        return;
                    }
                    guildManager.removeAlly(guild.getName(), targetGuild.getName());
                    guildManager.broadcastToGuild(guild.getName(), Component.text(targetGuild.getName() + " 길드와의 동맹을 해제했습니다.", NamedTextColor.YELLOW));
                    guildManager.broadcastToGuild(targetGuild.getName(), Component.text(guild.getName() + " 길드와의 동맹이 해제되었습니다.", NamedTextColor.YELLOW));
                }
            }
        }, subCommand, subSubArg, subSubNameArg);
    }

    /** 한글 서브명령어를 영어로 정규화 (from() 목록에 한글 포함). */
    private static String toEnglish(String value) {
        return switch (value) {
            case "도움말" -> "help";
            case "수락" -> "accept";
            case "거절" -> "deny";
            case "나가기" -> "leave";
            case "삭제" -> "delete";
            case "채팅" -> "chat";
            case "목록" -> "list";
            case "생성" -> "create";
            case "초대" -> "invite";
            case "위임" -> "transfer";
            case "추방" -> "kick";
            case "승급" -> "promote";
            case "강등" -> "demote";
            case "전적" -> "stats";
            case "동맹" -> "ally";
            case "설정" -> "set";
            case "이름변경" -> "rename";
            case "색상" -> "color";
            case "추가" -> "add";
            case "제거" -> "remove";
            default -> value;
        };
    }

    private void sendHelp(Player player) {
        player.sendMessage(Component.text(""));
        player.sendMessage(Component.text("========== [ 길드 명령어 ] ==========", NamedTextColor.GOLD));
        player.sendMessage(Component.text("/guild create <이름> - 길드 생성", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild invite <플레이어> - 길드 초대 (관리자 이상)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild accept/deny - 길드 초대 수락/거절", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild leave - 길드 탈퇴", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild kick <플레이어> - 길드원 추방 (관리자 이상)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild list - 길드 정보 확인", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild chat - 길드 채팅 토글", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild stats <길드명> - 특정 길드 전적 확인", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild promote <플레이어> - 관리자로 승급 (길드장 전용)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild demote <플레이어> - 일반 멤버로 강등 (길드장 전용)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild transfer <플레이어> - 길드장 위임 (길드장 전용)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild delete - 길드 삭제 (길드장 전용)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild ally add/remove <길드> - 동맹 추가/해제 (관리자 이상)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild ally accept/deny - 동맹 요청 수락/거절 (관리자 이상)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild ally chat - 동맹 채팅 토글", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild set rename <새이름> - 길드 이름 변경 (길드장 전용)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("=====================================", NamedTextColor.GOLD));
        player.sendMessage(Component.text(""));
    }
}
