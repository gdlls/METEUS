package kr.meteus.core.display;

import io.papermc.paper.adventure.PaperAdventure;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.concurrent.atomic.AtomicLong;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import net.minecraft.advancements.Advancement;
import net.minecraft.advancements.AdvancementHolder;
import net.minecraft.advancements.AdvancementProgress;
import net.minecraft.advancements.AdvancementRequirements;
import net.minecraft.advancements.AdvancementType;
import net.minecraft.advancements.CriteriaTriggers;
import net.minecraft.advancements.DisplayInfo;
import net.minecraft.advancements.criterion.ImpossibleTrigger;
import net.minecraft.network.protocol.game.ClientboundUpdateAdvancementsPacket;
import net.minecraft.resources.Identifier;
import org.bukkit.Bukkit;
import org.bukkit.craftbukkit.entity.CraftPlayer;
import org.bukkit.craftbukkit.inventory.CraftItemStack;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;

/**
 * Toast pop-ups (top right) without the advancement system: a temporary advancement is sent already
 * completed and removed a moment later. Used for achievements, challenges, tier-ups and unlocks.
 */
public final class Toasts {
    public enum Frame { TASK, GOAL, CHALLENGE }

    private final MeteusCore core;
    private final AtomicLong ids = new AtomicLong();

    public Toasts(MeteusCore core) {
        this.core = core;
    }

    public void show(Player player, ItemStack icon, Component title, Frame frame) {
        Identifier id = Identifier.fromNamespaceAndPath("meteus", "toast/" + ids.incrementAndGet());
        AdvancementType type = switch (frame) {
            case TASK -> AdvancementType.TASK;
            case GOAL -> AdvancementType.GOAL;
            case CHALLENGE -> AdvancementType.CHALLENGE;
        };
        DisplayInfo display = new DisplayInfo(CraftItemStack.asNMSCopy(icon), PaperAdventure.asVanilla(title),
            net.minecraft.network.chat.Component.empty(), Optional.empty(), type, true, false, true);
        AdvancementHolder holder = Advancement.Builder.advancement()
            .display(display)
            .addCriterion("done", CriteriaTriggers.IMPOSSIBLE.createCriterion(new ImpossibleTrigger.TriggerInstance()))
            .requirements(AdvancementRequirements.allOf(List.of("done")))
            .build(id);
        AdvancementProgress progress = new AdvancementProgress();
        progress.update(holder.value().requirements());
        progress.grantProgress("done");
        var connection = ((CraftPlayer) player).getHandle().connection;
        connection.send(new ClientboundUpdateAdvancementsPacket(false, List.of(holder), Set.of(), Map.of(id, progress), false));
        Bukkit.getScheduler().runTaskLater(core, () -> {
            if (player.isOnline()) connection.send(new ClientboundUpdateAdvancementsPacket(false, List.of(), Set.of(id), Map.of(), false));
        }, 2L);
    }
}
