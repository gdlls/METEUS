package com.meteus.gui;

import com.meteus.battle.BattleMode;
import com.meteus.battle.PartyBattleService;
import com.meteus.kit.Kit;
import com.meteus.social.Party;
import com.meteus.social.SocialServices;
import com.meteus.social.SocialText;
import com.meteus.util.Text;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.Sound;
import org.bukkit.entity.Player;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.inventory.InventoryHolder;
import org.bukkit.inventory.ItemStack;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;

/**
 * 파티 배틀 선택 화면.
 *
 * <p>모드 → (리그면 팀 인원) → 킷 → (대항전이면 상대 파티장) 순서로 고르게 한다.
 * 단계가 바뀌어도 같은 인벤토리를 다시 그리므로 화면이 깜빡이지 않는다.</p>
 */
public final class PartyBattleMenu extends Menu {

    private enum Stage { MODE, TEAM_SIZE, KIT, TARGET }

    private static final int SLOT_BACK = 0;
    private static final int SLOT_HEADER = 4;
    private static final int SLOT_CLOSE = 8;
    private static final int[] ENTRY_SLOTS = {
            10, 11, 12, 13, 14, 15, 16,
            19, 20, 21, 22, 23, 24, 25,
            28, 29, 30, 31, 32, 33, 34,
            37, 38, 39, 40, 41, 42, 43
    };

    private final SocialServices services;
    private final Player player;
    private Stage stage = Stage.MODE;
    private BattleMode mode;
    private int teamSize = 2;
    private Kit selectedKit;

    /** 아이콘을 실제로 올려 둔 슬롯 → 그 칸의 선택 값. ENTRY_SLOTS 순서와 무관하다. */
    private final Map<Integer, Object> slotTargets = new HashMap<>();

    public PartyBattleMenu(SocialServices services, Player player) {
        this.services = services;
        this.player = player;
        this.inventory = Bukkit.createInventory((InventoryHolder) this, 54,
                Text.mini("<dark_gray>[ <gold><bold>파티 배틀</bold></gold> <dark_gray>]"));
        render();
    }

    // ------------------------------------------------------------------
    // 렌더링
    // ------------------------------------------------------------------

    private void render() {
        for (int i = 0; i < 54; i++) this.inventory.setItem(i, MenuStyle.pane());
        slotTargets.clear();

        inventory.setItem(SLOT_BACK, SocialIcons.icon(Material.ARROW,
                "<white><bold>◀ 뒤로</bold></white>",
                "<gray>" + (stage == Stage.MODE ? "파티 메뉴로 돌아갑니다." : "이전 단계로 돌아갑니다.") + "</gray>"));
        inventory.setItem(SLOT_CLOSE, SocialIcons.icon(Material.BARRIER,
                "<red><bold>닫기</bold></red>", "<gray>메뉴를 닫습니다.</gray>"));

        switch (stage) {
            case MODE -> renderMode();
            case TEAM_SIZE -> renderTeamSize();
            case KIT -> renderKits();
            case TARGET -> renderTargets();
        }
    }

    private void renderMode() {
        inventory.setItem(SLOT_HEADER, SocialIcons.icon(Material.DIAMOND_SWORD,
                "<gold><bold>배틀 모드 선택</bold></gold>",
                MenuStyle.SEP_SHORT,
                "<gray>파티 인원으로 즐기는 3가지 전투 방식.</gray>"));

        slotTargets.put(20, BattleMode.RANDOM);
        inventory.setItem(20, SocialIcons.icon(Material.DIAMOND_SWORD,
                "<gold><bold>" + BattleMode.RANDOM.label() + "</bold></gold>",
                MenuStyle.SEP_SHORT,
                "<gray>같은 파티를 무작위로 <white>절반씩</white> 갈라</gray>",
                "<gray>단판으로 붙습니다.</gray>",
                "<dark_gray>최소 인원 2명 · 온라인 파티원 자동 참가</dark_gray>",
                MenuStyle.SEP_SHORT,
                "<green>클릭하여 킷 선택</green>"));

        slotTargets.put(22, BattleMode.VERSUS);
        inventory.setItem(22, SocialIcons.icon(Material.CROSSBOW,
                "<gold><bold>" + BattleMode.VERSUS.label() + "</bold></gold>",
                MenuStyle.SEP_SHORT,
                "<gray>다른 파티에 도전장을 보내</gray>",
                "<gray>파티 대 파티로 겨룹니다.</gray>",
                "<dark_gray>상대 파티장이 수락하면 시작</dark_gray>",
                MenuStyle.SEP_SHORT,
                "<green>클릭하여 킷 선택</green>"));

        slotTargets.put(24, BattleMode.LEAGUE);
        inventory.setItem(24, SocialIcons.icon(Material.GOLDEN_HELMET,
                "<gold><bold>" + BattleMode.LEAGUE.label() + "</bold></gold>",
                MenuStyle.SEP_SHORT,
                "<gray>파티를 여러 팀으로 나눠</gray>",
                "<gray>모든 팀이 서로 한 번씩 붙는</gray>",
                "<gray>풀리그를 진행합니다.</gray>",
                "<dark_gray>순위표 · 부전승 · 우승 발표</dark_gray>",
                MenuStyle.SEP_SHORT,
                "<green>클릭하여 팀 인원 선택</green>"));
    }

