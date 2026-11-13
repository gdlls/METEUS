package com.meteus.listener;

import org.bukkit.Bukkit;
import org.bukkit.plugin.Plugin;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.IdentityHashMap;

/**
 * 서버 목록 핑에 남은 Via 클라 프로토콜.
 * Via 는 컴파일 의존성이 없고, Paper 플러그인 클래스로더에서는 바로 보이지 않는다.
 * 없거나 읽기에 실패하면 null 이고, 호출자는 핑이 보고한 프로토콜을 쓴다.
 */
public final class ViaClientProtocol {

    private ViaClientProtocol() {}

    public static Integer read(Object client) {
        if (client == null) return null;
        ClassLoader loader = viaLoader();
        if (loader == null) return null;
        try {
            Class.forName("com.viaversion.viaversion.api.Via", true, loader);
            Object channel = findChannel(client, 0, new IdentityHashMap<>());
            if (channel == null) return null;
            Object pipeline = invoke(channel, "pipeline");
            if (pipeline == null) return null;
            Object handler = invoke(pipeline, "get", new Class<?>[]{String.class}, "via-encoder");
            if (handler == null) {
                handler = invoke(pipeline, "get", new Class<?>[]{String.class}, "via-decoder");
            }
            if (handler == null) return null;
            Object connection = findUserConnection(handler);
            if (connection == null) return null;
            Object info = invoke(connection, "getProtocolInfo");
            if (info == null) return null;
            Object version = invokeFirst(info, "protocolVersion", "getProtocolVersion");
            return positive(version);
        } catch (Throwable failed) {
            return null;
        }
    }

    private static ClassLoader viaLoader() {
        try {
            Class.forName("com.viaversion.viaversion.api.Via");
            return ViaClientProtocol.class.getClassLoader();
        } catch (Throwable ignored) {}
        try {
            Plugin via = Bukkit.getPluginManager().getPlugin("ViaVersion");
            if (via != null && via.isEnabled()) return via.getClass().getClassLoader();
        } catch (Throwable ignored) {}
        return null;
    }

    private static Object findChannel(Object node, int depth, IdentityHashMap<Object, Boolean> seen) {
        if (node == null || depth > 4 || seen.put(node, Boolean.TRUE) != null) return null;
        Object direct = invoke(node, "channel");
        if (direct != null && invoke(direct, "pipeline") != null) return direct;
        Class<?> type = node.getClass();
        while (type != null && type != Object.class) {
            for (Field field : type.getDeclaredFields()) {
                if (field.getType().isPrimitive() || field.getType().isEnum()) continue;
                Object child;
                try {
                    field.setAccessible(true);
                    child = field.get(node);
                } catch (Throwable ignored) {
                    continue;
                }
                if (child == null || child instanceof String || child instanceof Number || child instanceof Class<?>) continue;
                Object found = findChannel(child, depth + 1, seen);
                if (found != null) return found;
            }
            type = type.getSuperclass();
        }
        return null;
    }

    private static Object findUserConnection(Object handler) {
        Class<?> type = handler.getClass();
        while (type != null && type != Object.class) {
            for (Field field : type.getDeclaredFields()) {
                if (!field.getType().getName().contains("UserConnection")) continue;
                try {
                    field.setAccessible(true);
                    Object value = field.get(handler);
                    if (value != null) return value;
                } catch (Throwable ignored) {}
            }
            type = type.getSuperclass();
        }
        return null;
    }

    private static Object invoke(Object target, String name) {
        return invoke(target, name, new Class<?>[0]);
    }

    private static Object invoke(Object target, String name, Class<?>[] params, Object... args) {
        if (target == null) return null;
        try {
            Method method = target.getClass().getMethod(name, params);
            return method.invoke(target, args);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Object invokeFirst(Object target, String... names) {
        for (String name : names) {
            Object value = invoke(target, name);
            if (value != null) return value;
        }
        return null;
    }

    private static Integer positive(Object version) {
        if (version instanceof Number number) {
            int value = number.intValue();
            return value > 0 ? value : null;
        }
        if (version == null) return null;
        Object inner = invoke(version, "getVersion");
        if (inner instanceof Number number) {
            int value = number.intValue();
            return value > 0 ? value : null;
        }
        return null;
    }
}
