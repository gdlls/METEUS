package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.model.PlayerStats;

public class HelpCommand extends Command {
    public HelpCommand() {
        super("help", "?", "도움말", "도움");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            sendHelp(player);
        });
    }

    private void sendHelp(Player player) {
        player.sendMessage(Component.text(""));
        player.sendMessage(Component.text("§8§l━━━━━━ §b[ 서버 도움말 ] §8§l━━━━━━"));
        player.sendMessage(Component.text("§e/메뉴 §7(menu) §f- 메인 메뉴 열기"));
        player.sendMessage(Component.text("§e/파티 도움말 §7(party) §f- 파티 관련 명령어 확인"));
        player.sendMessage(Component.text("§e/길드 도움말 §7(guild) §f- 길드 관련 명령어 확인"));
        player.sendMessage(Component.text("§e/친구 §7(friend) §f- 친구 메뉴 열기"));
        player.sendMessage(Component.text("§e/전적 §7(stats) §f- 내 전적 확인"));
        player.sendMessage(Component.text("§e/랭크 §7(rank) §f- 랭크 상점 열기"));
        player.sendMessage(Component.text("§e/상점 §7(shop) §f- 아이템/코스메틱 상점 열기"));
        player.sendMessage(Component.text("§e/퀘스트 §7(quest) §f- 퀘스트 메뉴 열기"));
        player.sendMessage(Component.text("§e/결투 §7(duel) §f- 결투 관련 기능"));
        player.sendMessage(Component.text("§e/로비 §7(lobby) §f- 로비로 이동"));
        player.sendMessage(Component.text("§e/닉네임 §7(nick) §f- 닉네임 변경 (권한 필요)"));
        player.sendMessage(Component.text("§e/잠수 §7(afk) §f- 잠수 상태 전환"));
        player.sendMessage(Component.text("§e/앉기 §7(sit) §f- 바닥에 앉기"));
        player.sendMessage(Component.text("§e/신고 §7(report) §f- 플레이어 신고"));
        player.sendMessage(Component.text("§e/차단 §7(block) §f- 플레이어 차단"));
        player.sendMessage(Component.text("§e/규칙 §7(rules) §f- 서버 규칙 확인"));
        player.sendMessage(Component.text("§8§l━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"));
        player.sendMessage(Component.text(""));
    }
}