    private void renderTeamSize() {
        inventory.setItem(SLOT_HEADER, SocialIcons.icon(Material.GOLDEN_HELMET,
                "<gold><bold>팀당 인원 선택</bold></gold>",
                MenuStyle.SEP_SHORT,
                "<gray>팀 하나에 몇 명씩 넣을지 고릅니다.</gray>",
                "<dark_gray>남는 인원은 마지막 팀에 합류합니다.</dark_gray>"));

        Party party = services.parties().partyOf(player);
        int online = party == null ? 0 : party.onlineCount();
        int max = Math.min(4, services.config().battleMaxTeamSize());
        int slot = 19;
        for (int size = 1; size <= max; size++) {
            slotTargets.put(slot, size);
            int teams = (online + size - 1) / Math.max(1, size);
            List<String> lore = new ArrayList<>();
            lore.add(MenuStyle.SEP_SHORT);
            lore.add("<gray>예상 팀 수 <white>" + Math.max(1, teams) + "</white>개</gray>");
            lore.add("<gray>예상 경기 수 <white>"
                    + (teams >= 2 ? teams * (teams - 1) / 2 : 0) + "</white>경기</gray>");
            lore.add("<dark_gray>현재 접속 파티원 " + online + "명</dark_gray>");
            lore.add(MenuStyle.SEP_SHORT);
            lore.add(teams >= 2 ? "<green>클릭하여 선택</green>" : "<red>인원이 부족합니다 (최소 2팀)</red>");
            inventory.setItem(slot, SocialIcons.icon(size == 1 ? Material.IRON_SWORD : Material.IRON_HELMET,
                    "<yellow><bold>" + size + "인 팀</bold></yellow>", lore));
            slot += 2;
        }
    }

    private void renderKits() {
        inventory.setItem(SLOT_HEADER, SocialIcons.icon(Material.CHEST,
                "<gold><bold>킷 선택</bold></gold>",
                MenuStyle.SEP_SHORT,
                "<gray>모드: <white>" + (mode == null ? "-" : mode.label()) + "</white></gray>"
                        + (mode == BattleMode.LEAGUE
                            ? "<gray>팀당 <white>" + teamSize + "명</white></gray>" : ""),
                "<gray>모든 참가자에게 이 킷의 장비가 지급됩니다.</gray>"));

        List<Kit> kits = new ArrayList<>(services.kits().getKits());
        kits.sort(Comparator.comparing(k -> k.displayName() == null ? k.id() : k.displayName(),
                String.CASE_INSENSITIVE_ORDER));

        int shown = 0;
        for (Kit kit : kits) {
            if (shown >= ENTRY_SLOTS.length) break;
            slotTargets.put(ENTRY_SLOTS[shown], kit);
            List<String> lore = new ArrayList<>();
            lore.add(MenuStyle.SEP_SHORT);
            lore.add("<gray>킷 ID <dark_gray>" + Text.escape(kit.id()) + "</dark_gray>");
            lore.add("<gray>전장 <white>" + (kit.requiresIsolation() ? "격리 아레나" : "개방 아레나") + "</white>");
            if (kit.isUndying()) lore.add("<yellow>탈락 판정: 링아웃</yellow>");
            lore.add(MenuStyle.SEP_SHORT);
            lore.add("<green>클릭하여 선택</green>");
            inventory.setItem(ENTRY_SLOTS[shown], SocialIcons.icon(kit.icon(),
                    "<white><bold>" + Text.escape(kit.displayName()) + "</bold></white>", lore));
            shown++;
        }
        if (shown == 0) {
            inventory.setItem(22, SocialIcons.icon(Material.PAPER,
                    "<red><bold>사용할 수 있는 킷이 없습니다</bold></red>"));
        }
    }

