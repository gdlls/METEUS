package kr.meteus.core.stats;

import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.sql.SQLException;
import java.sql.SQLTransientConnectionException;
import java.util.concurrent.CompletionException;
import org.junit.jupiter.api.Test;

/** Which failures keep a match spooled for a retry and which set it aside (D50). */
class MatchRecorderTest {
    @Test
    void connectionProblemsAreRetried() {
        assertTrue(MatchRecorder.unreachable(new CompletionException(new SQLTransientConnectionException("pool timeout"))));
        assertTrue(MatchRecorder.unreachable(new CompletionException(new SQLException("refused", "08001"))));
        assertTrue(MatchRecorder.unreachable(new SQLException("shutting down", "57P01")));
        assertTrue(MatchRecorder.unreachable(new SQLException("too many", "53300")));
        assertTrue(MatchRecorder.unreachable(new SQLException("serialization", "40001")));
        assertTrue(MatchRecorder.unreachable(new RuntimeException(new java.net.ConnectException("down"))));
    }

    @Test
    void refusedMatchesAreSetAside() {
        assertFalse(MatchRecorder.unreachable(new CompletionException(new SQLException("violates check", "23514"))));
        assertFalse(MatchRecorder.unreachable(new SQLException("null value", "23502")));
        assertFalse(MatchRecorder.unreachable(new SQLException("bad syntax", "42601")));
    }
}
