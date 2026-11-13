package com.meteus.gui;

import com.meteus.game.DuelSettings;
import com.meteus.kit.Kit;
import com.meteus.util.Messages;
import com.meteus.util.Text;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.Sound;
import org.bukkit.enchantments.Enchantment;
import org.bukkit.entity.Player;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.inventory.ItemFlag;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.ItemMeta;
import org.bukkit.inventory.meta.SkullMeta;

import java.util.ArrayList;
import java.util.List;

public final class DuelSettingsMenu extends Menu {

    private final GuiServices g;
    private final Player challenger;
    private final Player target;
    private DuelSettings settings;
    private int kitPage = 0;

    // Slot layout (54 slots, 6 rows)
    private static final int SLOT_TARGET_INFO = 4;

    // Row 1: Kits (Slots 10-16)
    private static final int[] KIT_SLOTS = {10, 11, 12, 13, 14, 15, 16};

    // Row 2: Combat Settings
    private static final int SLOT_SHOW_HP = 20;
    private static final int SLOT_HUNGER = 21;
    private static final int SLOT_NATURAL_REGEN = 22;
    private static final int SLOT_EXP_ABSORPTION = 23;
    private static final int SLOT_ATTRIBUTE_SWAP = 24;
    private static final int SLOT_SHIELD_STUN = 25;

    // Row 3: Target Wins (Rounds)
    private static final int SLOT_WINS_1 = 29;
    private static final int SLOT_WINS_2 = 30;
    private static final int SLOT_WINS_3 = 31;
    private static final int SLOT_WINS_5 = 32;
    private static final int SLOT_WINS_10 = 33;
    private static final int SLOT_WINS_CUSTOM = 35;

    // Row 5: Actions
    private static final int SLOT_CANCEL = 48;
    private static final int SLOT_SEND = 50;

    public DuelSettingsMenu(GuiServices g, Player challenger, Player target) {
        this(g, challenger, target, null);
    }

    public DuelSettingsMenu(GuiServices g, Player challenger, Player target, Kit initialKit) {
        this.g = g;
        this.challenger = challenger;
        this.target = target;

        Kit selectedKit = initialKit;
        if (selectedKit == null) {
            selectedKit = g.ffa().getKit(challenger);
        }
        if (selectedKit == null && !g.kitRegistry().getKits().isEmpty()) {
            selectedKit = g.kitRegistry().getKits().iterator().next();
        }

        Kit[] allKits = g.kitRegistry().getKits().toArray(new Kit[0]);
        for (int i = 0; i < allKits.length; i++) {
            if (allKits[i].equals(selectedKit)) {
                this.kitPage = i / KIT_SLOTS.length;
                break;
            }
        }

        int defaultGoal = g.ffa().getDefaultGoal(challenger.getUniqueId());
        this.settings = DuelSettings.fromKit(selectedKit, defaultGoal);
        this.inventory = Bukkit.createInventory(this, 54, Text.mini("<dark_gray>[ <gold><bold>1v1 대결 설정</bold></gold> <gray>- " + target.getName() + "</gray> ]</dark_gray>"));
        build();
    }

    public DuelSettingsMenu(GuiServices g, Player challenger, Player target, DuelSettings settings, int kitPage) {
        this.g = g;
        this.challenger = challenger;
        this.target = target;
        this.settings = settings;
        this.kitPage = kitPage;
        this.inventory = Bukkit.createInventory(this, 54, Text.mini("<dark_gray>[ <gold><bold>1v1 대결 설정</bold></gold> <gray>- " + target.getName() + "</gray> ]</dark_gray>"));
        build();
    }

