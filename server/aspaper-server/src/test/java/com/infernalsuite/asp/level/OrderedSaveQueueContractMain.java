package com.infernalsuite.asp.level;

import java.io.IOException;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.Consumer;

/** Deterministic save ordering checks, runnable without booting Minecraft. */
public final class OrderedSaveQueueContractMain {
    private static int checks;

    public static void main(String[] args) {
        receiptMutationCannotSkipCommit("cancel", receipt -> receipt.cancel(true));
        receiptMutationCannotSkipCommit("complete", receipt -> receipt.complete(null));
        receiptMutationCannotSkipCommit("exception", receipt -> receipt.completeExceptionally(new IOException("caller")));
        failedCommitDoesNotPoisonLaterSave();
        rejectedSubmissionIsVisibleAndRecoverable();
        waitingSnapshotsAreCoalescedAndBounded();
        coalescedFailureReachesEveryWaiter();
        rejectedFollowUpFailsOnlyWaitingReceipts();
        System.out.println("ASP_SAVE_QUEUE_CONTRACT_PASS assertions=" + checks);
    }

    private static void receiptMutationCannotSkipCommit(String label, Consumer<CompletableFuture<Void>> mutate) {
        ArrayDeque<Runnable> tasks = new ArrayDeque<>();
        OrderedSaveQueue queue = new OrderedSaveQueue(tasks::add);
        List<Integer> commits = new ArrayList<>();
        CompletableFuture<Void> first = queue.submit(() -> commits.add(1));
        mutate.accept(first);
        CompletableFuture<Void> second = queue.submit(() -> commits.add(2));
        check(tasks.size() == 1, label + ": next save was dispatched before the first committed");
        check(!second.isDone(), label + ": second save prematurely completed");
        tasks.remove().run();
        check(commits.equals(List.of(1)), label + ": cancelled/changed receipt discarded an accepted save");
        check(tasks.size() == 1, label + ": second save did not become runnable after first commit");
        tasks.remove().run();
        second.join();
        check(commits.equals(List.of(1, 2)), label + ": commit order changed");
    }

    private static void failedCommitDoesNotPoisonLaterSave() {
        ArrayDeque<Runnable> tasks = new ArrayDeque<>();
        OrderedSaveQueue queue = new OrderedSaveQueue(tasks::add);
        IOException diskFailure = new IOException("disk full");
        CompletableFuture<Void> first = queue.submit(() -> { throw diskFailure; });
        CompletableFuture<Void> second = queue.submit(() -> { });
        tasks.remove().run();
        try {
            first.join();
            throw new AssertionError("I/O failure reported as success");
        } catch (CompletionException failure) {
            check(failure.getCause() == diskFailure, "original I/O failure not propagated");
        }
        check(!second.isDone(), "later save completed before executor ran it");
        tasks.remove().run();
        second.join();
        check(second.isDone(), "failed revision poisoned later save");
    }

    private static void rejectedSubmissionIsVisibleAndRecoverable() {
        AtomicInteger attempts = new AtomicInteger();
        OrderedSaveQueue queue = new OrderedSaveQueue(task -> {
            if (attempts.getAndIncrement() == 0) throw new RejectedExecutionException("full");
            task.run();
        });
        boolean rejected = false;
        try { queue.submit(() -> { }).join(); }
        catch (RejectedExecutionException | CompletionException failure) { rejected = true; }
        check(rejected, "executor rejection reported as success");
        queue.submit(() -> { }).join();
        check(attempts.get() == 2, "submission after rejection did not recover");
    }

    private static void waitingSnapshotsAreCoalescedAndBounded() {
        ArrayDeque<Runnable> tasks = new ArrayDeque<>();
        OrderedSaveQueue queue = new OrderedSaveQueue(tasks::add);
        List<Integer> commits = new ArrayList<>();
        CompletableFuture<Void> first = queue.submit(() -> commits.add(1));
        List<CompletableFuture<Void>> later = new ArrayList<>();
        for (int revision = 2; revision <= 50; revision++) {
            int value = revision;
            later.add(queue.submit(() -> commits.add(value)));
            check(queue.retainedSnapshots() <= 2, "retained snapshots exceeded bound at revision " + revision);
        }
        check(tasks.size() == 1, "coalesced saves were dispatched concurrently");
        tasks.remove().run();
        first.join();
        for (CompletableFuture<Void> receipt : later) {
            check(!receipt.isDone(), "superseded receipt completed before its covering commit");
        }
        check(tasks.size() == 1, "latest snapshot was not dispatched after in-flight commit");
        tasks.remove().run();
        for (CompletableFuture<Void> receipt : later) receipt.join();
        check(commits.equals(List.of(1, 50)), "latest snapshot not committed or stale snapshot committed: " + commits);
        check(queue.retainedSnapshots() == 0, "queue retained a snapshot after draining");
    }

    private static void coalescedFailureReachesEveryWaiter() {
        ArrayDeque<Runnable> tasks = new ArrayDeque<>();
        OrderedSaveQueue queue = new OrderedSaveQueue(tasks::add);
        IOException diskFailure = new IOException("disk full");
        queue.submit(() -> { });
        CompletableFuture<Void> second = queue.submit(() -> { });
        CompletableFuture<Void> third = queue.submit(() -> { throw diskFailure; });
        tasks.remove().run();
        tasks.remove().run();
        for (CompletableFuture<Void> receipt : List.of(second, third)) {
            try {
                receipt.join();
                throw new AssertionError("coalesced failure reported as success");
            } catch (CompletionException failure) {
                check(failure.getCause() == diskFailure, "coalesced waiter lost original failure");
            }
        }
    }

    private static void rejectedFollowUpFailsOnlyWaitingReceipts() {
        ArrayDeque<Runnable> tasks = new ArrayDeque<>();
        AtomicInteger dispatches = new AtomicInteger();
        OrderedSaveQueue queue = new OrderedSaveQueue(task -> {
            if (dispatches.getAndIncrement() == 1) throw new RejectedExecutionException("full");
            tasks.add(task);
        });
        CompletableFuture<Void> first = queue.submit(() -> { });
        CompletableFuture<Void> second = queue.submit(() -> { });
        tasks.remove().run();
        first.join();
        check(second.isCompletedExceptionally(), "rejected follow-up save reported as success");
        check(queue.retainedSnapshots() == 0, "rejected follow-up left a retained snapshot");
        queue.submit(() -> { });
        check(tasks.size() == 1, "queue did not recover after rejected follow-up");
    }

    private static void check(boolean condition, String message) {
        checks++;
        if (!condition) throw new AssertionError(message);
    }
}
