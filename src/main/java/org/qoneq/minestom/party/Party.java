package org.qoneq.minestom.party;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CopyOnWriteArrayList;

public class Party {
    private volatile UUID leader;
    private final List<UUID> members;
    private final int maxSize;
    private volatile boolean isPublic = false;

    public Party(UUID leader, int maxSize) {
        this.leader = leader;
        this.members = new CopyOnWriteArrayList<>();
        this.members.add(leader);
        this.maxSize = maxSize;
    }

    public void setLeader(UUID newLeader) {
        this.leader = newLeader;
    }

    public UUID getLeader() {
        return leader;
    }

    public List<UUID> getMembers() {
        return new ArrayList<>(members);
    }

    public synchronized boolean addMember(UUID uuid) {
        if (!members.contains(uuid) && members.size() < maxSize) {
            members.add(uuid);
            return true;
        }
        return false;
    }

    public synchronized void removeMember(UUID uuid) {
        if (!uuid.equals(leader)) {
            members.remove(uuid);
        }
    }

    public boolean isLeader(UUID uuid) {
        return leader.equals(uuid);
    }

    public boolean isMember(UUID uuid) {
        return members.contains(uuid);
    }

    public boolean isFull() {
        return members.size() >= maxSize;
    }

    public int getSize() {
        return members.size();
    }

    public boolean isPublic() {
        return isPublic;
    }

    public void setPublic(boolean isPublic) {
        this.isPublic = isPublic;
    }
}