    private void build() {
        ItemStack filler = filler();
        for (int i = 0; i < inventory.getSize(); i++) inventory.setItem(i, filler);

        // Target info header
        inventory.setItem(SLOT_TARGET_INFO, targetInfoItem());

        // Section headers
        inventory.setItem(18, sectionHeader("<aqua><bold>2. 전투 규칙</bold></aqua>"));
        inventory.setItem(27, sectionHeader("<gold><bold>3. 판수 (승리 기준)</bold></gold>"));
        inventory.setItem(45, sectionHeader("<green><bold>4. 결투 신청</bold></green>"));

        // 1. Kits with pagination
        Kit[] kits = g.kitRegistry().getKits().toArray(new Kit[0]);
        int pageSize = KIT_SLOTS.length;
        int totalPages = Math.max(1, (kits.length + pageSize - 1) / pageSize);
        if (kitPage >= totalPages) kitPage = Math.max(0, totalPages - 1);
        int startIdx = kitPage * pageSize;

        if (kitPage > 0) {
            inventory.setItem(9, pageBtn("<yellow>◀ 이전 킷 (" + kitPage + "/" + totalPages + ")</yellow>"));
        } else {
            inventory.setItem(9, sectionHeader("<yellow><bold>1. 킷 선택</bold></yellow>"));
        }

        if (kitPage < totalPages - 1) {
            inventory.setItem(17, pageBtn("<yellow>다음 킷 ▶ (" + (kitPage + 2) + "/" + totalPages + ")</yellow>"));
        } else {
            inventory.setItem(17, filler);
        }

        for (int i = 0; i < pageSize; i++) {
            int idx = startIdx + i;
            if (idx < kits.length) {
                inventory.setItem(KIT_SLOTS[i], kitItem(kits[idx]));
            } else {
                inventory.setItem(KIT_SLOTS[i], filler);
            }
        }

        // 2. Rules
        inventory.setItem(SLOT_SHOW_HP, ruleItem("HP 표시", settings.showHp(),
                Material.GLISTERING_MELON_SLICE, "액션바에 상대방 체력 표시"));
        inventory.setItem(SLOT_HUNGER, ruleItem("배고픔 고정", settings.hungerLocked(),
                Material.COOKED_BEEF, "허기가 닳지 않도록 고정"));
        inventory.setItem(SLOT_NATURAL_REGEN, ruleItem("자연 재생", settings.naturalRegen(),
                Material.GOLDEN_APPLE, "포만감으로 인한 체력 자연 회복"));
        inventory.setItem(SLOT_EXP_ABSORPTION, ruleItem("빠른 경험치 흡수", settings.expAbsorption(),
                Material.EXPERIENCE_BOTTLE, "경험치 병 즉시 충전 및 수선 수리"));
        inventory.setItem(SLOT_ATTRIBUTE_SWAP, ruleItem("속성스왑", settings.attributeSwap(),
                Material.IRON_SWORD, "무기 스왑 시 공격 쿨다운 게이지 보존"));
        inventory.setItem(SLOT_SHIELD_STUN, ruleItem("방패스턴", settings.shieldStun(),
                Material.SHIELD, "방패 피격 시 무적 틱(i-frame) 스킵"));

        // 3. Rounds (First to X Wins)
        inventory.setItem(SLOT_WINS_1, roundItem(1, "1선승 (단판)"));
        inventory.setItem(SLOT_WINS_2, roundItem(2, "2선승 (3판 2선승)"));
        inventory.setItem(SLOT_WINS_3, roundItem(3, "3선승 (5판 3선승)"));
        inventory.setItem(SLOT_WINS_5, roundItem(5, "5선승 (9판 5선승)"));
        inventory.setItem(SLOT_WINS_10, roundItem(10, "10선승 (최대)"));

        int currentGoal = settings.targetWins();
        int defGoal = g.ffa().getDefaultGoal(challenger.getUniqueId());
        int customGoal = (currentGoal != 1 && currentGoal != 2 && currentGoal != 3 && currentGoal != 5 && currentGoal != 10)
                ? currentGoal
                : ((defGoal != 1 && defGoal != 2 && defGoal != 3 && defGoal != 5 && defGoal != 10) ? defGoal : 0);

        if (customGoal > 0) {
            inventory.setItem(SLOT_WINS_CUSTOM, customRoundItem(customGoal));
        } else {
            inventory.setItem(SLOT_WINS_CUSTOM, customPromptItem());
        }

        // 4. Actions
        inventory.setItem(SLOT_CANCEL, cancelItem());
        inventory.setItem(SLOT_SEND, sendItem());
    }

    private ItemStack targetInfoItem() {
        ItemStack item = ItemStack.of(Material.PLAYER_HEAD);
        item.editMeta(SkullMeta.class, meta -> {
            meta.setOwningPlayer(target);
            meta.displayName(Text.item("<gold><bold>대결 상대: " + target.getName() + "</bold></gold>"));
            meta.lore(Text.lore(
                    "<gray>핑: <green>" + target.getPing() + "ms</green></gray>",
                    "<gray>선택한 설정으로 1v1 대결을 신청합니다.</gray>"
            ));
        });
        return item;
    }

