package org.qoneq.minestom.model;

import org.qoneq.minestom.rank.Rank;
import org.qoneq.minestom.rank.Tier;
import org.qoneq.minestom.kit.PVPKit;
import java.util.*;

public class PlayerStats {
	private long changeRevision = 0L;
	public long getChangeRevision() { return changeRevision; }
	public void clearDirtyIfRevision(long r) { if (changeRevision == r) dirty = false; }
	public String serializeRecentEloGains() {
		StringJoiner sj = new StringJoiner(",");
		for (Map.Entry<UUID, List<Long>> entry : recentEloGains.entrySet()) {
			for (Long time : entry.getValue()) {
				sj.add(entry.getKey().toString() + ":" + time);
			}
		}
		return sj.toString();
	}
	public String serializeKitDailyStreaks() {
		StringJoiner sj = new StringJoiner(",");
		for (Map.Entry<String, Integer> entry : kitDailyStreaks.entrySet()) {
			sj.add(entry.getKey() + ":" + entry.getValue());
		}
		return sj.toString();
	}
	public String serializeKitBestStreaks() {
		StringJoiner sj = new StringJoiner(",");
		for (Map.Entry<String, Integer> entry : kitBestStreaks.entrySet()) {
			sj.add(entry.getKey() + ":" + entry.getValue());
		}
		return sj.toString();
	}
	public void deserializeRecentEloGains(String s) {
		recentEloGains.clear();
		if (s != null && !s.isEmpty()) {
			for (String part : s.split(",")) {
				String[] split = part.split(":");
				if (split.length == 2) {
					try {
						UUID uuid = UUID.fromString(split[0]);
						long time = Long.parseLong(split[1]);
						recentEloGains.computeIfAbsent(uuid, k -> new ArrayList<>()).add(time);
					} catch (Exception ignored) {}
				}
			}
		}
	}
	public void loadKitStreakState(String daily, String best, long lastReset) {
		kitDailyStreaks.clear();
		kitBestStreaks.clear();
		if (daily != null && !daily.isEmpty()) {
			for (String part : daily.split(",")) {
				String[] split = part.split(":");
				if (split.length == 2) {
					try { kitDailyStreaks.put(split[0], Integer.parseInt(split[1])); } catch (Exception ignored) {}
				}
			}
		}
		if (best != null && !best.isEmpty()) {
			for (String part : best.split(",")) {
				String[] split = part.split(":");
				if (split.length == 2) {
					try { kitBestStreaks.put(split[0], Integer.parseInt(split[1])); } catch (Exception ignored) {}
				}
			}
		}
		this.lastStreakReset = lastReset;
	}
    private UUID uuid;
    private String name;
    private int kills;
    private int deaths;
    private int coins;
    private Rank rank = Rank.DEFAULT;
    private long lastAttendanceTime;

    private int periodicKills;
    private long lastPeriodicReset;
    private Set<String> completedPeriodicQuests = new HashSet<>();
    private Set<String> completedQuests = new HashSet<>();
    private org.qoneq.minestom.cosmetic.PlayerCosmetics cosmetics = new org.qoneq.minestom.cosmetic.PlayerCosmetics();

    private String clan = "";
    private long totalPlayTime;
    private long monthlyPlayTime;
    private int tokens;

    private int currentKillstreak;
    private int bestKillstreak;
    private boolean firstJoin = true;

    private int currentWinStreak;
    private int bestWinStreak;
    private int totalWins;

    private boolean stealthed = false;
    private boolean emergencyEnabled = true;
    private boolean inCombat = false;
    private long combatTagExpiry;
    private int duelWins;
    private int duelLosses;
    private int duelWinStreak;
    private int bestDuelWinStreak;
    private boolean onlySeeSameKit = true;
    private int elo = 0;
    private Map<PVPKit, Integer> kitElos = new EnumMap<>(PVPKit.class);
    private boolean eloCalibrated = false;
    private boolean showTier = true;
    private boolean showGuild = false;
    private boolean dirty = false;
    
    // Kit-specific daily streaks (resets daily)
    private Map<String, Integer> kitDailyStreaks = new HashMap<>();
    private long lastStreakReset = System.currentTimeMillis();
    
    // Kit-specific best streaks (all-time)
    private Map<String, Integer> kitBestStreaks = new HashMap<>();

    // UUID of the defeated opponent -> list of kill timestamps for ELO manipulation prevention
    private transient Map<UUID, List<Long>> recentEloGains = new HashMap<>();

    public PlayerStats() {
    }

    public void markDirty() {
        this.dirty = true;
        this.changeRevision++;
    }

    public boolean isDirty() {
        return dirty;
    }

