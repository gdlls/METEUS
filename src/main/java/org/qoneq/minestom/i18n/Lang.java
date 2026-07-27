package org.qoneq.minestom.i18n;

/**
 * Player-selectable server languages. Korean is the default; the catalog in
 * {@link Messages} stores one string per language, indexed by ordinal.
 */
public enum Lang {
    KO("한국어"),
    EN("English"),
    JA("日本語");

    private final String displayName;

    Lang(String displayName) {
        this.displayName = displayName;
    }

    public String getDisplayName() {
        return displayName;
    }

    /** Cycles KO → EN → JA → KO; used by the settings GUI toggle. */
    public Lang next() {
        Lang[] values = values();
        return values[(ordinal() + 1) % values.length];
    }

    /** Lenient parse for DB values; unknown/null falls back to Korean. */
    public static Lang fromString(String value) {
        if (value == null || value.isEmpty()) return KO;
        try {
            return valueOf(value);
        } catch (IllegalArgumentException e) {
            return KO;
        }
    }
}
