package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.cosmetic.Cosmetic;
import org.qoneq.minestom.cosmetic.CosmeticType;
import org.qoneq.minestom.cosmetic.PlayerCosmetics;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;

/**
 * 치장품 시스템 관리
 * EULA 준수: 모든 치장품은 코인으로 구매하며 게임플레이 이점 없음
 */
public class CosmeticManager {
    private static final net.minestom.server.tag.Tag<String> ITEM_SKIN_ID =
            net.minestom.server.tag.Tag.String("item_skin_id");

	public static net.minestom.server.item.ItemStack applyCosmeticModel(
            net.minestom.server.item.ItemStack item, Cosmetic cosmetic) {
        if (cosmetic != Cosmetic.ITEM_SKIN_DIAMOND_NETHER
                || item.material() != net.minestom.server.item.Material.DIAMOND_SWORD) {
            return item;
        }
        return item.withMaterial(net.minestom.server.item.Material.NETHERITE_SWORD)
                .withTag(ITEM_SKIN_ID, cosmetic.name());
    }

	public static net.minestom.server.item.ItemStack removeCosmeticModel(
            net.minestom.server.item.ItemStack item, Cosmetic cosmetic) {
        if (cosmetic != Cosmetic.ITEM_SKIN_DIAMOND_NETHER) return item;
        if (item.material() == net.minestom.server.item.Material.NETHERITE_SWORD) {
            item = item.withMaterial(net.minestom.server.item.Material.DIAMOND_SWORD);
        }
        return item.withTag(ITEM_SKIN_ID, null);
    }

    private final PlayerDataManager playerDataManager;

    public CosmeticManager(PlayerDataManager playerDataManager) {
        this.playerDataManager = playerDataManager;
    }

    /**
     * 플레이어가 치장품을 소유하고 있는지 확인
     */
    public boolean hasCosmetic(Player player, Cosmetic cosmetic) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        return stats.getCosmetics().owns(cosmetic);
    }

    /**
     * 치장품 해금 (구매)
     * 
     * @return 성공 여부
     */
    public boolean unlockCosmetic(Player player, Cosmetic cosmetic) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());

        // 이미 소유 중인지 확인
        if (stats.getCosmetics().owns(cosmetic)) {
            player.sendMessage(Component.text("§c이미 소유한 치장품입니다!"));
            return false;
        }

        // 랭크 확인 (닉네임 사용 중에는 선택 랭크 기준)
        Rank effectiveRank = NickManager.getEffectiveRank(player.getUuid(), stats.getRank());
        if (!effectiveRank.isAtLeast(cosmetic.getRequiredRank())) {
            player.sendMessage(Component.text("§c이 치장품은 " + cosmetic.getRequiredRank().getPrefixComponent() + " §c랭크 이상이 필요합니다!"));
            return false;
        }

        // 할인율 적용 (선택 랭크 기준)
        int originalPrice = cosmetic.getPrice();
        int discount = effectiveRank.getShopDiscount();
        int finalPrice = originalPrice;
        if (discount > 0) {
            finalPrice = originalPrice * (100 - discount) / 100;
        }

        // 코인 확인 및 차감
        if (stats.getCoins() < finalPrice) {
            player.sendMessage(Component.text("§c코인이 부족합니다! (필요: §e" + finalPrice + "§c, 보유: §e" + stats.getCoins() + "§c)"));
            if (discount > 0) {
                player.sendMessage(Component.text("§7(" + effectiveRank.getPrefixComponent() + " §7랭크 할인 §e" + discount + "% §7적용됨)"));
            }
            return false;
        }

        stats.setCoins(stats.getCoins() - finalPrice);
        stats.getCosmetics().addCosmetic(cosmetic);

        player.sendMessage(Component.text("§a치장품을 구매했습니다: " + cosmetic.getDisplayName()));
        player.sendMessage(Component.text("§7남은 코인: §e" + stats.getCoins()));

        return true;
    }

    /**
     * 치장품 장착
     * 
     * @return 성공 여부
     */
    public boolean equipCosmetic(Player player, Cosmetic cosmetic) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());

        if (!stats.getCosmetics().owns(cosmetic)) {
            player.sendMessage(Component.text("§c소유하지 않은 치장품입니다!"));
            return false;
        }

        stats.getCosmetics().equip(cosmetic);
        player.sendMessage(Component.text("§a" + cosmetic.getDisplayName() + " §a을(를) 장착했습니다!"));
        
        // Immediate visual feedback
        org.qoneq.minestom.listener.CosmeticListener.spawnParticle(player, player.getPosition().add(0, 1, 0), cosmetic, 40);
        return true;
    }

    /**
     * 치장품 해제
     */
    public void unequipCosmetic(Player player, CosmeticType type) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        stats.getCosmetics().unequip(type);
        player.sendMessage(Component.text("§7" + type.getDisplayName() + " §7을(를) 해제했습니다."));
    }

    /**
     * 장착 중인 치장품 조회
     */
    public Cosmetic getEquipped(Player player, CosmeticType type) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        return stats.getCosmetics().getEquipped(type);
    }

    /**
     * 특정 타입의 치장품이 장착되어 있는지 확인
     */
    public boolean hasEquipped(Player player, CosmeticType type) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        return stats.getCosmetics().hasEquipped(type);
    }

    /**
     * 플레이어의 치장품 데이터 가져오기
     */
    public PlayerCosmetics getPlayerCosmetics(Player player) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        return stats.getCosmetics();
    }

    public PlayerDataManager getPlayerDataManager() {
        return playerDataManager;
    }

    public void setParticle(Player player, String type) {
        // 이전엔 Cosmetic.valueOf("TRAIL_" + type + "S") + 예외 catch.
        // 복수형 가정 ("FLAME" → "TRAIL_FLAMES")은 단수형 cosmetic enum에 대해
        // 매번 InvalidEnumConstantException 던지고 다시 찾음 → O(N) lookup + GC 압박.
        // enum map으로 O(1) lookup.
        if (type == null) {
            player.sendMessage(Component.text("알 수 없는 파티클입니다."));
            return;
        }
        String key = "trail_" + type.toLowerCase();
        Cosmetic cosmetic = TRAIL_BY_KEY.get(key);
        if (cosmetic == null) {
            player.sendMessage(Component.text("알 수 없는 파티클입니다."));
            return;
        }
        equipCosmetic(player, cosmetic);
    }

    // TRAIL_* 만 enum map. 소문자 키.
    private static final java.util.Map<String, Cosmetic> TRAIL_BY_KEY = new java.util.HashMap<>();
    static {
        for (Cosmetic c : Cosmetic.values()) {
            if (c.getType() == CosmeticType.TRAIL) {
                TRAIL_BY_KEY.put(c.name().toLowerCase(), c);
            }
        }
    }
}
