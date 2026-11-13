package com.meteus.gui;

import com.meteus.listener.ChatPromptListener;
import com.meteus.social.Party;
import com.meteus.social.PartyService;
import com.meteus.social.SocialChatService;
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
import java.util.List;
import java.util.Map;
import java.util.UUID;

/**
 * 파티 메뉴 (6줄).
 *
 * <p>파티에 속해 있으면 파티장·멤버·공개 여부·전용 채팅·배틀 진입을 한 화면에서 처리하고,
 * 속해 있지 않으면 "파티 만들기"와 "공개 파티 목록"을 보여준다.</p>
 *
 * <p>멤버 머리 조작(파티장 전용): 좌클릭 = 파티장 위임, 우클릭 = 추방.</p>
 */
public final class PartyMenu extends Menu {

    private static final int SLOT_FRIENDS = 0;
    private static final int SLOT_CREATE = 4;
    private static final int SLOT_INFO = 4;
    private static final int SLOT_INVITE = 6;
    private static final int SLOT_PUBLIC = 7;
    private static final int SLOT_CLOSE = 8;

    private static final int SLOT_BATTLE = 45;
    private static final int SLOT_PARTY_CHAT = 46;
    private static final int SLOT_FRIEND_CHAT = 47;
    private static final int SLOT_REFRESH = 49;
    private static final int SLOT_LEAVE = 51;
    private static final int SLOT_DISBAND = 53;

    private final SocialServices services;
    private final Player player;
    private final Party party;
    /** 파티에 속하지 않았을 때 보여줄 공개 파티 목록. */
    private final List<Party> openParties;
    /** 멤버 슬롯 순서 → UUID. */
    private final List<UUID> memberOrder = new ArrayList<>();

    public PartyMenu(SocialServices services, Player player) {
        this.services = services;
        this.player = player;
        this.party = services.parties().partyOf(player);
        this.openParties = party == null ? services.parties().openParties(player.getUniqueId()) : List.of();

        this.inventory = Bukkit.createInventory((InventoryHolder) this, 54,
                Text.mini("<dark_gray>[ <#55FFFF><bold>파티</bold></#55FFFF> <dark_gray>| <white>"
                        + Text.escape(player.getName()) + "</white> <dark_gray>]"));

        for (int i = 0; i < 54; i++) this.inventory.setItem(i, MenuStyle.pane());

        if (party == null) renderNoParty();
        else renderParty();
    }

    // ------------------------------------------------------------------
    // 파티 없음
    // ------------------------------------------------------------------

    private void renderNoParty() {
        inventory.setItem(SLOT_FRIENDS, SocialIcons.icon(Material.NAME_TAG,
                "<aqua><bold>친구 메뉴</bold></aqua>",
                "<gray>친구 목록에서도 파티를 만들 수 있습니다.</gray>"));

        inventory.setItem(SLOT_CREATE, SocialIcons.icon(Material.EMERALD,
                "<green><bold>파티 만들기</bold></green>",
                MenuStyle.SEP_SHORT,
                "<gray>새 파티를 만들고 파티장이 됩니다.</gray>",
                "<gray>같은 파티원끼리는 서로 공격할 수 없습니다.</gray>",
                MenuStyle.SEP_SHORT,
                "<green>클릭하여 생성</green>"));

        if (openParties.isEmpty()) {
            inventory.setItem(22, SocialIcons.icon(Material.PAPER,
                    "<gray><bold>참여할 수 있는 공개 파티가 없습니다</bold></gray>",
                    MenuStyle.SEP_SHORT,
                    "<gray>파티를 만들거나, 초대를 기다려 주세요.</gray>"));
        } else {
            int slot = 9;
            for (Party p : openParties) {
                if (slot > 35) break;
                UUID leaderId = p.leaderId();
                String leaderName = p.leaderName();
                List<String> lore = new ArrayList<>();
                lore.add(MenuStyle.SEP_SHORT);
                lore.add("<gray>파티장 <white>" + Text.escape(leaderName) + "</white></gray>");
                lore.add("<gray>인원 <white>" + p.size() + " / " + services.config().partyMaxSize()
                        + "</white></gray>");
                lore.add("<gray>공개 파티 <green>켜짐</green></gray>");
                lore.add(MenuStyle.SEP_SHORT);
                lore.add("<green>클릭</green> <gray>— 이 파티에 참가</gray>");
                inventory.setItem(slot++, SocialIcons.head(leaderId, leaderName,
                        isOnline(leaderId), lore));
            }
        }

        inventory.setItem(SLOT_REFRESH, SocialIcons.icon(Material.COMPASS,
                "<white><bold>새로고침</bold></white>",
                "<gray>공개 파티 목록을 다시 불러옵니다.</gray>"));
        inventory.setItem(SLOT_CLOSE, SocialIcons.icon(Material.BARRIER,
                "<red><bold>닫기</bold></red>", "<gray>메뉴를 닫습니다.</gray>"));
    }

