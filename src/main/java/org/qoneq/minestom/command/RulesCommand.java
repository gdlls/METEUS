package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import org.qoneq.minestom.util.MessageUtils;

public class RulesCommand extends Command {
    public RulesCommand() {
        super("rules");

        setDefaultExecutor((sender, context) -> {
            sender.sendMessage(Component.text("§8§l━━━━━━ ").append(MessageUtils.getMeteusKoreanComponent()).append(Component.text(" 서버 규칙 §8§l━━━━━━")));
            sender.sendMessage(Component.text("§e1. §f비매너 행위(욕설, 도배 등)를 금지합니다."));
            sender.sendMessage(Component.text("§e2. §f불법 프로그램(핵) 사용 시 영구 차단됩니다."));
            sender.sendMessage(Component.text("§e3. §f타 서버 홍보 및 금전 거래를 하지 마세요."));
            sender.sendMessage(Component.text("§e4. §f운영자 사칭 및 패드립은 즉시 제재됩니다."));
            sender.sendMessage(Component.text("§8§l━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"));
        });
    }
}
