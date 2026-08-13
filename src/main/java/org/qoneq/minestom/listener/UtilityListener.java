package org.qoneq.minestom.listener;

import net.minestom.server.event.player.PlayerChangeHeldSlotEvent;
import net.minestom.server.event.item.ItemDropEvent;
import net.minestom.server.event.inventory.InventoryPreClickEvent;
import net.minestom.server.event.inventory.InventoryCloseEvent;
import net.kyori.adventure.text.Component;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import net.minestom.server.inventory.AbstractInventory;
import net.minestom.server.inventory.Inventory;
import org.qoneq.minestom.manager.LobbyManager;
import org.qoneq.minestom.manager.WorldManager;

public class UtilityListener {
    
    public static void register(org.qoneq.minestom.gui.RankShopGUI rankShopGUI,
            org.qoneq.minestom.gui.QuestGUI questGUI,
            org.qoneq.minestom.gui.RankingGUI rankingGUI,
            org.qoneq.minestom.gui.GuildGUI guildGUI,
            org.qoneq.minestom.gui.FriendGUI friendGUI,
            org.qoneq.minestom.gui.PartyGUI partyGUI,
            org.qoneq.minestom.gui.CosmeticMenuGUI cosmeticMenuGUI,
            org.qoneq.minestom.gui.MainMenuGUI mainMenuGUI,
            org.qoneq.minestom.gui.KitSelectorGUI kitSelectorGUI,
            org.qoneq.minestom.gui.StatsGUI statsGUI,
            org.qoneq.minestom.gui.KillMessageGUI killMessageGUI,
            org.qoneq.minestom.gui.ShopGUI shopGUI,
            org.qoneq.minestom.gui.SettingsGUI settingsGUI,
            org.qoneq.minestom.gui.KitCustomizationSelectionGUI kitSelectionGUI,
            org.qoneq.minestom.manager.PlayerDataManager playerDataManager,
            org.qoneq.minestom.manager.RankManager rankManager,
            org.qoneq.minestom.manager.CosmeticManager cosmeticManager,
            org.qoneq.minestom.manager.KitCustomizationManager kitCustomizationManager,
            org.qoneq.minestom.manager.WorldManager worldManager,
            org.qoneq.minestom.game.GameManager gameManager,
            org.qoneq.minestom.manager.DuelManager duelManager,
            org.qoneq.minestom.gui.ReportsGUI reportsGUI,
            org.qoneq.minestom.gui.NickGUI nickGUI,
            org.qoneq.minestom.gui.ChatColorGUI chatColorGUI,
            org.qoneq.minestom.gui.RankColorGUI rankColorGUI,
            org.qoneq.minestom.gui.BlockGUI blockGUI,
            org.qoneq.minestom.gui.ReportGUI reportGUI) {
        var handler = net.minestom.server.MinecraftServer.getGlobalEventHandler();

        // Item dropping logic
        handler.addListener(ItemDropEvent.class, event -> {
            Player player = event.getPlayer();
            // Allow dropping if in duel
            boolean canDrop = false;
            if (duelManager != null && duelManager.isInDuel(player)) canDrop = true;

            if (canDrop) {
                // Do not cancel event, but we need to spawn ItemEntity because Minestom doesn't do it automatically
                net.minestom.server.entity.ItemEntity itemEntity = new net.minestom.server.entity.ItemEntity(event.getItemStack());
                itemEntity.setPickupDelay(java.time.Duration.ofMillis(500));
                
                // Tag the item with the player's UUID to know who dropped it
                org.qoneq.minestom.util.CombatEntityOwnership.mark(itemEntity, player);
                itemEntity.setTag(net.minestom.server.tag.Tag.Boolean("combat_drop"), true);
                
                net.minestom.server.coordinate.Pos playerPos = player.getPosition();
                net.minestom.server.coordinate.Vec dir = playerPos.direction().mul(6);
                itemEntity.setInstance(player.getInstance(), playerPos.add(0, player.getEyeHeight() - 0.3, 0));
                itemEntity.setVelocity(dir);
            } else {
                event.setCancelled(true);
                player.sendMessage(net.kyori.adventure.text.Component.text("§c[!] §f로비나 대기 중에는 아이템을 버릴 수 없습니다."));
            }
        });

        // Map to track last interaction time for debounce (Bug 17, 19)
        final java.util.Map<java.util.UUID, Long> lastInteractTime = new java.util.concurrent.ConcurrentHashMap<>();

        handler.addListener(InventoryPreClickEvent.class, event -> {
            Player player = event.getPlayer();
            
            // 연타 방지 (Spam click prevention)
            long now = System.currentTimeMillis();
            if (now - lastInteractTime.getOrDefault(player.getUuid(), 0L) < 150) {
                event.setCancelled(true);
                return;
            }
            lastInteractTime.put(player.getUuid(), now);
            
            // 더블클릭, 숫자키, 드롭 방지 (Exploit prevention)
            String clickName = event.getClick().getClass().getSimpleName();
            if (clickName.contains("Double") || clickName.contains("NumberKey") || clickName.contains("Drop")) {
                
                // Allow number key/drop if the player is just in their own inventory (no custom GUI open)
                net.minestom.server.inventory.AbstractInventory openInv = player.getOpenInventory();
                if (openInv instanceof net.minestom.server.inventory.Inventory inv && inv.getInventoryType() != net.minestom.server.inventory.InventoryType.ANVIL) {
                    event.setCancelled(true);
                    return;
                }
            }

            AbstractInventory abstractInv = event.getInventory();
            int slot = event.getSlot();

            // Check if clicking player inventory (armor slots 36-39: boots, leggings, chestplate, helmet)
            if (!(abstractInv instanceof Inventory)) {
                // 커스텀 GUI가 열려있을 때 하단(플레이어 인벤토리) 클릭 방지 (쉬프트클릭 복제/버그 방지)
                if (player.getOpenInventory() instanceof net.minestom.server.inventory.Inventory inv && inv.getInventoryType() != net.minestom.server.inventory.InventoryType.ANVIL) {
                    event.setCancelled(true);
                    return;
                }

                // Armor slot restriction - only allow armor items in armor slots
                if (slot >= 36 && slot <= 39) {
                    net.minestom.server.item.ItemStack clickedItem = event.getClickedItem();
                    if (!clickedItem.isAir() && !isArmorItem(clickedItem)) {
                        event.setCancelled(true);
                        player.sendMessage(net.kyori.adventure.text.Component.text("§c[!] 갑옷 슬롯에는 갑옷만 장착할 수 있습니다!"));
                        return;
                    }
                }

                if (player.getInstance() == worldManager.getLobby() || gameManager.isWaitingInFFA(player)) {
                    if (player.getGameMode() != net.minestom.server.entity.GameMode.CREATIVE) {
                        event.setCancelled(true);
                    }
                }
                return;
            }
            Inventory clickedInventory = (Inventory) abstractInv;
            if (clickedInventory.getInventoryType() == net.minestom.server.inventory.InventoryType.ANVIL) {
                return;
            }

            Component title = clickedInventory.getTitle();
            net.minestom.server.tag.Tag<String> titleTag = net.minestom.server.tag.Tag.String("serialized_title");
            String titleStr = clickedInventory.getTag(titleTag);
            if (titleStr == null) {
                titleStr = net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer.plainText()
                        .serialize(title);
                clickedInventory.setTag(titleTag, titleStr);
            }
            boolean isRightClick = event.getClick() instanceof net.minestom.server.inventory.click.Click.Right
                    || event.getClick() instanceof net.minestom.server.inventory.click.Click.RightShift;
            boolean isShiftClick = event.getClick() instanceof net.minestom.server.inventory.click.Click.LeftShift
                    || event.getClick() instanceof net.minestom.server.inventory.click.Click.RightShift;

            if (titleStr.contains("랭크 상점")) {
                event.setCancelled(true);
                rankShopGUI.handlePurchase(player, slot);
            } else if (titleStr.contains("퀘스트 목록")) {
                event.setCancelled(true);
                questGUI.handleClick(player, slot);
            } else if (titleStr.contains("순위표")) {
                event.setCancelled(true);
                rankingGUI.handleClick(player, slot, clickedInventory);
            } else if (titleStr.contains("길드 메뉴")) {
                event.setCancelled(true);
                guildGUI.handleClick(player, slot);
            } else if (titleStr.contains("친구 목록")) {
                event.setCancelled(true);
                friendGUI.handleClick(player, slot, isRightClick);
            } else if (titleStr.contains("파티 메뉴")) {
                event.setCancelled(true);
                partyGUI.handleClick(player, slot);
            } else if (titleStr.contains("치장품 메뉴")) {
                event.setCancelled(true);
                cosmeticMenuGUI.handleClick(player, slot);
            } else if (titleStr.endsWith(" 선택") && (titleStr.contains("이동 파티클") || titleStr.contains("처치 효과") || titleStr.contains("사망 효과"))) {
                event.setCancelled(true);
                org.qoneq.minestom.cosmetic.CosmeticType type = null;
                if (titleStr.contains("이동 파티클")) type = org.qoneq.minestom.cosmetic.CosmeticType.TRAIL;
                else if (titleStr.contains("처치 효과")) type = org.qoneq.minestom.cosmetic.CosmeticType.KILL_EFFECT;
                else if (titleStr.contains("사망 효과")) type = org.qoneq.minestom.cosmetic.CosmeticType.DEATH_EFFECT;
                
                if (type != null) {
                    new org.qoneq.minestom.gui.CosmeticCategoryGUI(cosmeticManager, type).handleClick(player, slot);
                }
            } else if (titleStr.contains("메인 메뉴")) {
                event.setCancelled(true);
                mainMenuGUI.handleClick(player, slot);
            } else if (titleStr.contains("FFA 킷 선택")) {
                event.setCancelled(true);
                kitSelectorGUI.handleClick(player, slot, isRightClick, isShiftClick);
            } else if (titleStr.contains("킷 커스터마이징:")) {
                net.minestom.server.inventory.click.Click kitClick = event.getClick();
                
                // Prevent taking items out to player inventory
                if (slot >= clickedInventory.getInventoryType().getSize() || slot < 0) {
                    event.setCancelled(true);
                    return;
                }

                // Lock armor/fixed items slots, dividers, and buttons (slots >= 36, except 41 which is offhand)
                if (slot >= 36 && slot != 41) {
                    event.setCancelled(true);
                    Object parent = kitCustomizationManager.getEditingParent(player);
                    org.qoneq.minestom.gui.KitCustomizationGUI.handleClick(player, slot, clickedInventory,
                            kitCustomizationManager, parent);
                    return;
                }

                // Only allow normal moving within slots 0-35
                // Block shift-click to prevent items flying into player inventory
                String clickType = kitClick.getClass().getSimpleName();
                if (clickType.contains("Shift")) {
                    event.setCancelled(true);
                }
            } else if (titleStr.contains("킷 커스터마이징 선택")) {
                event.setCancelled(true);
                kitSelectionGUI.handleClick(player, slot);
            } else if (titleStr.contains("플레이어 선택") || titleStr.contains("상대 선택")
                    || titleStr.contains("대상 선택")) {
                event.setCancelled(true);
                org.qoneq.minestom.gui.OnlinePlayersGUI.handleClickStatic(player, slot, clickedInventory);
            } else if (titleStr.contains("개인 설정")) {
                event.setCancelled(true);
                settingsGUI.handleClick(player, slot, clickedInventory);
            } else if (titleStr.contains("듀얼 매치") || titleStr.contains("듀얼 킷 선택")) {
                event.setCancelled(true);
                mainMenuGUI.handleDuelKitGridClick(player, slot);
            } else if (titleStr.contains("상점")) {
                event.setCancelled(true);
                shopGUI.handleClick(player, slot);
            } else if (titleStr.contains("통계:") || titleStr.contains("내 통계")) {
                event.setCancelled(true);
                statsGUI.handleClick(player, slot);
            } else if (titleStr.contains("킬 메시지 선택")) {
                event.setCancelled(true);
                killMessageGUI.handleClick(player, slot);
            } else if (titleStr.contains("랭크 구매 확인")) {
                event.setCancelled(true);
                String[] titleParts = titleStr.split(": ");
                if (titleParts.length > 1) {
                    String rankName = titleParts[1].trim();
                    try {
                        org.qoneq.minestom.rank.Rank targetRank = org.qoneq.minestom.rank.Rank.valueOf(rankName);
                        new org.qoneq.minestom.gui.RankPurchaseConfirmationGUI(playerDataManager, rankShopGUI,
                                targetRank, rankManager)
                            .handleClick(player, slot);
                    } catch (IllegalArgumentException ignored) {}
                }
            } else if (org.qoneq.minestom.gui.DuelInviteGUI.isMenuTitle(titleStr)) {
                event.setCancelled(true);
                org.qoneq.minestom.gui.DuelInviteGUI.handleClick(player, slot, titleStr, duelManager, isRightClick, isShiftClick);
            } else if (org.qoneq.minestom.gui.PlayerInteractGUI.isMenuTitle(titleStr)) {
                event.setCancelled(true);
                org.qoneq.minestom.gui.PlayerInteractGUI.handleClick(player, slot, titleStr, duelManager);
            } else if (titleStr.equals(org.qoneq.minestom.gui.CrystalSubKitGUI.TITLE_FFA)) {
                event.setCancelled(true);
                org.qoneq.minestom.gui.CrystalSubKitGUI.handleFFAClick(player, slot, kitSelectorGUI);
            } else if (titleStr.equals(org.qoneq.minestom.gui.CrystalSubKitGUI.TITLE_DUEL)) {
                event.setCancelled(true);
                org.qoneq.minestom.gui.CrystalSubKitGUI.handleDuelClick(player, slot, duelManager, mainMenuGUI);
            } else if (titleStr.startsWith(org.qoneq.minestom.gui.CrystalSubKitGUI.TITLE_DUEL_INVITE)) {
                event.setCancelled(true);
                org.qoneq.minestom.gui.CrystalSubKitGUI.handleDuelInviteClick(player, slot, titleStr, duelManager);
            } else if (titleStr.contains("신고 목록") && reportsGUI != null) {
                event.setCancelled(true);
                reportsGUI.handleClick(player, slot, isRightClick);
            } else if (titleStr.contains("닉네임 설정")) {
                event.setCancelled(true);
                nickGUI.handleClick(player, slot);
            } else if (titleStr.contains("채팅 색상 설정")) {
                event.setCancelled(true);
                chatColorGUI.handleClick(player, slot, clickedInventory);
            } else if (titleStr.contains("랭크 색상 설정")) {
                event.setCancelled(true);
                rankColorGUI.handleClick(player, slot, clickedInventory);
            } else if (titleStr.contains("차단 목록")) {
                event.setCancelled(true);
                blockGUI.handleClick(player, slot, isRightClick);
            } else if (titleStr.contains("신고할 플레이어 선택")) {
                event.setCancelled(true);
                reportGUI.handleClick(player, slot);
            } else {
                event.setCancelled(true);
            }
        });

        handler.addListener(InventoryCloseEvent.class, event -> {
            // GUI 닫기 처리 (KitCustomization 편집 상태 해제 등)
            Player player = event.getPlayer();
            if (kitCustomizationManager.getEditingKit(player) != null) {
                kitCustomizationManager.clearEditingKit(player);
            }
        });

        handler.addListener(net.minestom.server.event.player.PlayerUseItemEvent.class, event -> {
            Player player = event.getPlayer();
            
            // 동시 열기 / 연타 방지
            long now = System.currentTimeMillis();
            if (now - lastInteractTime.getOrDefault(player.getUuid(), 0L) < 200) {
                event.setCancelled(true);
                return;
            }
            
            net.minestom.server.item.ItemStack item = event.getItemStack();
            if (shouldHandleLobbyItem(player, item, worldManager, gameManager, duelManager)) {
                event.setCancelled(true);
                lastInteractTime.put(player.getUuid(), now);
                handleLobbyItemClick(player, item, kitSelectorGUI, mainMenuGUI, cosmeticMenuGUI, gameManager, duelManager);
            }
        });

        handler.addListener(net.minestom.server.event.player.PlayerBlockInteractEvent.class, event -> {
            Player player = event.getPlayer();
            net.minestom.server.item.ItemStack item = player.getItemInHand(event.getHand());
            if (shouldHandleLobbyItem(player, item, worldManager, gameManager, duelManager)) {
                event.setCancelled(true);
                long now = System.currentTimeMillis();
                lastInteractTime.put(player.getUuid(), now);
                handleLobbyItemClick(player, item, kitSelectorGUI, mainMenuGUI, cosmeticMenuGUI, gameManager, duelManager);
            }
        });

        handler.addListener(net.minestom.server.event.player.PlayerEntityInteractEvent.class, event -> {
            Player player = event.getPlayer();
            
            // 동시 열기 / 연타 방지
            long now = System.currentTimeMillis();
            if (now - lastInteractTime.getOrDefault(player.getUuid(), 0L) < 200) {
                return;
            }
            
            net.minestom.server.item.ItemStack item = player.getItemInHand(event.getHand());
            
            if (event.getTarget() instanceof Player targetPlayer) {
                if (!gameManager.isInCombat(player) && !duelManager.isInDuel(player) &&
                    !gameManager.isInCombat(targetPlayer) && !duelManager.isInDuel(targetPlayer)) {
                    lastInteractTime.put(player.getUuid(), now);
                    org.qoneq.minestom.gui.PlayerInteractGUI.open(player, targetPlayer);
                    return; // Menu opened, skip lobby item check
                }
            }

            if (shouldHandleLobbyItem(player, item, worldManager, gameManager, duelManager)) {
                lastInteractTime.put(player.getUuid(), now);
                handleLobbyItemClick(player, item, kitSelectorGUI, mainMenuGUI, cosmeticMenuGUI, gameManager, duelManager);
            }
        });

        handler.addListener(net.minestom.server.event.player.PlayerDisconnectEvent.class, event -> {
            lastInteractTime.remove(event.getPlayer().getUuid());
        });
    }

