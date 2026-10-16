package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.support.vault.Economy;
import java.util.UUID;
import kr.meteus.core.MeteusCore;
import org.bukkit.entity.Player;

/**
 * METEUS: BedWars money is the network's coins (one wallet for every game). Rewards are added
 * through the idempotent ledger; a purchase is checked against the cached balance and charged in the
 * ledger, which refuses to go below zero.
 */
public final class MeteusEconomy implements Economy {
    @Override
    public boolean isEconomy() {
        return true;
    }

    @Override
    public double getMoney(Player p) {
        return MeteusCore.get().profiles().find(p.getUniqueId()).map(profile -> profile.coins()).orElse(0L);
    }

    @Override
    public void giveMoney(Player p, double money) {
        change(p, Math.round(money), "bedwars:reward");
    }

    @Override
    public void buyAction(Player p, double cost) {
        change(p, -Math.round(cost), "bedwars:shop");
    }

    private static void change(Player p, long delta, String reason) {
        if (delta == 0) return;
        MeteusCore core = MeteusCore.get();
        core.wallets().change(p.getUniqueId(), delta, reason, UUID.randomUUID().toString())
            .whenComplete((balance, error) -> {
                if (error != null) core.getLogger().warning("BedWars coins for " + p.getName() + " not applied: " + error);
                else core.profiles().reload(p.getUniqueId());
            });
    }
}
