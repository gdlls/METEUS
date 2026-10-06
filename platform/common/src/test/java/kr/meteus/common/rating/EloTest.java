package kr.meteus.common.rating;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.Test;

class EloTest {
    @Test
    void equalPlayersMoveHalfK() {
        assertEquals(16, Elo.change(1000, 1000, true));
        assertEquals(-16, Elo.change(1000, 1000, false));
    }

    @Test
    void kFactorFollowsOwnRating() {
        assertEquals(32, Elo.kFactor(1599));
        assertEquals(24, Elo.kFactor(1600));
        assertEquals(16, Elo.kFactor(2000));
        assertEquals(10, Elo.kFactor(2400));
    }

    @Test
    void everyGameMovesAtLeastOnePoint() {
        assertEquals(1, Elo.change(4000, 0, true));
        assertEquals(-1, Elo.change(0, 4000, false));
    }

    @Test
    void ratingStaysInRange() {
        assertEquals(0, Elo.apply(5, -32));
        assertEquals(5000, Elo.apply(4995, 32));
    }

    @Test
    void twoSidePlacementMatchesOneOnOne() {
        int[] changes = Elo.placementChanges(new int[] {1200, 1000}, new int[] {1, 2});
        assertEquals(Elo.change(1200, 1000, true), changes[0]);
        assertEquals(Elo.change(1000, 1200, false), changes[1]);
    }

    @Test
    void placementOrderDecidesSigns() {
        int[] changes = Elo.placementChanges(new int[] {1000, 1000, 1000, 1000}, new int[] {1, 2, 3, 4});
        assertTrue(changes[0] > 0 && changes[3] < 0);
        assertTrue(changes[0] > changes[1] && changes[1] > changes[2] && changes[2] > changes[3]);
        assertEquals(0, changes[0] + changes[1] + changes[2] + changes[3]); // equal ratings: zero sum
    }

    @Test
    void sharedPlacementIsADraw() {
        int[] changes = Elo.placementChanges(new int[] {1000, 1000}, new int[] {1, 1});
        assertEquals(0, changes[0]);
        assertEquals(0, changes[1]);
    }
}
