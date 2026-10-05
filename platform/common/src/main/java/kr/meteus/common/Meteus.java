package kr.meteus.common;

/** Constants shared by the proxy and every server module. */
public final class Meteus {
    /** System property naming the server's role (lobby, pvp, bedwars, skywars, arcade, build). */
    public static final String ROLE_PROPERTY = "meteus.role";
    /** System property naming this server instance (lobby-1, bedwars-2, ...). */
    public static final String INSTANCE_PROPERTY = "meteus.instance";

    private Meteus() {
    }

    public static String role() {
        return System.getProperty(ROLE_PROPERTY, "dev");
    }

    public static String instance() {
        return System.getProperty(INSTANCE_PROPERTY, role());
    }
}
