package org.qoneq.minestom.cosmetic;

import net.minestom.server.item.Material;
import net.minestom.server.particle.Particle;
import org.qoneq.minestom.rank.Rank;

public enum Cosmetic {
	ITEM_SKIN_DIAMOND_NETHER("네더 다이아몬드", CosmeticType.ITEM_SKIN, 5000, Rank.VIP, Material.DIAMOND_SWORD, null),
    // ===== TRAIL PARTICLES =====
    TRAIL_HEARTS("하트", CosmeticType.TRAIL, 2000, Rank.DEFAULT, Material.RED_DYE, Particle.HEART),
    TRAIL_FLAMES("불꽃", CosmeticType.TRAIL, 2000, Rank.DEFAULT, Material.BLAZE_POWDER, Particle.FLAME),
    TRAIL_ENCHANTMENT("마법", CosmeticType.TRAIL, 5000, Rank.VIP, Material.ENCHANTED_BOOK, Particle.ENCHANTED_HIT),
    TRAIL_SNOWFLAKE("눈 결정", CosmeticType.TRAIL, 2000, Rank.DEFAULT, Material.SNOWBALL, Particle.SNOWFLAKE),
    TRAIL_DRAGON("드래곤 브레스", CosmeticType.TRAIL, 10000, Rank.MVP, Material.DRAGON_BREATH, Particle.DRAGON_BREATH),
    TRAIL_REDSTONE("레드스톤", CosmeticType.TRAIL, 2000, Rank.DEFAULT, Material.REDSTONE, Particle.DUST),
    TRAIL_NOTE("음표", CosmeticType.TRAIL, 5000, Rank.VIP, Material.NOTE_BLOCK, Particle.NOTE),
    TRAIL_RAINBOW("무지개", CosmeticType.TRAIL, 20000, Rank.DIAMOND, Material.NETHER_STAR, Particle.END_ROD),
    TRAIL_STARS("빛나는 별", CosmeticType.TRAIL, 5000, Rank.VIP, Material.GLOWSTONE_DUST, Particle.FIREWORK),
    TRAIL_WATER("물방울", CosmeticType.TRAIL, 2000, Rank.DEFAULT, Material.WATER_BUCKET, Particle.DRIPPING_WATER),
    TRAIL_SLIME("독", CosmeticType.TRAIL, 5000, Rank.VIP, Material.SLIME_BALL, Particle.HAPPY_VILLAGER),
    TRAIL_CLOUD("구름", CosmeticType.TRAIL, 5000, Rank.VIP, Material.WHITE_WOOL, Particle.CLOUD),
    TRAIL_CHERRY("벚꽃", CosmeticType.TRAIL, 10000, Rank.MVP, Material.PINK_PETALS, Particle.END_ROD),
    TRAIL_ELECTRIC("전기", CosmeticType.TRAIL, 10000, Rank.MVP, Material.LIGHTNING_ROD, Particle.ELECTRIC_SPARK),
    TRAIL_SOUL("영혼불", CosmeticType.TRAIL, 10000, Rank.MVP, Material.SOUL_TORCH, Particle.SOUL_FIRE_FLAME),
    TRAIL_HONEY("꿀방울", CosmeticType.TRAIL, 5000, Rank.VIP, Material.HONEY_BOTTLE, Particle.DRIPPING_HONEY),
    TRAIL_TOTEM("토템", CosmeticType.TRAIL, 20000, Rank.DIAMOND, Material.TOTEM_OF_UNDYING, Particle.TOTEM_OF_UNDYING),
    TRAIL_SPORE("포자", CosmeticType.TRAIL, 5000, Rank.VIP, Material.SPORE_BLOSSOM, Particle.SPORE_BLOSSOM_AIR),
    TRAIL_GLOW("발광", CosmeticType.TRAIL, 10000, Rank.MVP, Material.GLOW_INK_SAC, Particle.GLOW),
    TRAIL_VOID("공허", CosmeticType.TRAIL, 35000, Rank.ELITE, Material.BLACK_TERRACOTTA, Particle.REVERSE_PORTAL),
    TRAIL_SONIC("소닉", CosmeticType.TRAIL, 50000, Rank.MASTER, Material.ECHO_SHARD, Particle.SONIC_BOOM),

