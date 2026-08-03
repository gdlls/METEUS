package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.metadata.LivingEntityMeta;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.tag.Tag;
import org.qoneq.minestom.kit.PVPKit;

import java.util.concurrent.CompletableFuture;
import java.util.List;

public class LobbyManager {
        /**
         * 로비 메뉴 아이템 식별 태그. PAPER로 유지하되 (데미지/공속 툴팁 안 뜨게),
         * UtilityListener가 우클릭을 식별할 수 있도록 CUSTOM_DATA에 박는다.
         */
        public static final Tag<String> LOBBY_ITEM_ID = Tag.String("lobby_item_id");
        public static final String LOBBY_ID_KIT_SELECTOR = "kit_selector";
        public static final String LOBBY_ID_DUEL = "duel";

        private final WorldManager worldManager;
        private DuelManager duelManager;
        private org.qoneq.minestom.game.GameManager gameManager;

        public LobbyManager(WorldManager worldManager) {
                this.worldManager = worldManager;
        }

        public void setDuelManager(DuelManager duelManager) {
                this.duelManager = duelManager;
        }

        public void setGameManager(org.qoneq.minestom.game.GameManager gameManager) {
                this.gameManager = gameManager;
        }

        public CompletableFuture<Void> sendToLobby(Player player) {
                org.qoneq.minestom.util.PlayerUtils.clearEquipment(player);
                player.setGameMode(GameMode.SURVIVAL);
                player.setInvulnerable(true);
                player.clearEffects();
                player.setFireTicks(0);
                if (player.getEntityMeta() instanceof LivingEntityMeta meta) {
                        meta.setInvisible(false);
                        meta.setEffectParticles(List.of());
                }
                player.setRespawnPoint(worldManager.getLobbySpawn());
                return org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(player, worldManager.getLobby(), worldManager.getLobbySpawn())
                                .thenRun(() -> {
                                        player.setGameMode(GameMode.SURVIVAL);
                                        player.setInvulnerable(true);
                                        player.clearEffects();
                                        player.setFireTicks(0);
                                        if (player.getEntityMeta() instanceof LivingEntityMeta meta) {
                                                meta.setInvisible(false);
                                                meta.setEffectParticles(List.of());
                                        }
                                        if (gameManager != null) {
                                                gameManager.setPlayerGame(player, null);
                                                gameManager.refreshVisibility(player);
                                        }
                                        giveLobbyItems(player);
                                });
        }

        private Component legacy(String text) {
                return LegacyComponentSerializer.legacySection().deserialize(text);
        }

        public void giveLobbyItems(Player player) {
                player.getInventory().clear();
                org.qoneq.minestom.util.PlayerUtils.clearEquipment(player);

                // Kit Selector - Slot 0 (1번)
                // PAPER로 유지해서 데미지/공속 툴팁이 안 뜨게 한다. 우클릭 식별은
                // CUSTOM_DATA 태그 (LOBBY_ITEM_ID)로 한다 — UtilityListener.isLobbyItem()이
                // PAPER + 태그 조합을 인식한다. ITEM_MODEL로 시각만 검처럼 보여준다.
                ItemStack kitSelector = ItemStack.builder(Material.PAPER)
                                .set(net.minestom.server.component.DataComponents.ITEM_MODEL, "minecraft:iron_sword")
                                .set(net.minestom.server.component.DataComponents.CUSTOM_NAME, legacy("§b§l킷 선택"))
                                .set(net.minestom.server.component.DataComponents.LORE,
                                                List.of(legacy("§7우클릭하여 킷을 선택하세요.")))
                                .build();
                kitSelector = kitSelector.withTag(LOBBY_ITEM_ID, LOBBY_ID_KIT_SELECTOR);
                player.getInventory().setItemStack(0, kitSelector);

                // Duel (Diamond Sword) - Slot 1 (2번) with player count
                updateDuelItem(player);

                // Integrated Menu (Nether Star) - Slot 4 (5번)
                ItemStack mainMenu = ItemStack.builder(Material.NETHER_STAR)
                                .set(net.minestom.server.component.DataComponents.CUSTOM_NAME, legacy("§a§l통합 메뉴"))
                                .set(net.minestom.server.component.DataComponents.LORE,
                                                List.of(legacy("§7우클릭하여 서버 기능을 이용하세요.")))
                                .build();
                player.getInventory().setItemStack(4, mainMenu);

                // Cosmetic Menu (Chest) - Slot 8 (9번)
                ItemStack cosmetic = ItemStack.builder(Material.CHEST)
                                .set(net.minestom.server.component.DataComponents.CUSTOM_NAME, legacy("§d§l치장품"))
                                .set(net.minestom.server.component.DataComponents.LORE,
                                                List.of(legacy("§7우클릭하여 치장품을 확인하세요.")))
                                .build();
                player.getInventory().setItemStack(8, cosmetic);
        }

        public void updateDuelItem(Player player) {
                // Lobby Duel item — PAPER로 유지 (데미지/공속 툴팁 안 뜨게).
                // 우클릭 식별은 CUSTOM_DATA 태그 (LOBBY_ITEM_ID)로 한다.
                ItemStack duelItem = ItemStack.builder(Material.PAPER)
                                .set(net.minestom.server.component.DataComponents.ITEM_MODEL, "minecraft:diamond_sword")
                                .set(net.minestom.server.component.DataComponents.CUSTOM_NAME, legacy("§d§l듀얼"))
                                .set(net.minestom.server.component.DataComponents.LORE,
                                                List.of(legacy("§7우클릭하여 듀얼에 참가하세요.")))
                                .build();
                duelItem = duelItem.withTag(LOBBY_ITEM_ID, LOBBY_ID_DUEL);
                player.getInventory().setItemStack(1, duelItem);
        }

        public void updateAllLobbyDuelItems() {
                // Static item, but re-applying ensures slot integrity
                for (Player player : net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayers()) {
                        if (player.getInstance() == worldManager.getLobby() || (gameManager != null && gameManager.isWaitingInFFA(player))) {
                                updateDuelItem(player);
                        }
                }
        }
}
