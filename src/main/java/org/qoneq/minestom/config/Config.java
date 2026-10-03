package org.qoneq.minestom.config;

import org.yaml.snakeyaml.Yaml;
import org.yaml.snakeyaml.LoaderOptions;
import org.yaml.snakeyaml.constructor.SafeConstructor;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileWriter;
import java.io.IOException;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

public class Config {
	public static final String DEFAULT_SERVER_MOTD =
			"                    <gradient:#FFEB84:#FFB908><bold>METEUS</bold></gradient> <gray>[1.20.4+]<newline>"
					+ "                <red><bold>FFA</bold></red> <dark_gray>| <yellow><bold>듀얼</bold></yellow> <dark_gray>| <light_purple><bold>파티</bold></light_purple> <dark_gray>| <green><bold>길드</bold></green>";

	public static String sanitizeYamlText(String text) {
		if (text == null || text.isEmpty()) return text;
		StringBuilder sanitized = null;
		for (int offset = 0; offset < text.length();) {
			int codePoint = text.codePointAt(offset);
			int width = Character.charCount(codePoint);
			if (!isYamlPrintable(codePoint)) {
				if (sanitized == null) {
					sanitized = new StringBuilder(text.length());
					sanitized.append(text, 0, offset);
				}
			} else if (sanitized != null) {
				sanitized.appendCodePoint(codePoint);
			}
			offset += width;
		}
		return sanitized == null ? text : sanitized.toString();
	}

	public static boolean isYamlPrintable(char character) {
		return isYamlPrintable((int) character);
	}

	public static boolean isYamlPrintable(int codePoint) {
		return codePoint == 0x09 || codePoint == 0x0A || codePoint == 0x0D
				|| (codePoint >= 0x20 && codePoint <= 0x7E)
				|| codePoint == 0x85
				|| (codePoint >= 0xA0 && codePoint <= 0xD7FF)
				|| (codePoint >= 0xE000 && codePoint <= 0xFFFD)
				|| (codePoint >= 0x10000 && codePoint <= 0x10FFFF);
	}
    private Map<String, Object> values = new ConcurrentHashMap<>();
    private final File configFile;
    private final Yaml yaml = createSafeYaml();

    private static Yaml createSafeYaml() {
        LoaderOptions options = new LoaderOptions();
        options.setAllowDuplicateKeys(false);
        options.setMaxAliasesForCollections(20);
        options.setNestingDepthLimit(32);
        options.setCodePointLimit(1_000_000);
        return new Yaml(new SafeConstructor(options));
    }

    public Config() {
        this("config.yml");
    }

    /**
     * 지정된 경로의 YAML 설정을 읽는다. (테스트/멀티 환경용 — 기본은 {@code config.yml})
     *
     * @param path config 파일 경로 (작업 디렉토리 기준)
     */
    public Config(String path) {
        this.configFile = new File(path);
        loadConfig();
        setDefaults();
        save(); // 항상 저장하여 최신 상태 유지
    }

    @SuppressWarnings("unchecked")
    private void loadConfig() {
        if (configFile.exists()) {
            try (FileInputStream inputStream = new FileInputStream(configFile)) {
                Map<String, Object> yamlData = yaml.load(inputStream);
                if (yamlData != null) {
                    flattenMap("", yamlData);
                }
            } catch (IOException e) {
                System.err.println("Failed to load config.yml: " + e.getMessage());
            }
        }
    }

    @SuppressWarnings("unchecked")
    private void flattenMap(String prefix, Map<String, Object> map) {
        for (Map.Entry<String, Object> entry : map.entrySet()) {
            String key = prefix.isEmpty() ? entry.getKey() : prefix + "." + entry.getKey();
            Object value = entry.getValue();
            if (value instanceof Map) {
                flattenMap(key, (Map<String, Object>) value);
            } else {
                values.put(key, value);
            }
        }
    }

