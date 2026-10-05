package kr.meteus.server.modules;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.channels.FileChannel;
import java.nio.file.AtomicMoveNotSupportedException;
import java.nio.file.DirectoryStream;
import java.nio.file.FileAlreadyExistsException;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.StandardOpenOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Comparator;
import java.util.HexFormat;
import java.util.Set;
import java.util.stream.Stream;

/** Content-addressed extraction of bundled modules, so Paper loads each through its own plugin classloader. */
public final class ModuleCache {
    private ModuleCache() {
    }

    @FunctionalInterface
    public interface ResourceOpener {
        InputStream open(String resource) throws IOException;
    }

    /** Extracts a bundled module once per content hash and returns its file. */
    public static synchronized Path materialize(ModuleCatalog.Module module, Path cacheRoot, ResourceOpener opener) throws IOException {
        Path root = cacheRoot.toAbsolutePath().normalize();
        ensureDirectory(root);
        Path directory = root.resolve(module.sha256());
        ensureDirectory(directory);
        Path target = directory.resolve(module.fileName());
        Path lockPath = directory.resolve(".extract.lock");
        if (Files.isSymbolicLink(lockPath)) throw new IOException("Module lock is a symlink: " + lockPath);
        try (FileChannel channel = FileChannel.open(lockPath, StandardOpenOption.CREATE, StandardOpenOption.WRITE, LinkOption.NOFOLLOW_LINKS);
             var ignored = channel.lock()) {
            if (Files.exists(target, LinkOption.NOFOLLOW_LINKS)) {
                verify(module, target);
                return target;
            }
            Path temporary = Files.createTempFile(directory, ".extract-", ".tmp");
            try {
                MessageDigest digest = sha256();
                long count = 0;
                try (InputStream input = opener.open(module.resource());
                     OutputStream output = Files.newOutputStream(temporary)) {
                    if (input == null) throw new IOException("Missing module resource: " + module.resource());
                    byte[] buffer = new byte[64 * 1024];
                    int read;
                    while ((read = input.read(buffer)) != -1) {
                        count += read;
                        if (count > module.size()) throw new IOException("Module exceeds declared size: " + module.id());
                        digest.update(buffer, 0, read);
                        output.write(buffer, 0, read);
                    }
                }
                if (count != module.size() || !HexFormat.of().formatHex(digest.digest()).equals(module.sha256())) {
                    throw new IOException("Bundled module hash/size mismatch: " + module.id());
                }
                try {
                    Files.move(temporary, target, StandardCopyOption.ATOMIC_MOVE);
                } catch (AtomicMoveNotSupportedException e) {
                    Files.move(temporary, target);
                }
                return target;
            } finally {
                Files.deleteIfExists(temporary);
            }
        }
    }

    /** Removes cache entries for content hashes the current build no longer carries. */
    public static synchronized void prune(Path cacheRoot, Set<String> keepSha256) throws IOException {
        Path root = cacheRoot.toAbsolutePath().normalize();
        if (!Files.isDirectory(root, LinkOption.NOFOLLOW_LINKS)) return;
        try (DirectoryStream<Path> entries = Files.newDirectoryStream(root)) {
            for (Path entry : entries) {
                String name = entry.getFileName().toString();
                if (keepSha256.contains(name) || !Files.isDirectory(entry, LinkOption.NOFOLLOW_LINKS)) continue;
                try (Stream<Path> walk = Files.walk(entry)) {
                    for (Path path : walk.sorted(Comparator.reverseOrder()).toList()) {
                        Files.deleteIfExists(path);
                    }
                }
            }
        }
    }

    /** Checks a module file (bundled cache or development directory) against the catalog entry. */
    public static void verify(ModuleCatalog.Module module, Path path) throws IOException {
        if (!Files.isRegularFile(path, LinkOption.NOFOLLOW_LINKS) || Files.size(path) != module.size()) {
            throw new IOException("Module file type/size mismatch: " + path);
        }
        MessageDigest digest = sha256();
        try (InputStream input = Files.newInputStream(path, LinkOption.NOFOLLOW_LINKS)) {
            byte[] buffer = new byte[64 * 1024];
            int read;
            while ((read = input.read(buffer)) != -1) digest.update(buffer, 0, read);
        }
        if (!HexFormat.of().formatHex(digest.digest()).equals(module.sha256())) {
            throw new IOException("Module file hash mismatch: " + path);
        }
    }

    private static void ensureDirectory(Path path) throws IOException {
        if (Files.exists(path, LinkOption.NOFOLLOW_LINKS)) {
            if (!Files.isDirectory(path, LinkOption.NOFOLLOW_LINKS)) throw new IOException("Module cache is not a real directory: " + path);
        } else {
            try {
                Files.createDirectory(path);
            } catch (FileAlreadyExistsException e) {
                if (!Files.isDirectory(path, LinkOption.NOFOLLOW_LINKS)) throw e;
            }
        }
    }

    private static MessageDigest sha256() {
        try {
            return MessageDigest.getInstance("SHA-256");
        } catch (NoSuchAlgorithmException e) {
            throw new AssertionError(e);
        }
    }
}
