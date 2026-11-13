package com.meteus.gui;

import com.meteus.listener.ChatPromptListener;
import com.meteus.social.FriendService;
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
import java.util.List;
import java.util.UUID;

/**
 * 친구 추가 화면.
 *
 * <p>"모루 창에 닉네임 입력" 대신 두 가지 경로를 제공한다.</p>
 * <ol>
 *   <li><b>접속 중인 플레이어를 머리로 클릭</b> — 닉네임을 직접 타이핑하지 않아도 되므로 오타가 없다.</li>
 *   <li><b>직접 입력</b> — 채팅 입력창으로 닉네임을 받아 요청한다(오프라인 유저 포함).</li>
 * </ol>
 *
 * <p>모루 GUI 는 서버가 만든 커스텀 인벤토리에서 입력 텍스트를 안정적으로 읽을 수 없어
 * (실제 모루 블록 메뉴가 아니면 rename 텍스트 API 가 동작하지 않음) 같은 목적을
 * 더 확실하게 달성하는 방식으로 대체했다.</p>
 */
public final class FriendAddMenu extends Menu {

    private static final int SLOT_MANUAL = 45;
    private static final int SLOT_BACK = 49;
    private static final int SLOT_CLOSE = 53;
    private static final int MAX_ENTRIES = 45;

    private final SocialServices services;
    private final Player player;
    private final List<Target> targets;

    private record Target(UUID uuid, String name) {}

    public FriendAddMenu(SocialServices services, Player player) {
        this.services = services;
        this.player = player;
        this.targets = collectTargets();

        this.inventory = Bukkit.createInventory((InventoryHolder) this, 54,
                Text.mini("<dark_gray>[ <green><bold>친구 추가</bold></green> <dark_gray>]"));

        for (int i = 0; i < 54; i++) this.inventory.setItem(i, MenuStyle.pane());
        render();
    }

    private List<Target> collectTargets() {
        UUID me = player.getUniqueId();
        List<Target> out = new ArrayList<>();
        for (Player other : Bukkit.getOnlinePlayers()) {
            if (other.equals(player)) continue;
            UUID id = other.getUniqueId();
            if (services.friends().areFriends(me, id)) continue;
            if (services.friends().isBlockedEither(me, id)) continue;
            out.add(new Target(id, other.getName()));
        }
        out.sort(Comparator.comparing(Target::name, String.CASE_INSENSITIVE_ORDER));
        if (out.size() > MAX_ENTRIES) out = out.subList(0, MAX_ENTRIES);
        return out;
    }

    private void render() {
        if (targets.isEmpty()) {
            inventory.setItem(22, SocialIcons.icon(Material.PAPER,
                    "<gray><bold>요청을 보낼 수 있는 플레이어가 없습니다</bold></gray>",
                    MenuStyle.SEP_SHORT,
                    "<gray>모두 이미 친구이거나 차단 상태입니다.</gray>",
                    "<gray>직접 입력으로 오프라인 유저에게 요청할 수 있습니다.</gray>"));
        } else {
            for (int i = 0; i < targets.size(); i++) {
                Target t = targets.get(i);
                List<String> lore = new ArrayList<>();
                lore.add(MenuStyle.SEP_SHORT);
                lore.add("<gray>친구 수 <white>" + services.friends().friendCount(t.uuid()) + "</white>명</gray>");
                lore.add(MenuStyle.SEP_SHORT);
                lore.add("<green>클릭</green> <gray>— 친구 요청 보내기</gray>");
                inventory.setItem(i, SocialIcons.head(t.uuid(), t.name(), true, lore));
            }
        }

        inventory.setItem(SLOT_MANUAL, SocialIcons.icon(Material.WRITABLE_BOOK,
                "<yellow><bold>닉네임 직접 입력</bold></yellow>",
                MenuStyle.SEP_SHORT,
                "<gray>채팅창에 닉네임을 입력하면</gray>",
                "<gray>해당 플레이어에게 요청을 보냅니다.</gray>",
                "<dark_gray>오프라인 유저도 보낼 수 있습니다.</dark_gray>",
                MenuStyle.SEP_SHORT,
                "<yellow>클릭하여 입력 시작</yellow>"));
        inventory.setItem(SLOT_BACK, SocialIcons.icon(Material.ARROW,
                "<white><bold>◀ 친구 목록으로</bold></white>",
                "<gray>이전 화면으로 돌아갑니다.</gray>"));
        inventory.setItem(SLOT_CLOSE, SocialIcons.icon(Material.BARRIER,
                "<red><bold>닫기</bold></red>",
                "<gray>메뉴를 닫습니다.</gray>"));
    }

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
            FriendMenu.open(services, player);
            player.playSound(player, Sound.UI_BUTTON_CLICK, 0.8f, 1.2f);
            return;
        }
        if (slot == SLOT_MANUAL) {
            player.closeInventory();
            ChatPromptListener.prompt(player,
                    "<yellow>친구로 추가할 플레이어의 닉네임을 입력하세요.</yellow>",
                    input -> {
                        if (!player.isOnline()) return;
                        FriendService.Outcome outcome = services.friends().request(player, input);
                        player.sendMessage(SocialText.friend(describe(outcome)));
                        player.playSound(player,
                                outcome.success() ? Sound.ENTITY_ITEM_PICKUP : Sound.ENTITY_VILLAGER_NO,
                                0.7f, 1.2f);
                        FriendMenu.open(services, player);
                    },
                    () -> {
                        if (player.isOnline()) FriendMenu.open(services, player);
                    });
            return;
        }

        if (slot >= 0 && slot < targets.size()) {
            Target t = targets.get(slot);
            FriendService.Outcome outcome = services.friends().requestTo(player, t.uuid(), t.name());
            player.sendMessage(SocialText.friend(describe(outcome)));
            player.playSound(player, outcome.success() ? Sound.ENTITY_ITEM_PICKUP : Sound.ENTITY_VILLAGER_NO,
                    0.7f, 1.2f);
            Bukkit.getScheduler().runTask(services.plugin(), () -> {
                if (player.isOnline()) FriendMenu.open(services, player);
            });
        }
    }

    public static String describe(FriendService.Outcome outcome) {
        String name = Text.escape(outcome.target() == null ? "" : outcome.target());
        return switch (outcome.status()) {
            case OK -> "<white>" + name + "</white><gray>님에게 친구 요청을 보냈습니다.</gray>";
            case MUTUAL -> "<white>" + name + "</white><gray>님과 친구가 되었습니다!</gray>";
            case SELF -> "<red>자기 자신에게는 요청을 보낼 수 없습니다.</red>";
            case NOT_FOUND -> "<red>해당 닉네임의 플레이어를 찾을 수 없습니다.</red>";
            case ALREADY_FRIENDS -> "<gray>이미 친구인 플레이어입니다.</gray>";
            case BLOCKED -> "<red>차단 관계인 플레이어에게는 요청을 보낼 수 없습니다.</red>";
            case ALREADY_REQUESTED -> "<gray>이미 요청을 보낸 상태입니다.</gray>";
            case NO_REQUEST -> "<red>대기 중인 요청이 없습니다.</red>";
            case FRIEND_LIMIT -> "<red>친구 목록이 가득 찼습니다.</red>";
            case REQUEST_LIMIT -> "<red>보낸 요청이 너무 많습니다. 응답을 기다려 주세요.</red>";
            case NOT_BLOCKED -> "<gray>차단 상태가 아닙니다.</gray>";
        };
    }
}