    // ===== KILL EFFECTS =====
    KILL_EXPLOSION("폭발", CosmeticType.KILL_EFFECT, 2000, Rank.DEFAULT, Material.TNT, Particle.EXPLOSION),
    KILL_LIGHTNING("번개", CosmeticType.KILL_EFFECT, 5000, Rank.VIP, Material.LIGHTNING_ROD, Particle.ELECTRIC_SPARK),
    KILL_ENDER("엔더", CosmeticType.KILL_EFFECT, 5000, Rank.VIP, Material.ENDER_PEARL, Particle.PORTAL),
    KILL_FIREWORK("폭죽", CosmeticType.KILL_EFFECT, 10000, Rank.MVP, Material.FIREWORK_ROCKET, Particle.FIREWORK),
    KILL_BLOOD("피", CosmeticType.KILL_EFFECT, 2000, Rank.DEFAULT, Material.REDSTONE_BLOCK, Particle.DUST),
    KILL_SOUL("영혼", CosmeticType.KILL_EFFECT, 20000, Rank.DIAMOND, Material.SOUL_LANTERN, Particle.SOUL),
    KILL_ICE("얼음 폭발", CosmeticType.KILL_EFFECT, 5000, Rank.VIP, Material.ICE, Particle.SNOWFLAKE),
    KILL_CREEPER("크리퍼 폭발", CosmeticType.KILL_EFFECT, 10000, Rank.MVP, Material.CREEPER_HEAD, Particle.EXPLOSION),
    KILL_LAVA("용암 분출", CosmeticType.KILL_EFFECT, 5000, Rank.VIP, Material.LAVA_BUCKET, Particle.LAVA),
    KILL_THUNDER("천둥", CosmeticType.KILL_EFFECT, 20000, Rank.DIAMOND, Material.END_ROD, Particle.ELECTRIC_SPARK),
    KILL_GALAXY("은하수", CosmeticType.KILL_EFFECT, 20000, Rank.DIAMOND, Material.NETHER_STAR, Particle.PORTAL),
    KILL_GUST("강풍", CosmeticType.KILL_EFFECT, 10000, Rank.MVP, Material.BREEZE_ROD, Particle.GUST),
    KILL_SCULK("스컬크", CosmeticType.KILL_EFFECT, 20000, Rank.DIAMOND, Material.SCULK_CATALYST, Particle.SCULK_SOUL),
    KILL_CHERRY("벚꽃 폭풍", CosmeticType.KILL_EFFECT, 10000, Rank.MVP, Material.CHERRY_SAPLING, Particle.CHERRY_LEAVES),
    KILL_SLIME("슬라임 스플래시", CosmeticType.KILL_EFFECT, 5000, Rank.VIP, Material.SLIME_BALL, Particle.ITEM_SLIME),
    KILL_MAGIC("마법 폭발", CosmeticType.KILL_EFFECT, 10000, Rank.MVP, Material.ENCHANTED_BOOK, Particle.ENCHANTED_HIT),
    KILL_NOTE("음표 팡팡", CosmeticType.KILL_EFFECT, 2000, Rank.DEFAULT, Material.NOTE_BLOCK, Particle.NOTE),
    KILL_VOID("공허의 파동", CosmeticType.KILL_EFFECT, 35000, Rank.ELITE, Material.OBSIDIAN, Particle.REVERSE_PORTAL),
    KILL_DRAGON("드래곤의 숨결", CosmeticType.KILL_EFFECT, 50000, Rank.MASTER, Material.DRAGON_HEAD, Particle.DRAGON_BREATH),
    KILL_HEART("사랑의 폭발", CosmeticType.KILL_EFFECT, 5000, Rank.VIP, Material.RED_DYE, Particle.HEART),
    KILL_WATER("물보라", CosmeticType.KILL_EFFECT, 2000, Rank.DEFAULT, Material.WATER_BUCKET, Particle.SPLASH),

