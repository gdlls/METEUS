package com.andrei1058.bedwars.support.papi;

import java.util.List;
import org.bukkit.entity.Player;

/** METEUS: there is no PlaceholderAPI on this network; the hook stays as a pass-through. */
public class SupportPAPI {

    private static final supp SUPPORT = new noPAPI();

    public interface supp {
        String replace(Player p, String s);

        List<String> replace(Player p, List<String> strings);
    }

    public static class noPAPI implements supp {

        @Override
        public String replace(Player p, String s) {
            return s;
        }

        @Override
        public List<String> replace(Player p, List<String> strings) {
            return strings;
        }
    }

    public static supp getSupportPAPI() {
        return SUPPORT;
    }
}