    private void renderTargets() {
        inventory.setItem(SLOT_HEADER, SocialIcons.icon(Material.CROSSBOW,
                "<gold><bold>도전할 파티 선택</bold></gold>",
                MenuStyle.SEP_SHORT,
                "<gray>킷: <yellow>" + (selectedKit == null ? "-" : Text.escape(selectedKit.displayName()))
                        + "</yellow></gray>",
                "<dark_gray>온라인 상태인 파티장만 표시됩니다.</dark_gray>"));

        List<Player> leaders = new ArrayList<>();
        for (Player other : Bukkit.getOnlinePlayers()) {
            if (other.equals(player)) continue;
            Party p = services.parties().partyOf(other);
            if (p == null || !p.isLeader(other.getUniqueId())) continue;
            if (p.id().equals(ownPartyId())) continue;
            if (services.battle() != null && services.battle().isInBattle(other)) continue;
            leaders.add(other);
        }
        leaders.sort(Comparator.comparing(Player::getName, String.CASE_INSENSITIVE_ORDER));

        if (leaders.isEmpty()) {
            inventory.setItem(22, SocialIcons.icon(Material.PAPER,
                    "<gray><bold>도전할 파티가 없습니다</bold></gray>",
                    MenuStyle.SEP_SHORT,
                    "<gray>상대 파티장이 접속 중이어야 합니다.</gray>"));
            return;
        }
        int shown = 0;
        for (Player leader : leaders) {
            if (shown >= ENTRY_SLOTS.length) break;
            Party p = services.parties().partyOf(leader);
            slotTargets.put(ENTRY_SLOTS[shown], leader.getUniqueId());
            List<String> lore = new ArrayList<>();
            lore.add(MenuStyle.SEP_SHORT);
            lore.add("<gray>인원 <white>" + (p == null ? 0 : p.onlineCount()) + "</white>명 접속</gray>");
            lore.add("<gray>파티 공개 여부 <white>" + (p != null && p.isOpen() ? "공개" : "비공개") + "</white></gray>");
            lore.add(MenuStyle.SEP_SHORT);
            lore.add("<gold>클릭하여 도전장 발송</gold>");
            inventory.setItem(ENTRY_SLOTS[shown], SocialIcons.head(leader.getUniqueId(), leader.getName(),
                    true, lore));
            shown++;
        }
    }

    private UUID ownPartyId() {
        Party p = services.parties().partyOf(player);
        return p == null ? null : p.id();
    }

    // ------------------------------------------------------------------
    // 클릭
    // ------------------------------------------------------------------

    @Override
    public void onClick(InventoryClickEvent event) {
        event.setCancelled(true);
        if (event.getClickedInventory() != inventory) return;
        int slot = event.getRawSlot();

        if (slot == SLOT_CLOSE) {
            player.closeInventory();
            player.playSound(player, Sound.UI_BUTTON_CLICK, 0.8f, 1f);
            return;
        }
        if (slot == SLOT_BACK) {
            back();
            return;
        }

        Object target = slotTargets.get(slot);
        if (target == null) return;

        switch (stage) {
            case MODE -> {
                if (!(target instanceof BattleMode chosen)) return;
                mode = chosen;
                player.playSound(player, Sound.UI_BUTTON_CLICK, 0.8f, 1.2f);
                stage = chosen == BattleMode.LEAGUE ? Stage.TEAM_SIZE : Stage.KIT;
                render();
            }
            case TEAM_SIZE -> {
                if (!(target instanceof Integer size)) return;
                teamSize = size;
                player.playSound(player, Sound.UI_BUTTON_CLICK, 0.8f, 1.2f);
                stage = Stage.KIT;
                render();
            }
            case KIT -> {
                if (!(target instanceof Kit kit)) return;
                selectedKit = kit;
                player.playSound(player, Sound.UI_BUTTON_CLICK, 0.8f, 1.3f);
                if (mode == BattleMode.VERSUS) {
                    stage = Stage.TARGET;
                    render();
                } else {
                    startBattle(kit);
                }
            }
            case TARGET -> {
                if (!(target instanceof UUID targetId) || selectedKit == null) return;
                Player leader = Bukkit.getPlayer(targetId);
                if (leader == null) {
                    player.sendMessage(SocialText.battle("<red>상대가 접속을 종료했습니다.</red>"));
                    render();
                    return;
                }
                PartyBattleService.StartResult result =
                        services.battle().challenge(player, leader.getName(), selectedKit);
                player.sendMessage(SocialText.battle(describe(result, leader.getName())));
                if (result == PartyBattleService.StartResult.OK) {
                    player.playSound(player, Sound.BLOCK_ANVIL_LAND, 0.7f, 1.2f);
                    player.closeInventory();
                } else {
                    player.playSound(player, Sound.ENTITY_VILLAGER_NO, 0.7f, 1f);
                    render();
                }
            }
        }
    }

