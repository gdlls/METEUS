package org.qoneq.minestom.proxy;

import org.qoneq.minestom.config.Config;

public final class MeteusProxyMain {
    private MeteusProxyMain() {
    }

    public static void main(String[] args) throws Exception {
        Config config = new Config();
        ProxyRuntimeConfig runtimeConfig = ProxyRuntimeConfig.fromConfig(config);
        MeteusTcpProxy proxy = new MeteusTcpProxy(runtimeConfig);

        Runtime.getRuntime().addShutdownHook(new Thread(proxy::stop, "MeteusProxyShutdown"));
        proxy.start();
    }
}