    public void clearDirty() {
        this.dirty = false;
    }

    public boolean isOnlySeeSameKit() {
        return onlySeeSameKit;
    }

    public void setOnlySeeSameKit(boolean onlySeeSameKit) {
        this.onlySeeSameKit = onlySeeSameKit;
        markDirty();
    }

    public UUID getUuid() {
        return uuid;
    }

    public void setUuid(UUID uuid) {
        this.uuid = uuid;
    }

    public String getName() {
        return name;
    }

    public void setName(String name) {
        this.name = name;
        markDirty();
    }

    public Tier getTier() {
        return Tier.getTierByElo(getElo());
    }

    public int getElo() {
        return getAverageKitElo();
    }

    public void setElo(int elo) {
        this.elo = elo;
        markDirty();
    }

    public int getKitElo(PVPKit kit) {
        if (kit == null) return getElo();
        return kitElos.getOrDefault(kit, elo);
    }

    public void setKitElo(PVPKit kit, int elo) {
        if (kit == null) {
            setElo(elo);
            return;
        }
        initializeMissingKitElos();
        kitElos.put(kit, Math.max(0, elo));
        this.elo = getAverageKitElo();
        markDirty();
    }

    public Tier getKitTier(PVPKit kit) {
        return Tier.getTierByElo(getKitElo(kit));
    }

    public int getAverageKitElo() {
        int total = 0;
        PVPKit[] kits = PVPKit.values();
        for (PVPKit kit : kits) {
            total += getKitElo(kit);
        }
        return Math.round((float) total / kits.length);
    }

    public Map<PVPKit, Integer> getKitElos() {
        return new EnumMap<>(kitElos);
    }

    public void setKitElos(Map<PVPKit, Integer> kitElos) {
        this.kitElos.clear();
        if (kitElos != null) {
            kitElos.forEach((kit, value) -> {
                if (kit != null && value != null) {
                    this.kitElos.put(kit, Math.max(0, value));
                }
            });
        }
        initializeMissingKitElos();
        this.elo = getAverageKitElo();
        markDirty();
    }

    public String serializeKitElos() {
        if (kitElos.isEmpty()) return "";
        StringJoiner joiner = new StringJoiner(",");
        for (Map.Entry<PVPKit, Integer> entry : kitElos.entrySet()) {
            joiner.add(entry.getKey().name() + ":" + entry.getValue());
        }
        return joiner.toString();
    }

    public void deserializeKitElos(String serialized) {
        kitElos.clear();
        if (serialized != null && !serialized.isBlank()) {
            for (String entry : serialized.split(",")) {
                String[] split = entry.split(":");
                if (split.length != 2) continue;
                try {
                    kitElos.put(PVPKit.valueOf(split[0]), Math.max(0, Integer.parseInt(split[1])));
                } catch (Exception ignored) {
                }
            }
        }
        initializeMissingKitElos();
        this.elo = getAverageKitElo();
        markDirty();
    }

    public boolean isEloCalibrated() {
        return eloCalibrated;
    }

    public void setEloCalibrated(boolean eloCalibrated) {
        this.eloCalibrated = eloCalibrated;
        markDirty();
    }

    public void calibrateInitialKitElosFromStats() {
        int calibratedElo = calculateInitialEloFromStats();
        kitElos.clear();
        for (PVPKit kit : PVPKit.values()) {
            kitElos.put(kit, calibratedElo);
        }
        this.elo = calibratedElo;
        this.eloCalibrated = true;
        markDirty();
    }

    public static int calculateInitialEloFromStats(int kills, int deaths, int duelWins, int duelLosses,
                                                   int bestKillstreak, int bestDuelWinStreak) {
        int combatSamples = Math.max(0, kills) + Math.max(0, deaths);
        int duelGames = Math.max(0, duelWins) + Math.max(0, duelLosses);
        int samples = Math.max(combatSamples, duelGames);
        if (samples < 10) return 0;

        double killShare = combatSamples > 0 ? (double) Math.max(0, kills) / combatSamples : 0.5D;
        double duelShare = duelGames > 0 ? (double) Math.max(0, duelWins) / duelGames : killShare;
        double performance = duelGames > 0 ? killShare * 0.45D + duelShare * 0.55D : killShare;
        int bestStreak = Math.max(bestKillstreak, bestDuelWinStreak);

        double performanceScore = (performance - 0.5D) * 3200.0D;
        double sampleScore = Math.min(300.0D, Math.log1p(samples) * 45.0D);
        double streakScore = Math.min(300.0D, Math.max(0, bestStreak) * 18.0D);

        return Math.clamp((int) Math.round(performanceScore + sampleScore + streakScore), 0, 5000);
    }