    private void setDefaults() {
        // Emergency settings
        addDefault("emergency.tps-threshold", 15.0);
        addDefault("emergency.ping-threshold", 300);

        // Economy settings
        addDefault("economy.kill-reward", 5);

        // Ban settings
        addDefault("ban.disconnect-initial", "1d");
        addDefault("ban.disconnect-increments", new String[]{"3d", "7d", "30d", "90d", "180d", "365d", "730d", "2190d", "permanent"});

        // Server settings
        addDefault("server.max-players", 2026);
        addDefault("server.port", 48029);
        addDefault("server.online-mode", true);

        // MOTD settings
        addDefault("server_motd", DEFAULT_SERVER_MOTD);

        // Scoreboard settings
        addDefault("scoreboard.title", "&#FFEB84&lM&#FFE16B&lE&#FFD752&lT&#FFCD3A&lE&#FFC321&lU&#FFB908&lS");
        addDefault("scoreboard.server-name", "METEUS");

        // Combat settings
        addDefault("combat.tag-duration", 15);
        addDefault("combat.axe-shield-disable", true);
        // Paper `unsupported-settings.update-equipment-on-player-actions`와 동일한
        // 메커니즘. true(기본, 바닐라 1.21.11)면 아이템 스왑 직후 같은 틱의 공격이
        // 직전 무기의 속성으로 계산되어 속성 스왑(격파스왑)과 도끼 스왑 방패 스턴이
        // 가능하다. false면 Paper의 수정처럼 스왑 즉시 쿨다운을 리셋하고 현재 속성을
        // 읽어 스왑 트릭을 차단한다.
        addDefault("combat.allow-attribute-swapping", true);
        // Paper `unsupported-settings.skip-vanilla-damage-tick-when-shield-blocked`
        // (MC-268147)와 동일한 메커니즘. true(기본)면 방패로 완전 차단된 히트가
        // 무적 틱을 남기지 않아 '도끼 → 방패 스턴(5초 디스에이블) → 연타' 콤보가
        // 깔끔하게 동작한다 (매 히트 차단 사운드/넉백/방패 내구도 적용). false면
        // 바닐라처럼 차단 히트도 무적을 소모해 차단이 0.5초 간격으로만 온전히
        // 처리되고 후속타가 약화된다.
        addDefault("combat.skip-damage-tick-when-shield-blocked", false);

        // Replay / report settings
        addDefault("replay.enabled", true);
        addDefault("replay.interval-ticks", 2);
        addDefault("replay.retention-seconds", 300);
        addDefault("replay.default-capture-seconds", 90);
        addDefault("replay.max-capture-seconds", 300);
        addDefault("replay.cooldown-seconds", 30);
        addDefault("replay.directory", "replays");

        // Messages
        addDefault("messages.killstreak", "&b%player%&f님이 &e%streak%연속 킬&f 중입니다!");
        addDefault("messages.killstreak-1000", "&a&k|&6&k|&e&k|&b&k| &d%player%님이 1000연속 킬을 달성했습니다! &b&k|&e&k|&6&k|&a&k|");

        // Ping settings
        addDefault("ping.limit", 500);

        // Proxy settings
        addDefault("proxy.type", "meteus");
        addDefault("proxy.auto-launch", true);
        addDefault("proxy.install-dir", "proxy-runtime");
        addDefault("proxy.bind-host", "0.0.0.0");
        addDefault("proxy.bind-port", 48108);
        addDefault("proxy.default-backend-group", "lobby");
        addDefault("proxy.backends", new String[]{"pvp-1|127.0.0.1|48029|lobby"});
        addDefault("proxy.connect-timeout-millis", 2000);
        addDefault("proxy.health-interval-seconds", 3);
        addDefault("proxy.forwarding-secret", "");
        addDefault("proxy.velocity-secret", "");
        addDefault("proxy.haproxy-protocol", false);
        addDefault("proxy.tcpshield.enabled", false);
        addDefault("proxy.tcpshield.allowed-cidrs", new String[]{"127.0.0.1/32"});

        // Cluster settings
        addDefault("cluster.enabled", false);
        addDefault("cluster.role", "backend");
        addDefault("cluster.server-id", "pvp-1");
        addDefault("cluster.lobby-server", "lobby-1");
        addDefault("cluster.graceful-shutdown-seconds", 30);



        addDefault("security.packet-guard.enabled", true);


        // Rules
        addDefault("rules", new String[]{});
    }

    private void addDefault(String path, Object defaultValue) {
        if (!values.containsKey(path)) {
            values.put(path, defaultValue);
        }
    }

    public int getInt(String path, int defaultValue) {
        Object value = values.get(path);
        int result = defaultValue;
        if (value instanceof Number) {
            result = ((Number) value).intValue();
        }
        
        if (path.contains("port")) {
            if (result < 1024 || result > 65535) {
                System.err.println("WARNING: Port " + result + " out of range (1024-65535) for " + path + ". Using default " + defaultValue);
                return defaultValue;
            }
        }
        if (path.contains("pool")) {
            if (result < 1 || result > 100) {
                System.err.println("WARNING: Pool size " + result + " out of range (1-100) for " + path + ". Using default " + defaultValue);
                return defaultValue;
            }
        }
        return result;
    }

    public double getDouble(String path, double defaultValue) {
        Object value = values.get(path);
        if (value instanceof Number) {
            return ((Number) value).doubleValue();
        }
        return defaultValue;
    }

    public String getString(String path, String defaultValue) {
        Object value = values.get(path);
        return value != null ? value.toString() : defaultValue;
    }

    public boolean getBoolean(String path, boolean defaultValue) {
        Object value = values.get(path);
        if (value instanceof Boolean) {
            return (Boolean) value;
        }
        if (value instanceof String) {
            return Boolean.parseBoolean((String) value);
        }
        return defaultValue;
    }

    public String[] getStringList(String path) {
        Object value = values.get(path);
        if (value instanceof String[]) {
            return (String[]) value;
        }
        if (value instanceof java.util.List) {
            return ((java.util.List<?>) value).stream().map(Object::toString).toArray(String[]::new);
        }
        return new String[0];
    }

    public void set(String path, Object value) {
        values.put(path, value);
    }

    private final java.util.concurrent.ExecutorService saveExecutor = java.util.concurrent.Executors.newSingleThreadExecutor();
    private final java.util.concurrent.atomic.AtomicBoolean savePending = new java.util.concurrent.atomic.AtomicBoolean(false);

    public void save() {
        if (savePending.compareAndSet(false, true)) {
            saveExecutor.execute(() -> {
                try {
                    Thread.sleep(500); // 500ms debounce
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                }
                savePending.set(false);
                performSave();
            });
        }
    }

    private synchronized void performSave() {
        try (FileWriter writer = new FileWriter(configFile)) {
            Map<String, Object> treeMap = new HashMap<>();
            for (Map.Entry<String, Object> entry : values.entrySet()) {
                buildTree(treeMap, entry.getKey(), entry.getValue());
            }
            yaml.dump(treeMap, writer);
        } catch (IOException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    @SuppressWarnings("unchecked")
    private void buildTree(Map<String, Object> tree, String path, Object value) {
        String[] parts = path.split("\\.");
        Map<String, Object> current = tree;
        for (int i = 0; i < parts.length - 1; i++) {
            current = (Map<String, Object>) current.computeIfAbsent(parts[i], k -> new HashMap<String, Object>());
        }
        current.put(parts[parts.length - 1], value);
    }
}
