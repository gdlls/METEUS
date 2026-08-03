package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.command.builder.arguments.ArgumentString;
import net.minestom.server.command.builder.arguments.ArgumentType;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.proxy.ProxyLauncher;

import java.nio.file.Paths;

/**
 * 5-1: Proxy secret rotation CLI.
 * <pre>
 *   /proxy-rotate-secret &lt;newSecret&gt;
 * </pre>
 *
 * <p>새 secret을 {@code forwarding.secret.new} 파일에 staging.
 * Minestom Auth.Velocity는 single secret만 지원하므로 운영자가 직접:</p>
 * <ol>
 *   <li>Velocity child stop</li>
 *   <li>{@code mv forwarding.secret.new forwarding.secret}</li>
 *   <li>Velocity child restart</li>
 *   <li>Backend restart (Auth.Velocity 재생성)</li>
 * </ol>
 *
 * <p>이 절차 동안 다운타임 ~30-60초. zero-downtime rotation은
 * dual-secret auth validator가 필요하므로 Minestom 한계상 미지원.</p>
 */
public class ProxyRotateSecretCommand extends Command {
    public ProxyRotateSecretCommand(OpManager opManager) {
        super("proxy-rotate-secret", "rotate-proxy-secret");

        setCondition((sender, commandString) -> {
            // 콘솔 허용
            if (!(sender instanceof Player)) return true;
            // OP만 허용
            return opManager != null && opManager.isOp((Player) sender);
        });

        setDefaultExecutor((sender, context) -> {
            sender.sendMessage(Component.text("사용법: /proxy-rotate-secret <newSecret> (min 16 chars)",
                    NamedTextColor.RED));
        });

        ArgumentString secretArg = ArgumentType.String("newSecret");
        addSyntax((sender, context) -> {
            String newSecret = context.get(secretArg);
            if (newSecret == null || newSecret.length() < 16) {
                sender.sendMessage(Component.text("§c[PROXY] secret은 16자 이상이어야 합니다.",
                        NamedTextColor.RED));
                return;
            }
            try {
                ProxyLauncher.stageRotationSecret(Paths.get("proxy-runtime"), newSecret);
                sender.sendMessage(Component.text("§a[PROXY] 새 secret staging 완료. "
                        + "Velocity를 재시작하세요.", NamedTextColor.GREEN));
                sender.sendMessage(Component.text("§7[PROXY] 다운타임 예상: 30-60초", NamedTextColor.GRAY));
            } catch (Exception e) {
                sender.sendMessage(Component.text("§c[PROXY] " + e.getMessage(), NamedTextColor.RED));
            }
        }, secretArg);
    }
}
