package org.qoneq.minestom.replay;

import net.kyori.adventure.nbt.BinaryTagIO;
import net.kyori.adventure.nbt.CompoundBinaryTag;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.Player;
import net.minestom.server.item.ItemStack;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.util.Base64;

/**
 * 플레이어 장비(손에 든 아이템 + 갑옷) 스냅샷을 리플레이 이벤트 페이로드(text)로
 * 인코딩/디코딩한다.
 *
 * <p>6개 슬롯(주손/보조손/투구/흉갑/각반/부츠)을 adventure NBT 컴파운드로 묶어
 * base64 문자열로 직렬화한다. 장비 교체는 드물므로 프레임이 아닌 이벤트 단위로만
 * 기록하고, 재생 시 해당 시점에 NPC 에 반영한다. 인코딩은 틱 스레드에서 수행되지만
 * 슬롯이 6개뿐이라 부담이 없다.</p>
 */
public final class ReplayEquipmentCodec {
    /** 재생 시 같은 순서로 적용하기 위한 슬롯 목록. */
    public static final EquipmentSlot[] SLOTS = {
            EquipmentSlot.MAIN_HAND, EquipmentSlot.OFF_HAND,
            EquipmentSlot.HELMET, EquipmentSlot.CHESTPLATE,
            EquipmentSlot.LEGGINGS, EquipmentSlot.BOOTS
    };
    private static final String[] KEYS = {"mh", "oh", "helmet", "chest", "legs", "boots"};
    /** 이벤트 text 는 writeUTF(최대 65535 바이트) 로 저장되므로 여유 있게 제한. */
    private static final int MAX_PAYLOAD_CHARS = 60_000;

    private ReplayEquipmentCodec() {}

    /** 플레이어의 현재 6슬롯 장비 스냅샷 (빈 슬롯은 AIR). */
    public static ItemStack[] snapshot(Player player) {
        ItemStack[] stacks = new ItemStack[SLOTS.length];
        for (int i = 0; i < SLOTS.length; i++) {
            stacks[i] = player.getEquipment(SLOTS[i]);
        }
        return stacks;
    }

    /** 두 스냅샷이 같은지 비교 (아이템 종류 + 데이터 기준, 수량 무시). */
    public static boolean same(ItemStack[] a, ItemStack[] b) {
        if (a.length != b.length) return false;
        for (int i = 0; i < a.length; i++) {
            if (!a[i].isSimilar(b[i])) return false;
        }
        return true;
    }

    public static String encode(ItemStack[] stacks) {
        CompoundBinaryTag.Builder builder = CompoundBinaryTag.builder();
        for (int i = 0; i < SLOTS.length; i++) {
            builder.put(KEYS[i], stacks[i].toItemNBT());
        }
        String payload = encode(builder);
        if (payload.length() <= MAX_PAYLOAD_CHARS) return payload;
        // 극단적으로 큰 아이템(거대한 책/로어 등)은 데이터 컴포넌트를 버리고
        // 재료만 남겨 writeUTF 한도를 지킨다 (신고 저장 실패 방지).
        CompoundBinaryTag.Builder stripped = CompoundBinaryTag.builder();
        for (int i = 0; i < SLOTS.length; i++) {
            ItemStack item = stacks[i];
            if (item.material() != net.minestom.server.item.Material.AIR) {
                item = ItemStack.builder(item.material()).amount(1).build();
            }
            stripped.put(KEYS[i], item.toItemNBT());
        }
        return encode(stripped);
    }

    private static String encode(CompoundBinaryTag.Builder builder) {
        try {
            ByteArrayOutputStream buffer = new ByteArrayOutputStream(256);
            BinaryTagIO.writer().write(builder.build(), buffer);
            return Base64.getEncoder().encodeToString(buffer.toByteArray());
        } catch (IOException impossible) {
            throw new IllegalStateException("Equipment NBT encode failed", impossible);
        }
    }

    public static ItemStack[] decode(String payload) {
        byte[] bytes = Base64.getDecoder().decode(payload);
        try {
            CompoundBinaryTag tag = BinaryTagIO.reader().read(new ByteArrayInputStream(bytes));
            ItemStack[] stacks = new ItemStack[SLOTS.length];
            for (int i = 0; i < SLOTS.length; i++) {
                stacks[i] = ItemStack.fromItemNBT(tag.getCompound(KEYS[i]));
            }
            return stacks;
        } catch (IOException failure) {
            throw new IllegalArgumentException("Invalid equipment payload", failure);
        }
    }
}
