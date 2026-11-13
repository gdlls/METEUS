package kr.meteus.core.ui;

import com.destroystokyo.paper.profile.PlayerProfile;
import com.destroystokyo.paper.profile.ProfileProperty;
import java.time.Duration;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.UUID;
import java.util.stream.Collectors;
import kr.meteus.common.data.SocialRepository;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.event.ClickEvent;
import net.kyori.adventure.text.format.TextDecoration;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.Sound;
import org.bukkit.entity.Player;
import org.bukkit.event.inventory.ClickType;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.SkullMeta;

/**
 * The network's friend menu (the PvP server's layout, so /friend looks the same on every server): four
 * tabs (friends, received, sent, blocked), heads with the player's skin, pages of 28, and "add" with the
 * players of this server. The data comes from the shared tables; every action is the proxy's /friend
 * or /party command, after which the menu opens again with the new state. The PvP server shows its
 * own plugin's menu instead (same layout).
 */
public final class FriendMenu {
    private enum Tab {
        FRIENDS("친구", Material.NAME_TAG), INCOMING("받은 요청", Material.WRITABLE_BOOK),
        OUTGOING("보낸 요청", Material.PAPER), BLOCKS("차단", Material.BARRIER), ADD("친구 추가", Material.EMERALD);

        final String label;
        final Material icon;

        Tab(String label, Material icon) {
            this.label = label;
            this.icon = icon;
        }
    }

    private static final int[] ENTRY_SLOTS = {
        10, 11, 12, 13, 14, 15, 16,
        19, 20, 21, 22, 23, 24, 25,
        28, 29, 30, 31, 32, 33, 34,
        37, 38, 39, 40, 41, 42, 43};
    private static final int PAGE_SIZE = ENTRY_SLOTS.length;
    private static final String SEP = "<dark_gray><st>                    </st></dark_gray>";

    private final MeteusCore core;

    public FriendMenu(MeteusCore core) {
        this.core = core;
    }

    public void open(Player player) {
        open(player, Tab.FRIENDS, 0);
    }

    private void open(Player player, Tab tab, int page) {
        core.social().relations(player.getUniqueId()).whenComplete((relations, error) -> Bukkit.getScheduler().runTask(core, () -> {
            if (!player.isOnline()) return;
            if (error != null) {
                player.sendMessage(core.text().get("common.storage-unavailable"));
                return;
            }
            render(player, relations, tab, page).open(player);
        }));
    }

    private ChestMenu render(Player player, SocialRepository.Relations relations, Tab tab, int page) {
        ChestMenu menu = new ChestMenu(6, mini("<dark_gray>[ <aqua><bold>친구</bold></aqua> <dark_gray>| <white>" + player.getName() + "</white> <dark_gray>]"));
        ItemStack pane = item(Material.BLACK_STAINED_GLASS_PANE, " ");
        for (int i = 0; i < 54; i++) menu.icon(i, pane);

        Tab[] tabs = {Tab.FRIENDS, Tab.INCOMING, Tab.OUTGOING, Tab.BLOCKS};
        for (int i = 0; i < tabs.length; i++) {
            Tab t = tabs[i];
            boolean selected = t == tab;
            menu.button(i, item(t.icon, (selected ? "<aqua><bold>" : "<gray>") + t.label, SEP,
                selected ? "<aqua>▶ 지금 보고 있는 탭</aqua>" : "<gray>클릭하여 이 탭으로 이동</gray>",
                "<dark_gray>항목 " + list(relations, t).size() + "개</dark_gray>"), (p, click) -> open(p, t, 0));
        }
        menu.button(4, item(Material.EMERALD, "<green><bold>+ 친구 추가</bold></green>", SEP,
            "<gray>이 서버의 접속자 중에서 고르거나", "<gray>닉네임으로 요청합니다.", SEP, "<green>클릭하여 열기</green>"),
            (p, click) -> open(p, Tab.ADD, 0));
        menu.button(8, item(Material.BARRIER, "<red><bold>닫기</bold></red>", "<gray>친구 메뉴를 닫습니다.</gray>"), (p, click) -> p.closeInventory());

        List<Entry> entries = entries(player, relations, tab);
        int pages = Math.max(1, (entries.size() + PAGE_SIZE - 1) / PAGE_SIZE);
        int current = Math.max(0, Math.min(page, pages - 1));
        if (entries.isEmpty()) menu.icon(22, empty(tab));
        for (int i = 0; i < PAGE_SIZE; i++) {
            int index = current * PAGE_SIZE + i;
            if (index >= entries.size()) break;
            Entry e = entries.get(index);
            menu.button(ENTRY_SLOTS[i], head(e, tab), (p, click) -> act(p, tab, current, e, click));
        }
        if (current > 0) menu.button(45, item(Material.ARROW, "<yellow>◀ 이전 페이지"), (p, click) -> open(p, tab, current - 1));
        menu.icon(49, item(Material.BOOK, "<white>" + (current + 1) + " / " + pages + " 페이지"));
        if (current + 1 < pages) menu.button(53, item(Material.ARROW, "<yellow>다음 페이지 ▶"), (p, click) -> open(p, tab, current + 1));
        if (tab == Tab.ADD) {
            menu.button(47, item(Material.OAK_SIGN, "<yellow><bold>닉네임으로 요청</bold></yellow>", SEP,
                "<gray>채팅창에 <white>/friend add 닉네임</white><gray> 을 채워 드립니다."), (p, click) -> {
                    p.closeInventory();
                    p.sendMessage(mini("<yellow>[친구] <white>/friend add 닉네임</white> <gray>— 여기를 눌러 입력하세요.")
                        .clickEvent(ClickEvent.suggestCommand("/friend add ")));
                });
        }
        return menu;
    }

