package com.infernalsuite.asp.loaders.file;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.Comparator;

public final class FileLoaderContractMain {

    private FileLoaderContractMain() { }

    public static void main(String[] args) throws Exception {
        Path directory = Files.createTempDirectory("asp-file-loader-contract-");
        try {
            replacesAWorldWithTheCompleteNewPayload(directory);
            removesTheTemporaryFileWhenCommitFails(directory);
        } finally {
            try (var paths = Files.walk(directory)) {
                paths.sorted(Comparator.reverseOrder()).forEach(path -> {
                    try {
                        Files.deleteIfExists(path);
                    } catch (IOException failure) {
                        throw new IllegalStateException("Could not clean contract fixture " + path, failure);
                    }
                });
            }
        }
    }

    private static void replacesAWorldWithTheCompleteNewPayload(Path directory) throws Exception {
        FileLoader loader = new FileLoader(directory.toFile());
        loader.saveWorld("arena", new byte[] {1, 2, 3});
        byte[] replacement = new byte[128 * 1024];
        Arrays.fill(replacement, (byte) 0x5a);
        loader.saveWorld("arena", replacement);

        require(Arrays.equals(replacement, loader.readWorld("arena")), "replacement payload differs");
        require(noTemporaryFiles(directory), "successful commit left a temporary file");
    }

    private static void removesTheTemporaryFileWhenCommitFails(Path directory) throws Exception {
        FileLoader loader = new FileLoader(directory.toFile());
        Files.createDirectory(directory.resolve("blocked.slime"));
        try {
            loader.saveWorld("blocked", new byte[] {4, 5, 6});
            throw new IllegalStateException("commit unexpectedly replaced a directory");
        } catch (IOException expected) {
            require(Files.isDirectory(directory.resolve("blocked.slime")), "failed commit changed target");
            require(noTemporaryFiles(directory), "failed commit left a temporary file");
        }
    }

    private static boolean noTemporaryFiles(Path directory) throws IOException {
        try (var files = Files.list(directory)) {
            return files.noneMatch(path -> path.getFileName().toString().endsWith(".slime.tmp"));
        }
    }

    private static void require(boolean condition, String message) {
        if (!condition) throw new IllegalStateException(message);
    }
}
