package org.qoneq.minestom.quest;

public enum Quest {
    // Overall (lifetime) quests
    FIRST_BLOOD("첫 처치", 1, 50, QuestType.OVERALL),
    KILL_10("10킬 달성", 10, 100, QuestType.OVERALL),
    KILL_50("50킬 달성", 50, 300, QuestType.OVERALL),
    KILL_100("100킬 달성", 100, 500, QuestType.OVERALL),
    KILL_500("500킬 달성", 500, 1500, QuestType.OVERALL),
    KILL_1000("1000킬 달성", 1000, 3000, QuestType.OVERALL),

    // Periodic (daily/weekly) quests
    DAILY_5_KILLS("일일 5킬", 5, 100, QuestType.PERIODIC),
    DAILY_10_KILLS("일일 10킬", 10, 200, QuestType.PERIODIC),
    DAILY_20_KILLS("일일 20킬", 20, 400, QuestType.PERIODIC);

    private final String displayName;
    private final int killRequirement;
    private final int reward;
    private final QuestType type;

    Quest(String displayName, int killRequirement, int reward, QuestType type) {
        this.displayName = displayName;
        this.killRequirement = killRequirement;
        this.reward = reward;
        this.type = type;
    }

    public String getDisplayName() {
        return displayName;
    }

    public int getTarget() {
        return killRequirement;
    }

    public int getKillRequirement() {
        return killRequirement;
    }

    public int getReward() {
        return reward;
    }

    public QuestType getType() {
        return type;
    }

    public enum QuestType {
        KILL, WIN, PLAYTIME, OVERALL, PERIODIC
    }
}