    public int calculateInitialEloFromStats() {
        return calculateInitialEloFromStats(kills, deaths, duelWins, duelLosses, bestKillstreak, bestDuelWinStreak);
    }

    private void initializeMissingKitElos() {
        if (kitElos.isEmpty()) {
            for (PVPKit kit : PVPKit.values()) {
                kitElos.put(kit, elo);
            }
            return;
        }
        for (PVPKit kit : PVPKit.values()) {
            kitElos.putIfAbsent(kit, elo);
        }
    }

    public boolean isShowTier() {
        return showTier;
    }

    public void setShowTier(boolean showTier) {
        this.showTier = showTier;
        markDirty();
    }

    public boolean isShowGuild() {
        return showGuild;
    }

    public void setShowGuild(boolean showGuild) {
        this.showGuild = showGuild;
        markDirty();
    }

    public int getKills() {
        return kills;
    }

    public void setKills(int kills) {
        this.kills = kills;
        markDirty();
    }

    public void addKill() {
        this.kills++;
        this.periodicKills++;
        this.currentKillstreak++;
        if (currentKillstreak > bestKillstreak)
            bestKillstreak = currentKillstreak;
        markDirty();
    }

    public int getDeaths() {
        return deaths;
    }

    public void setDeaths(int deaths) {
        this.deaths = deaths;
        markDirty();
    }

    public void addDeath() {
        this.deaths++;
        this.currentKillstreak = 0;
        markDirty();
    }

    public double getKDRatio() {
        if (deaths == 0)
            return kills;
        return (double) kills / deaths;
    }

    public int getCurrentKillstreak() {
        return currentKillstreak;
    }

    public void setCurrentKillstreak(int currentKillstreak) {
        this.currentKillstreak = currentKillstreak;
        markDirty();
    }

    public int getBestKillstreak() {
        return bestKillstreak;
    }

    public void setBestKillstreak(int bestKillstreak) {
        this.bestKillstreak = bestKillstreak;
        markDirty();
    }

    public int getCoins() {
        return coins;
    }

    public void setCoins(int coins) {
        this.coins = Math.max(0, coins);
        markDirty();
    }

    public void addCoins(int amount) {
        if (amount <= 0) return;
        this.coins = (int) Math.min(Integer.MAX_VALUE, (long) this.coins + amount);
        markDirty();
    }

    public void removeCoins(int amount) {
        if (amount <= 0) return;
        this.coins = Math.max(0, this.coins - amount);
        markDirty();
    }

    public int getTokens() {
        return tokens;
    }

    public void setTokens(int tokens) {
        this.tokens = Math.max(0, tokens);
        markDirty();
    }

    public void addTokens(int amount) {
        if (amount <= 0) return;
        this.tokens = (int) Math.min(Integer.MAX_VALUE, (long) this.tokens + amount);
        markDirty();
    }

    public void removeTokens(int amount) {
        if (amount <= 0) return;
        this.tokens = Math.max(0, this.tokens - amount);
        markDirty();
    }

    public Rank getRank() {
        return rank;
    }

    public void setRank(Rank rank) {
        this.rank = rank;
        markDirty();
    }

    public long getLastAttendanceTime() {
        return lastAttendanceTime;
    }

    public void setLastAttendanceTime(long time) {
        this.lastAttendanceTime = time;
        markDirty();
    }

    public Set<String> getCompletedQuests() {
        return completedQuests;
    }

    public void setCompletedQuests(Set<String> quests) {
        this.completedQuests = quests;
    }

    public int getPeriodicKills() {
        return periodicKills;
    }

    public void setPeriodicKills(int kills) {
        this.periodicKills = kills;
        markDirty();
    }

    public long getLastPeriodicReset() {
        return lastPeriodicReset;
    }

    public void setLastPeriodicReset(long time) {
        this.lastPeriodicReset = time;
        markDirty();
    }

    public Set<String> getCompletedPeriodicQuests() {
        return completedPeriodicQuests;
    }

    public void setCompletedPeriodicQuests(Set<String> quests) {
        this.completedPeriodicQuests = quests;
    }

    public String getClan() {
        return clan;
    }

    public void setClan(String clan) {
        this.clan = clan;
        markDirty();
    }

    public long getTotalPlayTime() {
        return totalPlayTime;
    }

    public void setTotalPlayTime(long time) {
        this.totalPlayTime = time;
        markDirty();
    }

    public long getMonthlyPlayTime() {
        return monthlyPlayTime;
    }

    public void setMonthlyPlayTime(long time) {
        this.monthlyPlayTime = time;
        markDirty();
    }

