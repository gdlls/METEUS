package com.infernalsuite.asp.level;

import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.Test;

import java.io.IOException;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

class OrderedSaveQueueTest {

    private final ExecutorService executor = Executors.newFixedThreadPool(2);

    @AfterEach
    void closeExecutor() throws InterruptedException {
        executor.shutdownNow();
        assertTrue(executor.awaitTermination(5, TimeUnit.SECONDS));
    }

    @Test
    void laterRevisionCannotCommitBeforeEarlierRevision() throws Exception {
        OrderedSaveQueue queue = new OrderedSaveQueue(executor);
        CountDownLatch firstStarted = new CountDownLatch(1);
        CountDownLatch releaseFirst = new CountDownLatch(1);
        CountDownLatch secondStarted = new CountDownLatch(1);
        List<Integer> commits = new CopyOnWriteArrayList<>();

        var first = queue.submit(() -> {
            firstStarted.countDown();
            assertTrue(releaseFirst.await(5, TimeUnit.SECONDS));
            commits.add(1);
        });
        assertTrue(firstStarted.await(5, TimeUnit.SECONDS));

        var second = queue.submit(() -> {
            secondStarted.countDown();
            commits.add(2);
        });
        assertFalse(secondStarted.await(100, TimeUnit.MILLISECONDS));

        releaseFirst.countDown();
        first.get(5, TimeUnit.SECONDS);
        second.get(5, TimeUnit.SECONDS);
        assertEquals(List.of(1, 2), commits);
    }

    @Test
    void failedRevisionIsVisibleAndDoesNotBlockNextRevision() throws Exception {
        OrderedSaveQueue queue = new OrderedSaveQueue(executor);
        var failed = queue.submit(() -> {
            throw new IOException("disk unavailable");
        });
        var next = queue.submit(() -> { });

        assertThrows(Exception.class, () -> failed.get(5, TimeUnit.SECONDS));
        next.get(5, TimeUnit.SECONDS);
        assertTrue(next.isDone());
    }
}
