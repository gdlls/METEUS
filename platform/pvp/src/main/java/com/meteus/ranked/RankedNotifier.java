package com.meteus.ranked;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.title.Title;
import org.bukkit.Bukkit;
import org.bukkit.Sound;
import org.bukkit.entity.Player;

import java.time.Duration;
import java.util.Locale;

/**
 * 랭크전 연출(타이틀/사운드/채팅/공지) 전담. 판정 로직은 {@link RankedService}에 있다.
 */
public final class RankedNotifier {

    /** 한 선수의 경기 결과 요약. */
    public record Outcome(TierPolicy.TierView before, TierPolicy.TierView after, boolean won,
                          double expected, long displayDelta, boolean ratingFrozen, String abuseNote,
                          double pairMultiplier, int streak) {

        boolean placementCompleted() { return !before.placed() && after.placed(); }
        boolean rankedUp() { return before.placed() && after.tier().index() > before.tier().index(); }
        boolean rankedDown() { return before.placed() && after.tier().index() < before.tier().index(); }
    }

    private static Title.Times times(long stayMs) {
        return Title.Times.times(Duration.ofMillis(200), Duration.ofMillis(stayMs), Duration.ofMillis(500));
    }

    /** 레거시 색 코드만 색으로 만든다. 플레이어 이름과 킷 표시 이름은 {@link #literalText} 로 붙인다. */
    public static Component legacyText(String legacy) {
        return com.meteus.util.Text.legacy(legacy == null ? "" : legacy);
    }

    /** 이름과 킷 표시 이름의 {@code §} 와 {@code <} 는 색이 되지 않는다. */
    public static Component literalText(String text, NamedTextColor color) {
        Component component = Component.text(text == null ? "" : text);
        return color == null ? component : component.color(color);
    }

    public static Component join(Component... parts) {
        Component out = Component.empty();
        if (parts == null) return out;
        for (Component part : parts) {
            if (part != null) out = out.append(part);
        }
        return out;
    }

    private static Component t(String legacy) {
        return legacyText(legacy);
    }

    public void queueJoined(Player p, String kitDisplay, TierPolicy.TierView view) {
        p.sendMessage(join(
                legacyText("§6§l[랭크전] §e"),
                literalText(kitDisplay, NamedTextColor.YELLOW),
                legacyText(" §e매칭 대기열에 등록되었습니다!")));
        p.sendMessage(join(
                legacyText("§7내 "),
                literalText(kitDisplay, NamedTextColor.GRAY),
                legacyText(" 티어: " + view.uiLabelWithRating())));
        p.sendMessage(t("§8상대를 찾는 중... (다시 클릭하여 취소 가능)"));
        p.playSound(p.getLocation(), Sound.BLOCK_NOTE_BLOCK_PLING, 1f, 1.2f);
    }

    public void queueLeft(Player p) {
        p.sendMessage(t("§7[랭크전] 랭크 큐 등록을 취소하였습니다."));
        p.playSound(p.getLocation(), Sound.BLOCK_NOTE_BLOCK_BASS, 1f, 0.8f);
    }

    public void queueLocked(Player p, long secondsLeft) {
        p.sendMessage(t("§c[랭크전] 최근 매치 시작 전 이탈로 랭크 큐가 잠겨 있습니다. §7(" + formatSeconds(secondsLeft) + " 남음)"));
        p.playSound(p.getLocation(), Sound.BLOCK_NOTE_BLOCK_BASS, 1f, 0.6f);
    }

    public void searching(Player p, String kitDisplay, long waitSec, long radius) {
        p.sendActionBar(join(
                legacyText("§6[랭크전] §e"),
                literalText(kitDisplay, NamedTextColor.YELLOW),
                legacyText(String.format(Locale.ROOT, " §e상대 탐색 중... §7(대기 %d초 / 매칭 범위 ±%d)", waitSec, radius))));
    }

