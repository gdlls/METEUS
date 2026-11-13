package com.meteus.gui;

import com.meteus.ranked.KitRating;
import com.meteus.ranked.RankedConfig;
import com.meteus.ranked.RankedData;
import com.meteus.ranked.RankedNotifier;
import com.meteus.ranked.RankedService;
import com.meteus.ranked.Tier;
import com.meteus.ranked.TierPolicy;
import com.meteus.util.Text;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.entity.Player;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.SkullMeta;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * 랭크 프로필 GUI (45슬롯).
 *
 * <p>기존 화면은 §8/§2/§3 같은 어두운 색과 긴 문장이 검은 배경 위에 겹쳐
 * 티어·레이팅이 거의 읽히지 않았다. 여기서는
 * <ul>
 *   <li>티어는 {@link TierPolicy.TierView#uiLabel()} 의 고대비 색으로</li>
 *   <li>수치는 흰색/초록/빨강/금색으로</li>
 *   <li>설명은 짧은 줄로</li>
 * </ul>
 * 통일했다.</p>
 */
public final class RankedStatsMenu extends Menu {

    /** 본인 프로필. */
    public RankedStatsMenu(RankedService rankedService, Player player) {
        this(rankedService, player, player.getName(), rankedService.getOrCreate(player));
    }

    public RankedStatsMenu(RankedService rankedService, Player viewer, String targetName, RankedData data) {
        boolean self = viewer.getUniqueId().equals(data.uuid());
        this.inventory = Bukkit.createInventory(this, 45,
                Text.auto(self
                        ? "§8[ §6§l내 랭크 프로필 §8]"
                        : "§8[ §6§l" + targetName + " 랭크 프로필 §8]"));

        ItemStack background = MenuStyle.pane();
        for (int i = 0; i < 45; i++) inventory.setItem(i, background);

        inventory.setItem(4, profileHead(rankedService, viewer, data, targetName, self));
        inventory.setItem(19, kitCard(rankedService, Material.DIAMOND_SWORD, "SWORD", data));
        inventory.setItem(21, kitCard(rankedService, Material.DIAMOND_AXE, "AXE", data));
        inventory.setItem(23, kitCard(rankedService, Material.GOLDEN_APPLE, "UHC", data));
        inventory.setItem(25, kitCard(rankedService, Material.SPLASH_POTION, "POT", data));
        inventory.setItem(31, tierGuide(rankedService.config()));
        inventory.setItem(40, MenuStyle.icon(Material.BARRIER, "<red><bold>닫기</bold></red>",
                "<gray>랭크 프로필을 닫습니다.</gray>"));
    }

    private ItemStack profileHead(RankedService rs, Player viewer, RankedData data, String name, boolean self) {
        ItemStack skull = new ItemStack(Material.PLAYER_HEAD);
        skull.editMeta(SkullMeta.class, meta -> {
            if (self) {
                try {
                    var profile = viewer.getPlayerProfile();
                    if (profile != null && profile.getProperties() != null && !profile.getProperties().isEmpty()) {
                        meta.setPlayerProfile(profile);
                    } else {
                        meta.setOwningPlayer(viewer);
                    }
                } catch (Throwable ignored) {
                    meta.setOwningPlayer(viewer);
                }
            } else {
                meta.setOwningPlayer(Bukkit.getOfflinePlayer(data.uuid()));
            }
            meta.displayName(Text.item("<white><bold>" + name + "</bold></white> <gray>종합 랭크</gray>"));
            MenuStyle.applyHideFlags(meta);

            TierPolicy.TierView v = rs.overallView(data);
            List<String> lore = new ArrayList<>();
            lore.add(MenuStyle.SEP);
            if (!v.placed()) {
                lore.add("<gray>종합 배치 <yellow>" + v.placementPlayed() + "/" + v.placementTotal()
                        + "</yellow> <dark_gray>(" + Math.max(0, v.placementTotal() - v.placementPlayed())
                        + "판 남음)</dark_gray>");
                lore.add("<gray>공식 종목 하나를 배치 완료하면</gray>");
                lore.add("<gray>종합 티어가 부여됩니다.</gray>");
            } else {
                lore.add("§7종합 티어 " + v.uiLabel() + " §f" + v.tier().tierTitle());
                lore.add("<gray>종합 레이팅 <aqua>" + v.displayRating() + " RR</aqua>");
                lore.add("§7진행도 " + MenuStyle.bar(v.progress(), 10) + " §f"
                        + MenuStyle.percent(v.progress()));
                long next = v.pointsToNext();
                if (next >= 0) {
                    lore.add("<gray>다음 티어까지 <yellow>+" + next + "</yellow>");
                }
            }
            lore.add(MenuStyle.SEP);
            int w = data.totalWins(), l = data.totalLosses();
            lore.add("<gray>전체 랭크 전적 <green>" + w + "승</green> <red>" + l + "패</red> <dark_gray>·</dark_gray> <white>"
                    + winrate(w, l) + "</white>");
            if (data.peakOverallTier().isRanked()) {
                lore.add("§7최고 종합 " + data.peakOverallTier().uiPrefix()
                        + " §8/ §f" + Math.round(data.peakOverallRating()));
            }
            lore.add(MenuStyle.SEP);
            lore.add("<dark_gray>" + (self ? "내 스킨" : "플레이어 스킨") + "이 표시됩니다.</dark_gray>");
            meta.lore(lore.stream().map(Text::item).toList());
        });
        return skull;
    }

    private ItemStack kitCard(RankedService rs, Material mat, String kit, RankedData data) {
        TierPolicy.TierView v = rs.kitView(data, kit);
        KitRating k = data.kit(kit);
        int wins = k != null ? k.wins() : 0;
        int losses = k != null ? k.losses() : 0;

        List<String> lore = new ArrayList<>();
        lore.add(MenuStyle.SEP);
        if (!v.placed()) {
            lore.add("<gray>배치 <yellow>" + v.placementPlayed() + "/" + v.placementTotal() + "</yellow>");
            lore.add("<gray>배치를 완료하면 종목 티어가 확정됩니다.</gray>");
        } else {
            lore.add("§7티어 " + v.uiLabel() + " §f" + v.tier().tierTitle());
            lore.add("<gray>레이팅 <aqua>" + v.displayRating() + "</aqua>");
            lore.add("§7진행도 " + MenuStyle.bar(v.progress(), 10) + " §f"
                    + MenuStyle.percent(v.progress()));
            lore.add("<dark_gray>" + RankedNotifier.progressLine(v) + "</dark_gray>");
        }
        lore.add(MenuStyle.SEP);
        lore.add("<gray>전적 <green>" + wins + "승</green> <red>" + losses + "패</red>"
                + " <dark_gray>·</dark_gray> <white>" + winrate(wins, losses) + "</white>");
        if (k != null) {
            if (k.streak() > 0) {
                lore.add("<gray>현재 연승 <yellow>" + k.streak() + "</yellow> <dark_gray>(최고 "
                        + k.bestStreak() + ")</dark_gray>");
            } else if (k.streak() < 0) {
                lore.add("<gray>현재 연패 <red>" + (-k.streak()) + "</red> <dark_gray>(최고 연승 "
                        + k.bestStreak() + ")</dark_gray>");
            }
            if (k.peakTier().isRanked()) {
                lore.add("§7최고 " + k.peakTier().uiPrefix() + " §f/ " + Math.round(k.peakRating()));
            }
        }
        String name = rs.kitDisplay(kit);
        return MenuStyle.icon(mat, "<white><bold>" + MenuStyle.plain(name) + "</bold></white>"
                + " <dark_gray>(" + kit + ")</dark_gray>", lore);
    }

    private ItemStack tierGuide(RankedConfig cfg) {
        double[] s = cfg.tiers().targetTopShare();
        List<String> lore = new ArrayList<>();
        lore.add(MenuStyle.SEP);
        lore.add("<gray>종목별 Glicko-2 레이팅</gray>");
        lore.add("<gray>강한 상대를 이기면 많이, 약한 상대에게 지면 많이 변합니다.</gray>");
        lore.add(MenuStyle.SEP);
        lore.add("<gray>티어 분포 <dark_gray>(최근 활동 유저 기준)</dark_gray>");
        lore.add(guideLine(Tier.HT5, s[0] - s[1]));
        lore.add(guideLine(Tier.HT4, s[2] - s[3]));
        lore.add(guideLine(Tier.HT3, s[4] - s[5]));
        lore.add("§7" + Tier.LT1.uiPrefix() + " §f" + Tier.LT1.tierTitle()
                + " §8· " + Tier.HT1.uiPrefix() + " §f" + Tier.HT1.tierTitle());
        lore.add(MenuStyle.SEP);
        lore.add("<gray>배치 <yellow>" + cfg.placement().matches() + "판</yellow>"
                + " <dark_gray>·</dark_gray> <gray>강등선 <yellow>" + Math.round(cfg.tiers().demotionBuffer()) + "점</yellow>");
        lore.add("<gray>휴면 <yellow>" + cfg.tiers().retiredAfterDays() + "일</yellow>");
        return MenuStyle.icon(Material.NETHER_STAR, "<gold><bold>티어 기준</bold></gold>", lore);
    }

    private static String guideLine(Tier t, double share) {
        return "§7" + t.uiPrefix() + " §f" + t.tierTitle() + " §8(" + pct(share) + ")";
    }

    private static String pct(double share) {
        return String.format(Locale.ROOT, "%.1f%%", share * 100.0);
    }

    static String progressBar(double progress) {
        return MenuStyle.bar(progress, 10);
    }

    static String winrate(int w, int l) {
        int total = w + l;
        if (total == 0) return "0전";
        return String.format(Locale.ROOT, "%.1f%%, %d전", 100.0 * w / total, total);
    }

    @Override
    public void onClick(InventoryClickEvent event) {
        event.setCancelled(true);
        if (event.getRawSlot() == 40) event.getWhoClicked().closeInventory();
    }
}
