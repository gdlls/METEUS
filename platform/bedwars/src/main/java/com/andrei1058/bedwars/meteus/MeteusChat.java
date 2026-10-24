package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.support.vault.Chat;
import kr.meteus.common.rank.Rank;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.minimessage.MiniMessage;
import net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer;
import org.bukkit.entity.Player;

/** METEUS: chat prefixes are the network ranks (BedWars formats its chat with legacy colour codes). */
public final class MeteusChat implements Chat {
    private static final java.util.Map<Rank, String> PREFIX_CACHE = new java.util.EnumMap<>(Rank.class);

    static {
        for (Rank rank : Rank.values()) {
            if (rank == Rank.DEFAULT) {
                PREFIX_CACHE.put(rank, "");
            } else {
                PREFIX_CACHE.put(rank, LegacyComponentSerializer.legacySection()
                    .serialize(MiniMessage.miniMessage().deserialize(rank.prefix())) + " ");
            }
        }
    }

    @Override
    public String getPrefix(Player p) {
        Rank rank = MeteusCore.get().profiles().find(p.getUniqueId()).map(profile -> profile.rank()).orElse(Rank.DEFAULT);
        return PREFIX_CACHE.getOrDefault(rank, "");
    }

    @Override
    public String getSuffix(Player p) {
        return "";
    }
}