    private record Entry(UUID uuid, String name, Instant at, String skinValue, String skinSignature, boolean online) {}

    private static List<SocialRepository.Relation> list(SocialRepository.Relations r, Tab tab) {
        return switch (tab) {
            case FRIENDS -> r.friends();
            case INCOMING -> r.incoming();
            case OUTGOING -> r.outgoing();
            case BLOCKS -> r.blocked();
            case ADD -> List.of();
        };
    }

    private List<Entry> entries(Player me, SocialRepository.Relations r, Tab tab) {
        List<Entry> out = new ArrayList<>();
        if (tab == Tab.ADD) {
            // Players here who are not friends, not asked yet and not blocked.
            Set<UUID> taken = new java.util.HashSet<>();
            for (var list : List.of(r.friends(), r.outgoing(), r.blocked())) list.forEach(x -> taken.add(x.uuid()));
            for (Player p : Bukkit.getOnlinePlayers()) {
                if (p.equals(me) || taken.contains(p.getUniqueId())) continue;
                ProfileProperty textures = p.getPlayerProfile().getProperties().stream()
                    .filter(x -> x.getName().equals("textures")).findFirst().orElse(null);
                out.add(new Entry(p.getUniqueId(), p.getName(), null, textures == null ? null : textures.getValue(),
                    textures == null ? null : textures.getSignature(), true));
            }
            out.sort((a, b) -> a.name().compareToIgnoreCase(b.name()));
            return out;
        }
        for (SocialRepository.Relation x : list(r, tab)) {
            out.add(new Entry(x.uuid(), x.name(), x.at(), x.skinValue(), x.skinSignature(), Bukkit.getPlayer(x.uuid()) != null));
        }
        if (tab == Tab.FRIENDS) out.sort((a, b) -> Boolean.compare(b.online(), a.online())); // here first (stable: by name)
        return out;
    }

    private void act(Player player, Tab tab, int page, Entry e, ClickType click) {
        boolean right = click.isRightClick();
        String command = switch (tab) {
            case FRIENDS -> right ? "friend remove " + e.name() : "party invite " + e.name();
            case INCOMING -> right ? "friend deny " + e.name() : "friend accept " + e.name();
            case OUTGOING -> "friend cancel " + e.name();
            case BLOCKS -> "friend unblock " + e.name();
            case ADD -> "friend add " + e.name();
        };
        player.playSound(player, Sound.UI_BUTTON_CLICK, 0.7f, 1.2f);
        core.link().runProxyCommand(player, command);
        if (tab == Tab.FRIENDS && !right) {
            player.closeInventory();
            return;
        }
        // The proxy changes the shared tables; show the result once it is there.
        Bukkit.getScheduler().runTaskLater(core, () -> {
            if (player.isOnline() && player.getOpenInventory().getTopInventory().getHolder() instanceof ChestMenu) {
                open(player, tab == Tab.ADD ? Tab.OUTGOING : tab, page);
            }
        }, 10L);
    }