    public void addPlayTime(long time) {
        this.totalPlayTime += time;
        this.monthlyPlayTime += time;
        markDirty();
    }

    public int getTotalPlayTimeHours() {
        return (int) (totalPlayTime / 3600000);
    }

    public org.qoneq.minestom.cosmetic.PlayerCosmetics getCosmetics() {
        return cosmetics;
    }

    public void setCosmetics(org.qoneq.minestom.cosmetic.PlayerCosmetics cosmetics) {
        this.cosmetics = cosmetics;
    }

    public int getBestWinStreak() {
        return bestWinStreak;
    }

    public void setBestWinStreak(int streak) {
        this.bestWinStreak = streak;
        markDirty();
    }

    public int getCurrentWinStreak() {
        return currentWinStreak;
    }

    public void setCurrentWinStreak(int streak) {
        this.currentWinStreak = streak;
        markDirty();
    }

    public int getTotalWins() {
        return totalWins;
    }

    public void setTotalWins(int wins) {
        this.totalWins = wins;
        markDirty();
    }

    public void addWin() {
        this.totalWins++;
        this.currentWinStreak++;
        if (currentWinStreak > bestWinStreak)
            bestWinStreak = currentWinStreak;
        markDirty();
    }

    public boolean isFirstJoin() {
        return firstJoin;
    }

    public void setFirstJoin(boolean first) {
        this.firstJoin = first;
        markDirty();
    }

    public int getDuelWins() {
        return duelWins;
    }

    public void setDuelWins(int duelWins) {
        this.duelWins = duelWins;
        markDirty();
    }

    public void addDuelWin() {
        this.duelWins++;
        this.duelWinStreak++;
        if (this.duelWinStreak > this.bestDuelWinStreak) {
            this.bestDuelWinStreak = this.duelWinStreak;
        }
        markDirty();
    }

    public int getDuelLosses() {
        return duelLosses;
    }

    public void setDuelLosses(int duelLosses) {
        this.duelLosses = duelLosses;
        markDirty();
    }

    public void addDuelLoss() {
        this.duelLosses++;
        this.duelWinStreak = 0;
        markDirty();
    }

    public int getDuelWinStreak() {
        return duelWinStreak;
    }

    public void setDuelWinStreak(int duelWinStreak) {
        this.duelWinStreak = duelWinStreak;
        markDirty();
    }

    public int getBestDuelWinStreak() {
        return bestDuelWinStreak;
    }

    public void setBestDuelWinStreak(int bestDuelWinStreak) {
        this.bestDuelWinStreak = bestDuelWinStreak;
        markDirty();
    }

    public boolean isStealthed() {
        return stealthed;
    }

    public void setStealthed(boolean stealthed) {
        this.stealthed = stealthed;
    }

    public boolean isEmergencyEnabled() {
        return emergencyEnabled;
    }

    public void setEmergencyEnabled(boolean emergencyEnabled) {
        this.emergencyEnabled = emergencyEnabled;
        markDirty();
    }

    public boolean isInCombat() {
        return inCombat && System.currentTimeMillis() < combatTagExpiry;
    }

    public void setInCombat(boolean inCombat) {
        this.inCombat = inCombat;
        if (inCombat) {
            this.combatTagExpiry = System.currentTimeMillis() + 15000; // 15 seconds
        }
    }

    public void resetAllStats() {
        this.kills = 0;
        this.deaths = 0;
        this.duelWins = 0;
        this.duelLosses = 0;
        this.currentKillstreak = 0;
        this.bestKillstreak = 0;
        this.duelWinStreak = 0;
        this.bestDuelWinStreak = 0;
        this.periodicKills = 0;
        this.coins = 0;
        this.tokens = 0;
        this.elo = 0;
        this.kitElos.clear();
        this.eloCalibrated = true;
        this.kitDailyStreaks.clear();
        this.kitBestStreaks.clear();
        this.lastStreakReset = System.currentTimeMillis();
        markDirty();
    }
    
    // Kit streak methods
    public int getKitDailyStreak(String kitName) {
        checkAndResetDailyStreaks();
        return kitDailyStreaks.getOrDefault(kitName, 0);
    }
    
    public void addKitDailyStreak(String kitName) {
        checkAndResetDailyStreaks();
        int current = kitDailyStreaks.getOrDefault(kitName, 0);
        kitDailyStreaks.put(kitName, current + 1);
        
        // Update best streak if needed
        int best = kitBestStreaks.getOrDefault(kitName, 0);
        if (current + 1 > best) {
            kitBestStreaks.put(kitName, current + 1);
        }
        markDirty();
    }
    