    private static boolean isOnline(UUID uuid) {
        Player p = Bukkit.getPlayer(uuid);
        return p != null && p.isOnline();
    }

    // ------------------------------------------------------------------
    // 파티 있음
    // ------------------------------------------------------------------

    private void renderParty() {
        boolean leader = party.isLeader(player.getUniqueId());

        inventory.setItem(SLOT_FRIENDS, SocialIcons.icon(Material.NAME_TAG,
                "<aqua><bold>친구 메뉴</bold></aqua>",
                "<gray>친구 목록으로 이동합니다.</gray>",
                "<gray>친구 머리를 좌클릭하면 바로 초대됩니다.</gray>"));

        List<String> infoLore = new ArrayList<>();
        infoLore.add(MenuStyle.SEP_SHORT);
        infoLore.add("<gray>파티장 <white>" + Text.escape(party.leaderName()) + "</white></gray>");
        infoLore.add("<gray>인원 <white>" + party.size() + " / " + services.config().partyMaxSize() + "</white></gray>");
        infoLore.add("<gray>접속 <white>" + party.onlineCount() + "</white>명</gray>");
        infoLore.add("<gray>공개 여부 " + (party.isOpen()
                ? "<green>공개</green> <dark_gray>(/파티 참가 " + Text.escape(party.leaderName()) + ")</dark_gray>"
                : "<red>비공개</red>") + "</gray>");
        infoLore.add("<gray>내 역할 " + (leader ? "<gold>파티장</gold>" : "<white>파티원</white>") + "</gray>");
        inventory.setItem(SLOT_INFO, SocialIcons.head(party.leaderId(), party.leaderName(),
                isOnline(party.leaderId()), infoLore));

        inventory.setItem(SLOT_INVITE, SocialIcons.icon(Material.EMERALD,
                "<green><bold>파티원 초대</bold></green>",
                MenuStyle.SEP_SHORT,
                "<gray>닉네임을 입력해 초대를 보냅니다.</gray>",
                "<gray>초대는 </gray><white>" + services.config().partyInviteExpireSeconds()
                        + "초</white><gray> 후 만료됩니다.</gray>",
                MenuStyle.SEP_SHORT,
                leader ? "<green>클릭하여 입력</green>" : "<red>파티장만 사용할 수 있습니다.</red>"));

        inventory.setItem(SLOT_PUBLIC, SocialIcons.icon(party.isOpen() ? Material.LIME_DYE : Material.GRAY_DYE,
                party.isOpen() ? "<green><bold>공개 파티</bold></green>" : "<gray><bold>비공개 파티</bold></gray>",
                MenuStyle.SEP_SHORT,
                "<gray>공개로 바꾸면 초대 없이</gray>",
                "<white>/파티 참가 " + Text.escape(party.leaderName()) + "</white>",
                "<gray>으로 누구나 참가할 수 있습니다.</gray>",
                MenuStyle.SEP_SHORT,
                leader ? "<yellow>클릭하여 전환</yellow>" : "<red>파티장만 변경할 수 있습니다.</red>"));

        // 멤버 목록 (최대 27칸). 파티 상한이 16이라 한 페이지에 모두 들어간다.
        memberOrder.clear();
        int slot = 9;
        Map<UUID, String> names = party.memberNames();
        for (UUID id : names.keySet()) {
            if (slot > 35) break;
            memberOrder.add(id);
            boolean online = isOnline(id);
            boolean isLeader = party.isLeader(id);
            List<String> lore = new ArrayList<>();
            lore.add(MenuStyle.SEP_SHORT);
            lore.add("<gray>상태 " + SocialIcons.onlineTag(online));
            lore.add("<gray>역할 " + (isLeader ? "<gold>파티장</gold>" : "<white>파티원</white>"));
            if (leader && !id.equals(player.getUniqueId())) {
                lore.add(MenuStyle.SEP_SHORT);
                lore.add("<yellow>좌클릭</yellow> <gray>— 파티장 위임</gray>");
                lore.add("<red>우클릭</red> <gray>— 파티에서 추방</gray>");
            }
            inventory.setItem(slot++, SocialIcons.head(id, names.get(id), online, lore));
        }

        inventory.setItem(SLOT_BATTLE, SocialIcons.icon(Material.IRON_SWORD,
                "<gold><bold>파티 배틀</bold></gold>",
                MenuStyle.SEP_SHORT,
                "<gray>파티원끼리 팀을 나눠 싸우거나</gray>",
                "<gray>다른 파티에 도전장을 보냅니다.</gray>",
                MenuStyle.SEP_SHORT,
                leader ? "<gold>클릭하여 전투 메뉴 열기</gold>" : "<red>파티장만 시작할 수 있습니다.</red>"));

        SocialChatService.Channel current = services.chat().channelOf(player);
        inventory.setItem(SLOT_PARTY_CHAT, SocialIcons.icon(Material.PAPER,
                (current == SocialChatService.Channel.PARTY
                        ? "<#55FFFF><bold>파티 채팅</bold></#55FFFF>"
                        : "<gray><bold>파티 채팅</bold></gray>"),
                MenuStyle.SEP_SHORT,
                "<gray>파티원에게만 보이는 채팅입니다.</gray>",
                "<gray>상태 " + SocialIcons.yesNo(current == SocialChatService.Channel.PARTY) + "</gray>",
                MenuStyle.SEP_SHORT,
                "<yellow>클릭하여 켜기/끄기</yellow>"));
        inventory.setItem(SLOT_FRIEND_CHAT, SocialIcons.icon(Material.BOOK,
                (current == SocialChatService.Channel.FRIEND
                        ? "<aqua><bold>친구 채팅</bold></aqua>"
                        : "<gray><bold>친구 채팅</bold></gray>"),
                MenuStyle.SEP_SHORT,
                "<gray>접속 중인 친구에게만 보이는 채팅입니다.</gray>",
                "<gray>상태 " + SocialIcons.yesNo(current == SocialChatService.Channel.FRIEND) + "</gray>",
                MenuStyle.SEP_SHORT,
                "<yellow>클릭하여 켜기/끄기</yellow>"));

        inventory.setItem(SLOT_REFRESH, SocialIcons.icon(Material.COMPASS,
                "<white><bold>새로고침</bold></white>",
                "<gray>파티원 상태를 다시 표시합니다.</gray>"));

        inventory.setItem(SLOT_LEAVE, SocialIcons.icon(Material.RED_BED,
                "<red><bold>파티 나가기</bold></red>",
                MenuStyle.SEP_SHORT,
                leader ? "<red>파티장이 나가면 파티가 해산됩니다.</red>"
                        : "<gray>이 파티에서 나갑니다.</gray>"));

        inventory.setItem(SLOT_DISBAND, leader
                ? SocialIcons.icon(Material.BARRIER,
                    "<dark_red><bold>파티 해산</bold></dark_red>",
                    "<gray>모든 파티원을 내보내고 파티를 없앱니다.</gray>")
                : MenuStyle.pane(Material.GRAY_STAINED_GLASS_PANE));

        inventory.setItem(SLOT_CLOSE, SocialIcons.icon(Material.BARRIER,
                "<red><bold>닫기</bold></red>", "<gray>메뉴를 닫습니다.</gray>"));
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
        if (slot == SLOT_FRIENDS) {
            FriendMenu.open(services, player);
            player.playSound(player, Sound.UI_BUTTON_CLICK, 0.8f, 1.2f);
            return;
        }
        if (party == null) {
            handleNoPartyClick(slot);
            return;
        }
        handlePartyClick(slot, event.isRightClick());
    }