    /** 킷 선택 버튼. 표시 이름의 {@code <} 와 {@code \} 는 태그가 되지 않는다. */
    public static Component kitChoiceTitle(boolean selected, String displayName) {
        String name = Text.escape(displayName);
        return Text.item(selected
                ? "<green><bold>✔ " + name + "</bold></green>"
                : "<yellow>" + name + "</yellow>");
    }

    /** 킷 기본 설정 한 줄. 색 이름과 표시 이름은 글자로 남긴다. */
    public static Component kitDefaultLine(String colorText, String displayName) {
        return Text.item("<gray>기본 설정: " + Text.escape(colorText) + Text.escape(displayName) + "</gray>");
    }

    /** 신청 버튼의 킷 줄. 표시 이름은 글자로 남긴다. */
    public static Component sendKitLine(String displayName) {
        return Text.item("<gray>킷: <yellow>" + Text.escape(displayName) + "</yellow></gray>");
    }

    private ItemStack kitItem(Kit kit) {
        boolean selected = settings.kit() != null && settings.kit().equals(kit);
        ItemStack item = ItemStack.of(kit.icon());
        item.editMeta(meta -> {
            meta.displayName(kitChoiceTitle(selected, kit.displayName()));
            List<Component> lore = new ArrayList<>();
            lore.add(Text.item("<dark_gray>------------------------</dark_gray>"));
            lore.add(kitDefaultLine(kit.color() == null ? "" : kit.color().toString(), kit.displayName()));
            if (selected) {
                lore.add(Text.item("<green><bold>[ 현재 선택됨 ]</bold></green>"));
                meta.addEnchant(Enchantment.UNBREAKING, 1, true);
                meta.addItemFlags(ItemFlag.HIDE_ENCHANTS);
            } else {
                lore.add(Text.item("<yellow>▶ 클릭하여 이 킷으로 선택</yellow>"));
            }
            lore.add(Text.item("<dark_gray>------------------------</dark_gray>"));
            meta.lore(lore);
            meta.addItemFlags(ItemFlag.values());
        });
        return item;
    }

    private ItemStack ruleItem(String name, boolean enabled, Material mat, String desc) {
        ItemStack item = ItemStack.of(mat);
        item.editMeta(meta -> {
            meta.displayName(Text.item(enabled
                    ? "<green><bold>[ON] " + name + "</bold></green>"
                    : "<red><bold>[OFF] " + name + "</bold></red>"));
            List<String> lore = new ArrayList<>();
            lore.add("<gray>" + desc + "</gray>");
            lore.add("");
            lore.add("<gray>현재 상태: " + (enabled ? "<green><bold>활성화 (ON)</bold></green>" : "<red><bold>비활성화 (OFF)</bold></red>") + "</gray>");
            lore.add("<yellow>▶ 클릭하여 On/Off 토글</yellow>");
            if (enabled) {
                meta.addEnchant(Enchantment.UNBREAKING, 1, true);
                meta.addItemFlags(ItemFlag.HIDE_ENCHANTS);
            }
            meta.addItemFlags(ItemFlag.values());
            meta.lore(Text.lore(lore.toArray(new String[0])));
        });
        return item;
    }

    private ItemStack roundItem(int wins, String label) {
        boolean selected = settings.targetWins() == wins;
        ItemStack item = ItemStack.of(selected ? Material.EMERALD : Material.LAPIS_LAZULI, wins);
        item.editMeta(meta -> {
            meta.displayName(Text.item(selected
                    ? "<green><bold>✔ " + label + "</bold></green>"
                    : "<white>" + label + "</white>"));
            List<String> lore = new ArrayList<>();
            lore.add("<gray>먼저 <yellow><bold>" + wins + "승</bold></yellow>을 달성하는 플레이어가 승리합니다.</gray>");
            lore.add("");
            if (selected) {
                lore.add("<green><bold>[ 현재 선택됨 ]</bold></green>");
                meta.addEnchant(Enchantment.UNBREAKING, 1, true);
                meta.addItemFlags(ItemFlag.HIDE_ENCHANTS);
            } else {
                lore.add("<yellow>▶ 클릭하여 " + wins + "선승 선택</yellow>");
            }
            meta.addItemFlags(ItemFlag.values());
            meta.lore(Text.lore(lore.toArray(new String[0])));
        });
        return item;
    }

