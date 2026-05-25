package org.qoneq.minestom.util;

import net.kyori.adventure.key.Key;
import net.minestom.server.MinecraftServer;
import net.minestom.server.instance.block.BlockHandler;
import org.jetbrains.annotations.NotNull;

import java.util.List;

public class BlockHandlerUtils {

    private static final List<String> HANDLERS = List.of(
            "bed", "white_bed", "orange_bed", "magenta_bed", "light_blue_bed", "yellow_bed", "lime_bed", "pink_bed", "gray_bed", "light_gray_bed", "cyan_bed", "purple_bed", "blue_bed", "brown_bed", "green_bed", "red_bed", "black_bed",
            "sign", "oak_sign", "spruce_sign", "birch_sign", "acacia_sign", "jungle_sign", "dark_oak_sign", "mangrove_sign", "cherry_sign", "bamboo_sign", "crimson_sign", "warped_sign",
            "wall_sign", "oak_wall_sign", "spruce_wall_sign", "birch_wall_sign", "acacia_wall_sign", "jungle_wall_sign", "dark_wall_sign", "mangrove_wall_sign", "cherry_wall_sign", "bamboo_wall_sign", "crimson_wall_sign", "warped_wall_sign",
            "hanging_sign", "oak_hanging_sign", "spruce_hanging_sign", "birch_hanging_sign", "acacia_hanging_sign", "jungle_hanging_sign", "dark_oak_hanging_sign", "mangrove_hanging_sign", "cherry_hanging_sign", "bamboo_hanging_sign", "crimson_hanging_sign", "warped_hanging_sign",
            "wall_hanging_sign", "oak_wall_hanging_sign", "spruce_wall_hanging_sign", "birch_wall_hanging_sign", "acacia_wall_hanging_sign", "jungle_wall_hanging_sign", "dark_wall_hanging_sign", "mangrove_wall_hanging_sign", "cherry_wall_hanging_sign", "bamboo_wall_hanging_sign", "crimson_wall_hanging_sign", "warped_wall_hanging_sign",
            "barrel", "beehive", "bee_nest", "bell", "shulker_box", "white_shulker_box", "orange_shulker_box", "magenta_shulker_box", "light_blue_shulker_box", "yellow_shulker_box", "lime_shulker_box", "pink_shulker_box", "gray_shulker_box", "light_gray_shulker_box", "cyan_shulker_box", "purple_shulker_box", "blue_shulker_box", "brown_shulker_box", "green_shulker_box", "red_shulker_box", "black_shulker_box",
            "lectern", "banner", "white_banner", "orange_banner", "magenta_banner", "light_blue_banner", "yellow_banner", "lime_banner", "pink_banner", "gray_banner", "light_gray_banner", "cyan_banner", "purple_banner", "blue_banner", "brown_banner", "green_banner", "red_banner", "black_banner",
            "chest", "trapped_chest", "furnace", "blast_furnace", "smoker", "hopper", 
            "dispenser", "dropper", "brewing_stand", "enchanting_table", "ender_chest", "daylight_detector",
            "jukebox", "campfire", "soul_campfire", "spawner", "conduit", "beacon", "skull", "skull_player",
            "player_head", "player_wall_head", "creeper_head", "creeper_wall_head", "dragon_head", "dragon_wall_head", "piglin_head", "piglin_wall_head", "skeleton_skull", "skeleton_wall_skull", "wither_skeleton_skull", "wither_skeleton_wall_skull", "zombie_head", "zombie_wall_head",
            "end_gateway", "end_portal", "structure_block", "jigsaw", "command_block", "repeating_command_block", "chain_command_block", "sculk_sensor", "calibrated_sculk_sensor", "sculk_shrieker", "sculk_catalyst", "suspicious_sand", "suspicious_gravel", "crafter", "trial_spawner", "vault"
    );

    public static void registerDefaultHandlers() {
        for (String block : HANDLERS) {
            registerHandler("minecraft:" + block);
        }
    }

    private static void registerHandler(String namespace) {
        final Key key = Key.key(namespace);
        try {
            MinecraftServer.getBlockManager().registerHandler(namespace, () -> new BlockHandler() {
                @Override
                public @NotNull Key getKey() {
                    return key;
                }
            });
        } catch (Exception ignored) {
            // Might already be registered or unknown
        }
    }
}