    private void handleNoPartyClick(int slot) {
        if (slot == SLOT_CREATE) {
            PartyService.Outcome out = services.parties().create(player);
            if (out.success() || out.forwarded()) { // METEUS - forwarded: the proxy creates it
                player.closeInventory();
                Bukkit.getScheduler().runTask(services.plugin(), () -> {
                    if (player.isOnline()) openFresh();
                });
            } else {
                player.sendMessage(SocialText.party("<red>파티를 만들지 못했습니다.</red>"));
            }
            return;
        }
        if (slot == SLOT_REFRESH) {
            openFresh();
            player.playSound(player, Sound.UI_BUTTON_CLICK, 0.7f, 1.3f);
            return;
        }
        if (slot >= 9 && slot <= 35) {
            int index = slot - 9;
            if (index < openParties.size()) {
                Party target = openParties.get(index);
                PartyService.Outcome out = services.parties().joinPublic(player, target.leaderName());
                if (out.forwarded()) { // METEUS - the proxy joins and tells the party
                    player.closeInventory();
                    return;
                }
                player.sendMessage(SocialText.party(out.success()
                        ? "<white>" + Text.escape(target.leaderName()) + "</white><gray>님의 파티에 참가했습니다.</gray>"
                        : "<red>파티에 참가하지 못했습니다. (" + out.status() + ")</red>"));
                player.playSound(player, out.success() ? Sound.ENTITY_PLAYER_LEVELUP : Sound.ENTITY_VILLAGER_NO,
                        0.8f, 1.2f);
                if (out.success()) player.closeInventory();
                else openFresh();
            }
        }
    }