    private ItemStack customRoundItem(int wins) {
        boolean selected = settings.targetWins() == wins;
        ItemStack item = ItemStack.of(selected ? Material.EMERALD : Material.LAPIS_LAZULI, wins);
        item.editMeta(meta -> {
            meta.displayName(Text.item((selected ? "<green><bold>✔ " : "<gold><bold>") + wins + "선승 (설정값)</bold>"));
            List<String> lore = new ArrayList<>();
            lore.add("<gray>먼저 <yellow><bold>" + wins + "승</bold></yellow>을 달성하는 플레이어가 승리합니다.</gray>");
            lore.add("");
            if (selected) {
                lore.add("<green><bold>[ 현재 선택됨 ]</bold></green>");
                meta.addEnchant(Enchantment.UNBREAKING, 1, true);
                meta.addItemFlags(ItemFlag.HIDE_ENCHANTS);
                lore.add("<yellow>▶ 클릭: 다른 목표 승수 직접 입력</yellow>");
            } else {
                lore.add("<yellow>▶ 좌클릭: " + wins + "선승 선택</yellow>");
                lore.add("<aqua>▶ 우클릭 / Shift+클릭: 다른 목표 승수 직접 입력</aqua>");
            }
            meta.addItemFlags(ItemFlag.values());
            meta.lore(Text.lore(lore.toArray(new String[0])));
        });
        return item;
    }

    private ItemStack customPromptItem() {
        ItemStack item = ItemStack.of(Material.NAME_TAG);
        item.editMeta(meta -> {
            meta.displayName(Text.item("<gold><bold>[ 🎯 직접 승수 입력 ]</bold></gold>"));
            meta.lore(Text.lore(
                    "<gray>기본 제공되는 1, 2, 3, 5, 10선승 외에</gray>",
                    "<gray>1 ~ 10 사이의 원하는 목표 승수를 직접 입력합니다.</gray>",
                    "",
                    "<yellow>▶ 클릭하여 채팅으로 입력</yellow>"
            ));
        });
        return item;
    }

    private ItemStack cancelItem() {
        ItemStack item = ItemStack.of(Material.RED_CONCRETE);
        item.editMeta(meta -> {
            meta.displayName(Text.item("<red><bold>취소 / 닫기</bold></red>"));
            meta.lore(Text.lore("<gray>대결 신청을 취소하고 메뉴를 닫습니다.</gray>"));
        });
        return item;
    }

    private ItemStack sendItem() {
        ItemStack item = ItemStack.of(Material.LIME_CONCRETE);
        item.editMeta(meta -> {
            meta.displayName(Text.item("<green><bold>⚔ 대결 신청 보내기 ⚔</bold></green>"));
            List<Component> lore = new ArrayList<>();
            lore.add(Text.item("<dark_gray>------------------------</dark_gray>"));
            lore.add(Text.item("<gray>상대: <white>" + target.getName() + "</white></gray>"));
            lore.add(sendKitLine(settings.kit() != null ? settings.kit().displayName() : "없음"));
            lore.add(Text.item("<gray>판수: <gold>" + settings.targetWins() + "선승제</gold></gray>"));
            lore.add(Text.item("<dark_gray>------------------------</dark_gray>"));
            lore.add(Text.item("<gray>HP 표시: " + (settings.showHp() ? "<green>ON" : "<red>OFF") + "</gray>"));
            lore.add(Text.item("<gray>배고픔 고정: " + (settings.hungerLocked() ? "<green>ON" : "<red>OFF") + "</gray>"));
            lore.add(Text.item("<gray>자연 재생: " + (settings.naturalRegen() ? "<green>ON" : "<red>OFF") + "</gray>"));
            lore.add(Text.item("<gray>빠른 경험치: " + (settings.expAbsorption() ? "<green>ON" : "<red>OFF") + "</gray>"));
            lore.add(Text.item("<gray>속성 스왑: " + (settings.attributeSwap() ? "<green>ON" : "<red>OFF") + "</gray>"));
            lore.add(Text.item("<gray>방패 스턴: " + (settings.shieldStun() ? "<green>ON" : "<red>OFF") + "</gray>"));
            lore.add(Text.item("<dark_gray>------------------------</dark_gray>"));
            lore.add(Text.item("<green><bold>▶ 클릭하여 대결 신청 전송!</bold></green>"));
            meta.addEnchant(Enchantment.UNBREAKING, 1, true);
            meta.addItemFlags(ItemFlag.HIDE_ENCHANTS);
            meta.lore(lore);
        });
        return item;
    }