    // ===== DEATH EFFECTS =====
    DEATH_TOMBSTONE("묘비", CosmeticType.DEATH_EFFECT, 2000, Rank.DEFAULT, Material.SKELETON_SKULL, Particle.SMOKE),
    DEATH_ANGEL("천사 승천", CosmeticType.DEATH_EFFECT, 10000, Rank.MVP, Material.FEATHER, Particle.END_ROD),
    DEATH_GHOST("유령", CosmeticType.DEATH_EFFECT, 5000, Rank.VIP, Material.GHAST_TEAR, Particle.SOUL_FIRE_FLAME),
    DEATH_EXPLOSION("폭발", CosmeticType.DEATH_EFFECT, 2000, Rank.DEFAULT, Material.TNT, Particle.EXPLOSION),
    DEATH_SNOWSTORM("눈 폭풍", CosmeticType.DEATH_EFFECT, 5000, Rank.VIP, Material.POWDER_SNOW_BUCKET, Particle.SNOWFLAKE),
    DEATH_HELLFIRE("지옥불", CosmeticType.DEATH_EFFECT, 10000, Rank.MVP, Material.SOUL_CAMPFIRE, Particle.SOUL_FIRE_FLAME),
    DEATH_TELEPORT("엔더맨 텔레포트", CosmeticType.DEATH_EFFECT, 10000, Rank.MVP, Material.ENDER_EYE, Particle.PORTAL),
    DEATH_WITHER("위더의 부름", CosmeticType.DEATH_EFFECT, 35000, Rank.ELITE, Material.WITHER_SKELETON_SKULL, Particle.LARGE_SMOKE),
    DEATH_CHERRY("벚꽃 흩날림", CosmeticType.DEATH_EFFECT, 10000, Rank.MVP, Material.CHERRY_SAPLING, Particle.CHERRY_LEAVES),
    DEATH_BUBBLE("공기 방울", CosmeticType.DEATH_EFFECT, 5000, Rank.VIP, Material.BUBBLE_CORAL, Particle.BUBBLE_POP),
    DEATH_LIGHTNING("낙뢰", CosmeticType.DEATH_EFFECT, 5000, Rank.VIP, Material.LIGHTNING_ROD, Particle.ELECTRIC_SPARK),
    DEATH_SOUL_ESCAPE("영혼의 탈출", CosmeticType.DEATH_EFFECT, 20000, Rank.DIAMOND, Material.SOUL_SAND, Particle.SOUL_FIRE_FLAME),
    DEATH_MAGIC_FADE("마녀의 저주", CosmeticType.DEATH_EFFECT, 5000, Rank.VIP, Material.POTION, Particle.WITCH),
    DEATH_SLIME_MELT("슬라임 멜트", CosmeticType.DEATH_EFFECT, 2000, Rank.DEFAULT, Material.SLIME_BLOCK, Particle.ITEM_SLIME),
    DEATH_FIREWORK("폭죽 산화", CosmeticType.DEATH_EFFECT, 10000, Rank.MVP, Material.FIREWORK_ROCKET, Particle.FIREWORK),
    DEATH_SONIC("소닉 붐", CosmeticType.DEATH_EFFECT, 50000, Rank.MASTER, Material.ECHO_SHARD, Particle.SONIC_BOOM),
    DEATH_VOID_SUCK("공허 흡수", CosmeticType.DEATH_EFFECT, 35000, Rank.ELITE, Material.END_PORTAL_FRAME, Particle.PORTAL),
    DEATH_BLOOD_POOL("치명상", CosmeticType.DEATH_EFFECT, 5000, Rank.VIP, Material.REDSTONE, Particle.DAMAGE_INDICATOR),
    DEATH_HONEY_TRAP("꿀 함정", CosmeticType.DEATH_EFFECT, 10000, Rank.MVP, Material.HONEYCOMB, Particle.DRIPPING_HONEY),
    DEATH_SCULK_GROWTH("스컬크 잠식", CosmeticType.DEATH_EFFECT, 20000, Rank.DIAMOND, Material.SCULK, Particle.SCULK_SOUL),
    DEATH_TOTEM_POP("가짜 토템", CosmeticType.DEATH_EFFECT, 10000, Rank.MVP, Material.TOTEM_OF_UNDYING, Particle.TOTEM_OF_UNDYING);

    private final String name;
    private final CosmeticType type;
    private final int price;
    private final Rank requiredRank;
    private final Material icon;
    private final Particle particle;

    Cosmetic(String name, CosmeticType type, int price, Rank requiredRank, Material icon, Particle particle) {
        this.name = name;
        this.type = type;
        this.price = price;
        this.requiredRank = requiredRank;
        this.icon = icon;
        this.particle = particle;
    }

    public String getName() {
        return name;
    }

    public CosmeticType getType() {
        return type;
    }

    public int getPrice() {
        return price;
    }

    public Rank getRequiredRank() {
        return requiredRank;
    }

    public Material getIcon() {
        return icon;
    }

    public Particle getParticle() {
        return particle;
    }

    public String getDisplayName() {
        return type.getColor() + name;
    }

    public String getDescription() {
        return "§7서버에서 사용할 수 있는 매력적인 치장품입니다.";
    }

    public static Cosmetic[] getByType(CosmeticType type) {
        return java.util.Arrays.stream(values())
                .filter(c -> c.getType() == type)
                .toArray(Cosmetic[]::new);
    }
}