    public void matchFound(Player self, Player opp, String kitDisplay, TierPolicy.TierView oppView, double winProb) {
        self.showTitle(Title.title(
                join(legacyText("§a§l매치 성사! §7("), literalText(kitDisplay, NamedTextColor.GRAY), legacyText("§7)")),
                join(legacyText("§e"), literalText(self.getName(), NamedTextColor.YELLOW), legacyText("§e vs "),
                        literalText(opp.getName(), NamedTextColor.YELLOW), legacyText(" §7(라운드: 2)")),
                times(2000)));
        self.playSound(self.getLocation(), Sound.ENTITY_ENDER_DRAGON_GROWL, 0.7f, 1.2f);
        self.sendMessage(join(
                legacyText("§6[랭크전] 종목: "),
                literalText(kitDisplay, NamedTextColor.GOLD),
                legacyText(" §8| §e상대: "),
                literalText(opp.getName(), NamedTextColor.YELLOW),
                legacyText(" " + oppView.uiLabelWithRating()
                        + String.format(Locale.ROOT, " §8| §7예상 승률: §f%.1f%%", winProb * 100.0))));
    }

    public void dodged(Player opponent) {
        opponent.sendMessage(t("§e[랭크전] 상대가 경기 시작 전에 이탈하여 매치가 취소되었습니다. (레이팅 변동 없음)"));
    }

    public void dodgePenalty(Player quitter, long lockSeconds) {
        quitter.sendMessage(t("§c[랭크전] 매치 시작 전 이탈로 " + formatSeconds(lockSeconds) + " 동안 랭크 큐가 잠깁니다."));
    }

    public void result(Player p, Outcome o, String kitDisplay) {
        if (p == null || !p.isOnline()) return;
        TierPolicy.TierView after = o.after();
        String delta = o.ratingFrozen() ? "§7±0" : (o.displayDelta() >= 0 ? "§a+" + o.displayDelta() : "§c" + o.displayDelta());

        if (o.placementCompleted()) {
            p.showTitle(Title.title(t("§6§l★ 배치 완료! ★"),
                    join(legacyText(after.tier().uiPrefix() + " §f" + after.tier().tierTitle() + " §7("),
                            literalText(kitDisplay, NamedTextColor.GRAY), legacyText("§7)")), times(3000)));
            p.playSound(p.getLocation(), Sound.ENTITY_PLAYER_LEVELUP, 1f, 1.2f);
        } else if (o.rankedUp()) {
            p.showTitle(Title.title(t("§6§l★ RANK UP ★"),
                    join(legacyText(after.tier().uiPrefix() + " §f" + after.tier().tierTitle() + " §8("),
                            literalText(kitDisplay, NamedTextColor.DARK_GRAY), legacyText("§8)")), times(3000)));
            p.playSound(p.getLocation(), Sound.ENTITY_PLAYER_LEVELUP, 1f, 1.2f);
        } else if (o.rankedDown()) {
            p.showTitle(Title.title(t("§4§lRANK DOWN"),
                    join(legacyText("§c" + after.tier().uiPrefix() + " §c(으)로 강등되었습니다 §8("),
                            literalText(kitDisplay, NamedTextColor.DARK_GRAY), legacyText("§8)")), times(3000)));
            p.playSound(p.getLocation(), Sound.ENTITY_WITHER_SPAWN, 0.6f, 0.8f);
        } else if (o.won()) {
            p.showTitle(Title.title(t("§a§lVICTORY"), t(delta + " §7" + ratingLine(after)), times(2500)));
            p.playSound(p.getLocation(), Sound.ENTITY_PLAYER_LEVELUP, 1f, 1.5f);
        } else {
            p.showTitle(Title.title(t("§c§lDEFEAT"), t(delta + " §7" + ratingLine(after)), times(2500)));
            p.playSound(p.getLocation(), Sound.ENTITY_VILLAGER_NO, 1f, 0.8f);
        }

        String head = o.won() ? "§6[랭크전] §a승리! " : "§6[랭크전] §c패배... ";
        String streak = o.won() && o.streak() >= 3 ? " §6🔥 " + o.streak() + "연승" : "";
        if (after.placed()) {
            p.sendMessage(t(String.format(Locale.ROOT, "%s%s §7(현재 %s§7)%s §8| §7예상 승률 %.1f%%",
                    head, delta, after.uiLabelWithRating(), streak, o.expected() * 100.0)));
            String progress = progressLine(after);
            if (!progress.isEmpty()) p.sendMessage(t("§8  " + progress));
        } else {
            p.sendMessage(join(
                    legacyText(String.format(Locale.ROOT, "%s§e[배치] ", head)),
                    literalText(kitDisplay, NamedTextColor.YELLOW),
                    legacyText(String.format(Locale.ROOT, " %d/%d 완료 §8| §7예상 승률 %.1f%%",
                            after.placementPlayed(), after.placementTotal(), o.expected() * 100.0))));
        }

        if (o.abuseNote() != null) {
            p.sendMessage(join(legacyText("§c§l[RANKED] §e"), literalText(o.abuseNote(), NamedTextColor.YELLOW)));
        } else if (o.pairMultiplier() < 1.0) {
            p.sendMessage(t("§7[랭크전] 같은 상대와의 반복 대전으로 레이팅 변동폭이 "
                    + Math.round(o.pairMultiplier() * 100) + "%로 줄었습니다."));
        }
    }

