package com.infernalsuite.asp.level;

import java.util.Objects;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.concurrent.Executor;

/**
 * Serializes save commits for one world while allowing different worlds to
 * share a bounded executor. A failed revision is reported to its caller but
 * does not permanently block later revisions.
 *
 * <p>Memory is bounded per world: at most one commit is in flight and at most
 * one full-world snapshot waits behind it. A newer snapshot supersedes the
 * waiting one (it contains every change the older snapshot had), and every
 * receipt attached to the waiting slot completes only when that newer
 * snapshot is actually committed, or fails with its failure. A save is never
 * dropped or reported as successful before a commit that covers it.</p>
 */
final class OrderedSaveQueue {

    private final Executor executor;
    private Slot inFlight;
    private Slot waiting;

    OrderedSaveQueue(Executor executor) {
        this.executor = Objects.requireNonNull(executor, "executor");
    }

    CompletableFuture<Void> submit(CheckedRunnable operation) {
        Objects.requireNonNull(operation, "operation");
        Slot dispatch;
        CompletableFuture<Void> receipt;
        synchronized (this) {
            if (inFlight == null) {
                inFlight = new Slot(operation);
                dispatch = inFlight;
                receipt = inFlight.receipt;
            } else {
                if (waiting == null) {
                    waiting = new Slot(operation);
                } else {
                    waiting.operation = operation;
                }
                dispatch = null;
                receipt = waiting.receipt;
            }
        }
        if (dispatch != null) dispatch(dispatch);
        // A caller may cancel or otherwise complete its receipt while disk I/O
        // is still in flight. Never expose the private sequencing future:
        // cancelling it would release the next revision (or skip this commit).
        // Cancelling a receipt abandons observation, not an accepted save.
        return receipt.copy();
    }

    /** Number of snapshots currently retained (in flight + waiting); never above 2. */
    synchronized int retainedSnapshots() {
        return (inFlight == null ? 0 : 1) + (waiting == null ? 0 : 1);
    }

    private void dispatch(Slot slot) {
        try {
            executor.execute(() -> run(slot));
        } catch (RuntimeException rejected) {
            finish(slot, rejected);
        }
    }

    private void run(Slot slot) {
        CheckedRunnable operation;
        synchronized (this) {
            operation = slot.operation;
            slot.operation = null;
        }
        Throwable failure = null;
        try {
            operation.run();
        } catch (Throwable thrown) {
            failure = thrown;
        }
        finish(slot, failure);
    }

    private void finish(Slot slot, Throwable failure) {
        Slot next;
        synchronized (this) {
            slot.operation = null;
            next = waiting;
            waiting = null;
            inFlight = next;
        }
        if (failure == null) {
            slot.receipt.complete(null);
        } else {
            slot.receipt.completeExceptionally(failure instanceof CompletionException ? failure : new CompletionException(failure));
        }
        if (next != null) dispatch(next);
    }

    private static final class Slot {
        private final CompletableFuture<Void> receipt = new CompletableFuture<>();
        private CheckedRunnable operation;

        private Slot(CheckedRunnable operation) {
            this.operation = operation;
        }
    }

    @FunctionalInterface
    interface CheckedRunnable {
        void run() throws Exception;
    }
}