    private void startBattle(Kit kit) {
        PartyBattleService battle = services.battle();
        if (battle == null) {
            player.sendMessage(SocialText.battle("<red>파티 배틀이 비활성화되어 있습니다.</red>"));
            return;
        }
        PartyBattleService.StartResult result = mode == BattleMode.LEAGUE
                ? battle.startLeague(player, teamSize, kit)
                : battle.startRandom(player, kit);
        player.sendMessage(SocialText.battle(describe(result, null)));
        if (result == PartyBattleService.StartResult.OK) {
            player.playSound(player, Sound.ENTITY_ENDER_DRAGON_AMBIENT, 0.7f, 1.4f);
            player.closeInventory();
        } else {
            player.playSound(player, Sound.ENTITY_VILLAGER_NO, 0.7f, 1f);
            render();
        }
    }

    private void back() {
        switch (stage) {
            case MODE -> {
                new PartyMenu(services, player).open(player);
                return;
            }
            case TEAM_SIZE -> stage = Stage.MODE;
            case TARGET -> stage = Stage.KIT;
            case KIT -> stage = mode == BattleMode.LEAGUE ? Stage.TEAM_SIZE : Stage.MODE;
        }
        player.playSound(player, Sound.UI_BUTTON_CLICK, 0.7f, 1f);
        render();
    }

    public static String describe(PartyBattleService.StartResult result, String target) {
        String name = Text.escape(target == null ? "" : target);
        return switch (result) {
            case OK -> target == null
                    ? "<gold><bold>배틀을 시작합니다!</bold></gold> <gray>아레나로 이동합니다.</gray>"
                    : "<white>" + name + "</white><gray>님에게 도전장을 보냈습니다.</gray>";
            case DISABLED -> "<red>파티 배틀이 비활성화되어 있습니다.</red>";
            case NOT_IN_PARTY -> "<red>먼저 파티를 만들거나 참가하세요.</red>";
            case NOT_LEADER -> "<red>파티 배틀은 파티장만 시작할 수 있습니다.</red>";
            case NOT_ENOUGH_MEMBERS -> "<red>출전 인원이 부족합니다. (최소 2명)</red>";
            case ALREADY_IN_BATTLE -> "<red>이미 배틀에 참가 중입니다.</red>";
            case BUSY -> "<red>1v1 전투 중에는 배틀을 시작할 수 없습니다.</red>";
            case KIT_NOT_FOUND -> "<red>해당 킷을 찾을 수 없습니다.</red>";
            case NO_TARGET -> "<red>대상 파티를 찾을 수 없습니다.</red>";
            case TARGET_NOT_LEADER -> "<red>상대 파티장에게만 도전할 수 있습니다.</red>";
            case TOO_MANY_TEAMS -> "<red>팀이 너무 많습니다. 인원을 줄여 주세요.</red>";
            case SELF -> "<red>자기 자신과는 대전할 수 없습니다.</red>";
            case NO_CHALLENGE -> "<red>대기 중인 도전장이 없습니다.</red>";
            case BLOCKED -> "<red>차단 관계인 플레이어에게는 도전장을 보낼 수 없습니다.</red>";
        };
    }
}