    /** "1842 (HT3 썩은물)" */
    private static String ratingLine(TierPolicy.TierView v) {
        if (!v.placed()) return "배치 " + v.placementPlayed() + "/" + v.placementTotal();
        return v.uiLabel() + " §f" + v.displayRating() + " §8" + v.tier().tierTitle();
    }

    /** "다음 티어까지 +37 · 강등선까지 22" / "고티어 검증 9/15" */
    public static String progressLine(TierPolicy.TierView v) {
        if (!v.placed()) return "배치 " + v.placementPlayed() + "/" + v.placementTotal();
        StringBuilder sb = new StringBuilder();
        if (v.status() == TierPolicy.Status.VERIFYING) {
            sb.append("고티어 검증 ").append(v.verifyPlayed()).append("/").append(v.verifyTotal()).append("판");
        } else if (v.status() == TierPolicy.Status.SEAT) {
            sb.append("좌석 #").append(v.seatRank());
        } else if (v.pointsToNext() >= 0) {
            sb.append("다음 티어까지 +").append(v.pointsToNext());
        } else if (v.tier() == Tier.LT2) {
            sb.append("상위 좌석(HT2+) 도전 가능");
        }
        if (v.marginToDemotion() >= 0) {
            if (sb.length() > 0) sb.append(" · ");
            sb.append("강등선까지 ").append(v.marginToDemotion());
        }
        if (v.retired()) {
            if (sb.length() > 0) sb.append(" · ");
            sb.append("휴면(Retired): 다음 경기에서 해제");
        }
        return sb.toString();
    }

    public void seatBroadcast(String playerName, String scopeDisplay, Tier tier) {
        Bukkit.broadcast(join(
                legacyText("§6★§l [RANKED] §e"),
                literalText(playerName, NamedTextColor.YELLOW),
                legacyText(" §f님이 "),
                literalText(scopeDisplay, NamedTextColor.WHITE),
                legacyText(" " + tier.uiPrefix() + " §f자리에 올랐습니다! §6★")));
        for (Player online : Bukkit.getOnlinePlayers()) {
            online.playSound(online.getLocation(), Sound.ENTITY_FIREWORK_ROCKET_LAUNCH, 0.8f, 1.2f);
        }
    }

    public static String formatSeconds(long seconds) {
        long s = Math.max(0, seconds);
        if (s >= 60) return (s / 60) + "분 " + (s % 60) + "초";
        return s + "초";
    }
}