    @Override
    public void onClick(InventoryClickEvent event) {
        event.setCancelled(true);
        if (event.getClickedInventory() != inventory) return;

        int slot = event.getRawSlot();

        // 0. Kit page navigation
        Kit[] kits = g.kitRegistry().getKits().toArray(new Kit[0]);
        int pageSize = KIT_SLOTS.length;
        int totalPages = Math.max(1, (kits.length + pageSize - 1) / pageSize);
        int startIdx = kitPage * pageSize;

        if (slot == 9 && kitPage > 0) {
            kitPage--;
            challenger.playSound(challenger.getLocation(), Sound.UI_BUTTON_CLICK, 0.8f, 1.2f);
            build();
            return;
        }

        if (slot == 17 && kitPage < totalPages - 1) {
            kitPage++;
            challenger.playSound(challenger.getLocation(), Sound.UI_BUTTON_CLICK, 0.8f, 1.2f);
            build();
            return;
        }

        // 1. Kit selection
        for (int i = 0; i < KIT_SLOTS.length; i++) {
            if (KIT_SLOTS[i] == slot) {
                int idx = startIdx + i;
                if (idx < kits.length) {
                    settings = settings.withKit(kits[idx]);
                    challenger.playSound(challenger.getLocation(), Sound.UI_BUTTON_CLICK, 0.8f, 1.2f);
                    build();
                }
                return;
            }
        }

        // 2. Rules
        if (slot == SLOT_SHOW_HP) {
            settings = settings.withShowHp(!settings.showHp());
            playToggleSound();
            build();
            return;
        }
        if (slot == SLOT_HUNGER) {
            settings = settings.withHungerLocked(!settings.hungerLocked());
            playToggleSound();
            build();
            return;
        }
        if (slot == SLOT_NATURAL_REGEN) {
            settings = settings.withNaturalRegen(!settings.naturalRegen());
            playToggleSound();
            build();
            return;
        }
        if (slot == SLOT_EXP_ABSORPTION) {
            settings = settings.withExpAbsorption(!settings.expAbsorption());
            playToggleSound();
            build();
            return;
        }
        if (slot == SLOT_ATTRIBUTE_SWAP) {
            settings = settings.withAttributeSwap(!settings.attributeSwap());
            playToggleSound();
            build();
            return;
        }
        if (slot == SLOT_SHIELD_STUN) {
            settings = settings.withShieldStun(!settings.shieldStun());
            playToggleSound();
            build();
            return;
        }

        // 3. Rounds
        if (slot == SLOT_WINS_1) {
            settings = settings.withTargetWins(1);
            g.ffa().setDefaultGoal(challenger.getUniqueId(), 1);
            playRoundSound();
            build();
            return;
        }
        if (slot == SLOT_WINS_2) {
            settings = settings.withTargetWins(2);
            g.ffa().setDefaultGoal(challenger.getUniqueId(), 2);
            playRoundSound();
            build();
            return;
        }
        if (slot == SLOT_WINS_3) {
            settings = settings.withTargetWins(3);
            g.ffa().setDefaultGoal(challenger.getUniqueId(), 3);
            playRoundSound();
            build();
            return;
        }
        if (slot == SLOT_WINS_5) {
            settings = settings.withTargetWins(5);
            g.ffa().setDefaultGoal(challenger.getUniqueId(), 5);
            playRoundSound();
            build();
            return;
        }
        if (slot == SLOT_WINS_10) {
            settings = settings.withTargetWins(10);
            g.ffa().setDefaultGoal(challenger.getUniqueId(), 10);
            playRoundSound();
            build();
            return;
        }
        if (slot == SLOT_WINS_CUSTOM) {
            int cur = settings.targetWins();
            int def = g.ffa().getDefaultGoal(challenger.getUniqueId());
            boolean curIsCustom = (cur != 1 && cur != 2 && cur != 3 && cur != 5 && cur != 10);
            boolean defIsCustom = (def != 1 && def != 2 && def != 3 && def != 5 && def != 10);
            int targetVal = curIsCustom ? cur : (defIsCustom ? def : 0);

            // 이미 현재 설정된 승수면 좌클릭으로도 즉시 입력창을 열어 편집할 수 있게 한다.
            // 아직 선택되지 않은 커스텀 승수가 있을 때만 좌클릭으로 빠른 선택.
            if (targetVal > 0 && cur != targetVal && !event.isShiftClick() && !event.isRightClick()) {
                settings = settings.withTargetWins(targetVal);
                g.ffa().setDefaultGoal(challenger.getUniqueId(), targetVal);
                playRoundSound();
                build();
                return;
            }
            challenger.closeInventory();
            com.meteus.listener.ChatPromptListener.prompt(challenger, "1v1 목표 승수를 입력하세요 (1 ~ 10):", input -> {
                if (!challenger.isOnline()) return;
                if (!target.isOnline()) {
                    challenger.sendMessage(Text.mini("<red>상대방이 오프라인 상태가 되었습니다.</red>"));
                    return;
                }
                if (g.ffa() != null) {
                    if (g.ffa().isInFight(challenger) || g.ffa().isSpectating(challenger)) {
                        challenger.sendMessage(Text.mini("<red>전투 중이거나 관전 중에는 대결을 설정할 수 없습니다.</red>"));
                        return;
                    }
                    if (g.ffa().isInFight(target) || g.ffa().isSpectating(target) || !g.ffa().isWaitingInHub(target)) {
                        challenger.sendMessage(Messages.playerBusy());
                        return;
                    }
                }
                try {
                    int rounds = Integer.parseInt(input.trim());
                    if (rounds >= 1 && rounds <= 10) {
                        settings = settings.withTargetWins(rounds);
                        g.ffa().setDefaultGoal(challenger.getUniqueId(), rounds);
                        challenger.sendMessage(Text.mini("<green>[!] 1v1 목표 승수가 <gold><bold>" + rounds + "선승제</bold></gold><green>(으)로 설정되었습니다.</green>"));
                        challenger.playSound(challenger.getLocation(), Sound.ENTITY_PLAYER_LEVELUP, 1f, 1.5f);
                    } else {
                        challenger.sendMessage(Text.mini("<red>목표 승수는 1 ~ 10 사이의 정수여야 합니다.</red>"));
                    }
                } catch (NumberFormatException e) {
                    challenger.sendMessage(Text.mini("<red>올바른 숫자를 입력해주세요. 예: 3</red>"));
                }
                if (challenger.isOnline() && target.isOnline()) {
                    new DuelSettingsMenu(g, challenger, target, settings, kitPage).open(challenger);
                }
            }, () -> {
                if (challenger.isOnline() && target.isOnline()) {
                    if (g.ffa() != null) {
                        if (g.ffa().isInFight(challenger) || g.ffa().isSpectating(challenger)
                                || g.ffa().isInFight(target) || g.ffa().isSpectating(target) || !g.ffa().isWaitingInHub(target)) {
                            return;
                        }
                    }
                    new DuelSettingsMenu(g, challenger, target, settings, kitPage).open(challenger);
                }
            });
            return;
        }

        // 4. Cancel
        if (slot == SLOT_CANCEL) {
            challenger.closeInventory();
            challenger.playSound(challenger.getLocation(), Sound.BLOCK_CHEST_CLOSE, 1f, 1f);
            return;
        }

        // 5. Send challenge
        if (slot == SLOT_SEND) {
            challenger.closeInventory();
            g.ffa().sendDuelRequest(challenger, target, settings);
        }
    }

    private void playToggleSound() {
        challenger.playSound(challenger.getLocation(), Sound.BLOCK_LEVER_CLICK, 0.8f, 1.4f);
    }

    private void playRoundSound() {
        challenger.playSound(challenger.getLocation(), Sound.BLOCK_NOTE_BLOCK_PLING, 0.8f, 1.6f);
    }

    private ItemStack pageBtn(String title) {
        ItemStack item = ItemStack.of(Material.ARROW);
        item.editMeta(meta -> {
            meta.displayName(Text.item(title));
            meta.lore(Text.lore("<gray>클릭하여 킷 목록 페이지 이동</gray>"));
        });
        return item;
    }

    private ItemStack sectionHeader(String title) {
        ItemStack item = ItemStack.of(Material.GRAY_DYE);
        item.editMeta(meta -> {
            meta.displayName(Text.item(title));
            meta.setHideTooltip(false);
        });
        return item;
    }

    private ItemStack filler() {
        ItemStack item = ItemStack.of(Material.BLACK_STAINED_GLASS_PANE);
        item.editMeta(meta -> {
            meta.displayName(Component.empty());
            meta.setHideTooltip(true);
        });
        return item;
    }
}