    private void handlePartyClick(int slot, boolean rightClick) {
        boolean leader = party.isLeader(player.getUniqueId());

        if (slot == SLOT_INVITE) {
            if (!leader) {
                player.sendMessage(SocialText.party("<red>파티장만 초대할 수 있습니다.</red>"));
                return;
            }
            player.closeInventory();
            ChatPromptListener.prompt(player,
                    "<yellow>초대할 플레이어의 닉네임을 입력하세요.</yellow>",
                    input -> {
                        if (!player.isOnline()) return;
                        PartyService.Outcome out = services.parties().invite(player, input);
                        if (!out.forwarded()) player.sendMessage(SocialText.party(describe(out.status(), input))); // METEUS
                        player.playSound(player, out.success() ? Sound.ENTITY_ITEM_PICKUP : Sound.ENTITY_VILLAGER_NO,
                                0.7f, 1.2f);
                        openFresh();
                    },
                    this::openFresh);
            return;
        }
        if (slot == SLOT_PUBLIC) {
            if (!leader) {
                player.sendMessage(SocialText.party("<red>파티장만 공개 여부를 바꿀 수 있습니다.</red>"));
                return;
            }
            boolean open = services.parties().toggleOpen(player);
            if (!PartyService.networked()) player.sendMessage(SocialText.party(open // METEUS - the proxy tells the party
                    ? "<green>파티를 공개로 전환했습니다.</green> <gray>이제 누구나 </gray><white>/파티 참가 "
                      + Text.escape(player.getName()) + "</white><gray> 으로 참가할 수 있습니다.</gray>"
                    : "<gray>파티를 비공개로 전환했습니다.</gray>"));
            player.playSound(player, Sound.BLOCK_NOTE_BLOCK_PLING, 0.8f, open ? 1.6f : 1.1f);
            openFresh();
            return;
        }
        if (slot == SLOT_BATTLE) {
            if (!leader) {
                player.sendMessage(SocialText.battle("<red>파티 배틀은 파티장만 시작할 수 있습니다.</red>"));
                return;
            }
            new PartyBattleMenu(services, player).open(player);
            player.playSound(player, Sound.UI_BUTTON_CLICK, 0.8f, 1.1f);
            return;
        }
        if (slot == SLOT_PARTY_CHAT) {
            SocialChatService.Channel next = services.chat().toggle(player, SocialChatService.Channel.PARTY);
            SocialChatService.announceChannel(player, next);
            openFresh();
            return;
        }
        if (slot == SLOT_FRIEND_CHAT) {
            SocialChatService.Channel next = services.chat().toggle(player, SocialChatService.Channel.FRIEND);
            SocialChatService.announceChannel(player, next);
            openFresh();
            return;
        }
        if (slot == SLOT_REFRESH) {
            openFresh();
            player.playSound(player, Sound.UI_BUTTON_CLICK, 0.7f, 1.3f);
            return;
        }
        if (slot == SLOT_LEAVE) {
            PartyService.Outcome out = services.parties().leave(player);
            if (out.forwarded()) { // METEUS
                player.playSound(player, Sound.ENTITY_ITEM_BREAK, 0.7f, 1f);
                player.closeInventory();
            } else if (out.success() || out.status() == PartyService.Status.LEADER_LEFT_DISBAND) {
                player.sendMessage(SocialText.party("<gray>파티에서 나왔습니다.</gray>"));
                player.playSound(player, Sound.ENTITY_ITEM_BREAK, 0.7f, 1f);
                player.closeInventory();
            } else {
                player.sendMessage(SocialText.party("<red>파티에 속해 있지 않습니다.</red>"));
            }
            return;
        }
        if (slot == SLOT_DISBAND) {
            if (!leader) return;
            services.parties().disband(party, SocialText.party("<red>파티가 해산되었습니다.</red>"));
            player.playSound(player, Sound.BLOCK_ANVIL_LAND, 0.6f, 0.9f);
            player.closeInventory();
            return;
        }
        if (slot >= 9 && slot <= 35) {
            int index = slot - 9;
            if (index >= memberOrder.size()) return;
            UUID targetId = memberOrder.get(index);
            String targetName = party.nameOf(targetId);
            if (targetId.equals(player.getUniqueId())) return;

            if (!leader) {
                player.sendMessage(SocialText.party("<red>파티장만 멤버를 관리할 수 있습니다.</red>"));
                return;
            }
            if (rightClick) {
                PartyService.Outcome out = services.parties().kick(player, targetName);
                if (!out.forwarded()) player.sendMessage(SocialText.party(out.success() // METEUS
                        ? "<white>" + Text.escape(targetName) + "</white><gray>님을 추방했습니다.</gray>"
                        : "<red>추방하지 못했습니다. (" + out.status() + ")</red>"));
                player.playSound(player, out.success() ? Sound.ENTITY_ITEM_BREAK : Sound.ENTITY_VILLAGER_NO,
                        0.7f, 1f);
            } else {
                PartyService.Outcome out = services.parties().transfer(player, targetName);
                if (!out.forwarded()) player.sendMessage(SocialText.party(out.success() // METEUS
                        ? "<white>" + Text.escape(targetName) + "</white><gray>님에게 파티장을 위임했습니다.</gray>"
                        : "<red>위임하지 못했습니다. (" + out.status() + ")</red>"));
                player.playSound(player, out.success() ? Sound.ENTITY_PLAYER_LEVELUP : Sound.ENTITY_VILLAGER_NO,
                        0.7f, 1.2f);
            }
            openFresh();
        }
    }