    private static boolean shouldHandleLobbyItem(Player player, net.minestom.server.item.ItemStack item,
                                           WorldManager worldManager,
                                           org.qoneq.minestom.game.GameManager gameManager,
                                           org.qoneq.minestom.manager.DuelManager duelManager) {
        if (!isLobbyItem(item)) return false;
        if (duelManager.isInDuel(player) || gameManager.isInCombat(player)) return false;
        return player.getInstance() == worldManager.getLobby()
                || gameManager.isWaitingInFFA(player)
                || gameManager.getPlayerGame(player) == null;
    }

    private static boolean isLobbyItem(net.minestom.server.item.ItemStack item) {
        if (item == null || item.isAir()) return false;
        // 기존: 머티리얼 기반 (IRON_SWORD / DIAMOND_SWORD / NETHER_STAR / CHEST)
        if (item.material() == net.minestom.server.item.Material.IRON_SWORD ||
                item.material() == net.minestom.server.item.Material.DIAMOND_SWORD ||
                item.material() == net.minestom.server.item.Material.NETHER_STAR ||
                item.material() == net.minestom.server.item.Material.CHEST) {
            return true;
        }
        return false;
    }

    private static void handleLobbyItemClick(Player player, net.minestom.server.item.ItemStack item,
                                           org.qoneq.minestom.gui.KitSelectorGUI kitSelectorGUI,
                                           org.qoneq.minestom.gui.MainMenuGUI mainMenuGUI,
                                           org.qoneq.minestom.gui.CosmeticMenuGUI cosmeticMenuGUI,
                                           org.qoneq.minestom.game.GameManager gameManager,
                                           org.qoneq.minestom.manager.DuelManager duelManager) {
        // Prevent opening menus during FFA Combat
        if (gameManager.isInCombat(player)) {
            return;
        }

        // Add small delay to prevent GUI from closing immediately due to subsequent events
        net.minestom.server.MinecraftServer.getSchedulerManager().buildTask(() -> {
            if (!player.isOnline()) return;

            if (item.material() == net.minestom.server.item.Material.IRON_SWORD) {
                kitSelectorGUI.open(player);
            } else if (item.material() == net.minestom.server.item.Material.DIAMOND_SWORD) {
                // Open duel kit selection grid
                mainMenuGUI.openDuelKitGrid(player);
            } else if (item.material() == net.minestom.server.item.Material.NETHER_STAR) {
                mainMenuGUI.open(player);
            } else if (item.material() == net.minestom.server.item.Material.CHEST) {
                cosmeticMenuGUI.open(player);
            }
        }).delay(net.minestom.server.timer.TaskSchedule.tick(2)).schedule();
    }

    private static boolean isArmorItem(net.minestom.server.item.ItemStack item) {
        if (item == null || item.isAir()) return false;
        String name = item.material().name().toUpperCase();
        return name.contains("HELMET") || name.contains("CHESTPLATE") || 
               name.contains("LEGGINGS") || name.contains("BOOTS");
    }
}