    public void resetKitDailyStreak(String kitName) {
        kitDailyStreaks.put(kitName, 0);
        markDirty();
    }
    
    public int getKitBestStreak(String kitName) {
        return kitBestStreaks.getOrDefault(kitName, 0);
    }
    
    public void setKitBestStreak(String kitName, int streak) {
        kitBestStreaks.put(kitName, streak);
        markDirty();
    }
    
    private void checkAndResetDailyStreaks() {
        long now = System.currentTimeMillis();
        long oneDay = 24 * 60 * 60 * 1000;
        if (now - lastStreakReset > oneDay) {
            kitDailyStreaks.clear();
            lastStreakReset = now;
            markDirty();
        }
    }
    
    public Map<String, Integer> getKitDailyStreaks() {
        checkAndResetDailyStreaks();
        return new HashMap<>(kitDailyStreaks);
    }
    
    public Map<String, Integer> getKitBestStreaks() {
        return new HashMap<>(kitBestStreaks);
    }
    
    public long getLastStreakReset() {
        return lastStreakReset;
    }
    
    public void setLastStreakReset(long time) {
        this.lastStreakReset = time;
        markDirty();
    }

    // 1:1 Parity: Weekly quest reset
    public void resetPeriodicStats() {
        this.periodicKills = 0;
        this.completedPeriodicQuests.clear();
        this.lastPeriodicReset = System.currentTimeMillis();
        markDirty();
    }

    public boolean canGainEloFrom(UUID loserUuid) {
        if (recentEloGains == null) recentEloGains = new HashMap<>();
        long now = System.currentTimeMillis();
        List<Long> times = recentEloGains.computeIfAbsent(loserUuid, k -> new ArrayList<>());
        // Remove times older than 12 hours (43200000 ms)
        times.removeIf(t -> now - t > 43200000L);
        // Max 3 ELO gains per player per 12 hours
        return times.size() < 3;
    }

    public void recordEloGainFrom(UUID loserUuid) {
        if (recentEloGains == null) recentEloGains = new HashMap<>();
        recentEloGains.computeIfAbsent(loserUuid, k -> new ArrayList<>()).add(System.currentTimeMillis());
    }

    public static void applyEloChange(PlayerStats winner, PlayerStats loser) {
        applyEloChange(winner, loser, null);
    }

    public static void applyEloChange(PlayerStats winner, PlayerStats loser, PVPKit kit) {
        if (winner == null || loser == null) return;
        
        if (!winner.canGainEloFrom(loser.getUuid())) {
            // Do not apply ELO if the winner has farmed this loser too much recently
            return;
        }
        winner.recordEloGainFrom(loser.getUuid());
        
        int winnerElo = kit == null ? winner.getElo() : winner.getKitElo(kit);
        int loserElo = kit == null ? loser.getElo() : loser.getKitElo(kit);
        
        // Expected scores
        double expectedWinner = 1.0 / (1.0 + Math.pow(10, (loserElo - winnerElo) / 400.0));
        double expectedLoser = 1.0 / (1.0 + Math.pow(10, (winnerElo - loserElo) / 400.0));
        
        Tier winnerTier = Tier.getTierByElo(winnerElo);
        Tier loserTier = Tier.getTierByElo(loserElo);

        int winnerChange = (int) Math.round(eloWinKFactor(winnerTier) * (1.0 - expectedWinner));
        int loserChange = (int) Math.round(eloLossKFactor(loserTier) * (0.0 - expectedLoser));

        winnerChange = Math.max(1, winnerChange);
        loserChange = Math.min(-1, loserChange);
        
        if (kit == null) {
            winner.setElo(Math.max(0, winnerElo + winnerChange));
            loser.setElo(Math.max(0, loserElo + loserChange));
        } else {
            winner.setKitElo(kit, winnerElo + winnerChange);
            loser.setKitElo(kit, loserElo + loserChange);
        }
    }

    private static int eloWinKFactor(Tier tier) {
        return switch (tier) {
            case LT5, HT5 -> 28;
            case LT4 -> 24;
            case HT4 -> 22;
            case LT3 -> 18;
            case HT3 -> 16;
            case LT2 -> 13;
            case HT2 -> 11;
            case LT1 -> 9;
            case HT1 -> 7;
        };
    }

    private static int eloLossKFactor(Tier tier) {
        return switch (tier) {
            case LT5, HT5 -> 12;
            case LT4 -> 14;
            case HT4 -> 16;
            case LT3 -> 20;
            case HT3 -> 24;
            case LT2 -> 28;
            case HT2 -> 32;
            case LT1 -> 36;
            case HT1 -> 42;
        };
    }
}