    public static String describe(PartyService.Status status, String target) {
        String name = Text.escape(target == null ? "" : target);
        return switch (status) {
            case OK -> "<white>" + name + "</white><gray>님에게 파티 초대를 보냈습니다.</gray>";
            case NOT_FOUND -> "<red>접속 중인 플레이어를 찾을 수 없습니다.</red>";
            case TARGET_IN_PARTY -> "<white>" + name + "</white><gray>님은 이미 파티에 속해 있습니다.</gray>";
            case PARTY_FULL -> "<red>파티 인원이 가득 찼습니다.</red>";
            case ALREADY_INVITED -> "<gray>이미 초대를 보낸 상태입니다.</gray>";
            case SELF -> "<red>자기 자신은 초대할 수 없습니다.</red>";
            case NOT_IN_PARTY -> "<red>파티에 속해 있지 않습니다.</red>";
            case NOT_LEADER -> "<red>파티장만 초대할 수 있습니다.</red>";
            case BLOCKED -> "<red>차단 관계인 플레이어는 초대할 수 없습니다.</red>";
            default -> "<red>초대를 보내지 못했습니다.</red>";
        };
    }

    private void openFresh() {
        if (!player.isOnline()) return;
        Bukkit.getScheduler().runTask(services.plugin(), () -> {
            if (player.isOnline()) new PartyMenu(services, player).open(player);
        });
    }

}