    private ItemStack head(Entry e, Tab tab) {
        List<String> lore = new ArrayList<>();
        lore.add(SEP);
        lore.add("<gray>상태 " + (e.online() ? "<green>● 이 서버에 접속 중</green>" : "<dark_gray>● 이 서버에 없음</dark_gray>"));
        switch (tab) {
            case FRIENDS -> {
                lore.add("<dark_gray>친구가 된 시점 " + ago(e.at()) + "</dark_gray>");
                lore.add(SEP);
                lore.add("<aqua>좌클릭</aqua> <gray>— 파티 초대</gray>");
                lore.add("<red>우클릭</red> <gray>— 친구 삭제</gray>");
            }
            case INCOMING -> {
                lore.add("<dark_gray>요청 시각 " + ago(e.at()) + "</dark_gray>");
                lore.add(SEP);
                lore.add("<green>좌클릭</green> <gray>— 수락</gray>");
                lore.add("<red>우클릭</red> <gray>— 거절</gray>");
            }
            case OUTGOING -> {
                lore.add("<dark_gray>보낸 지 " + ago(e.at()) + "</dark_gray>");
                lore.add("<yellow>아직 상대가 응답하지 않았습니다.</yellow>");
                lore.add(SEP);
                lore.add("<yellow>클릭</yellow> <gray>— 요청 취소</gray>");
            }
            case BLOCKS -> {
                lore.add(SEP);
                lore.add("<gray>채팅 · 귓속말이 보이지 않고,</gray>");
                lore.add("<gray>친구 요청 · 파티 초대도 오지 않습니다.</gray>");
                lore.add("<green>클릭</green> <gray>— 차단 해제</gray>");
            }
            case ADD -> {
                lore.add(SEP);
                lore.add("<green>클릭</green> <gray>— 친구 요청 보내기</gray>");
            }
        }
        ItemStack head = item(Material.PLAYER_HEAD, (e.online() ? "<green>" : "<gray>") + e.name(), lore.toArray(String[]::new));
        if (head.getItemMeta() instanceof SkullMeta skull) {
            // The skin from the player's last login: no lookup at Mojang.
            PlayerProfile profile = Bukkit.createProfile(e.uuid(), e.name());
            if (e.skinValue() != null) profile.setProperty(new ProfileProperty("textures", e.skinValue(), e.skinSignature()));
            skull.setPlayerProfile(profile);
            head.setItemMeta(skull);
        }
        return head;
    }

    private ItemStack empty(Tab tab) {
        return switch (tab) {
            case FRIENDS -> item(Material.MAP, "<yellow><bold>아직 친구가 없습니다</bold></yellow>", "<gray>'+ 친구 추가' 로 첫 친구를 만들어 보세요.</gray>");
            case INCOMING -> item(Material.MAP, "<gray><bold>받은 요청이 없습니다</bold></gray>", "<gray>상대가 요청을 보내면 여기에 표시됩니다.</gray>");
            case OUTGOING -> item(Material.MAP, "<gray><bold>보낸 요청이 없습니다</bold></gray>", "<gray>'+ 친구 추가' 로 요청을 보내 보세요.</gray>");
            case BLOCKS -> item(Material.MAP, "<gray><bold>차단한 플레이어가 없습니다</bold></gray>", "<gray>/차단 닉네임 으로 차단할 수 있습니다.</gray>");
            case ADD -> item(Material.MAP, "<gray><bold>추가할 수 있는 접속자가 없습니다</bold></gray>", "<gray>왼쪽 아래 표지판으로 닉네임을 입력하세요.</gray>");
        };
    }

    private static String ago(Instant at) {
        if (at == null) return "-";
        long s = Math.max(0, Duration.between(at, Instant.now()).getSeconds());
        if (s < 60) return "방금";
        if (s < 3600) return (s / 60) + "분 전";
        if (s < 86400) return (s / 3600) + "시간 전";
        return (s / 86400) + "일 전";
    }

    private Component mini(String text) {
        return core.text().parse(text).decoration(TextDecoration.ITALIC, false);
    }

    private ItemStack item(Material material, String name, String... lore) {
        ItemStack item = new ItemStack(material);
        item.editMeta(meta -> {
            meta.displayName(mini(name));
            if (lore.length > 0) meta.lore(java.util.Arrays.stream(lore).map(this::mini).collect(Collectors.toList()));
        });
        return item;
    }
}
