package org.qoneq.minestom.guild;

import net.kyori.adventure.text.format.TextColor;
import net.kyori.adventure.text.format.NamedTextColor;
import java.util.HashSet;
import java.util.Set;
import java.util.UUID;

public class Guild {
    private String name;
    private UUID ownerUUID;
    private final Set<UUID> members = new HashSet<>();
    private final Set<UUID> admins = new HashSet<>();
    private final Set<String> allies = new HashSet<>();
    private TextColor color = NamedTextColor.WHITE;
    private int kills = 0;
    private int deaths = 0;

    public Guild(String name, UUID ownerUUID) {
        this.name = name;
        this.ownerUUID = ownerUUID;
        this.members.add(ownerUUID);
        this.admins.add(ownerUUID);
    }

    public void setName(String name) {
        this.name = name;
    }

    public void setOwnerUUID(UUID ownerUUID) {
        this.ownerUUID = ownerUUID;
        this.admins.add(ownerUUID);
    }

    public String getName() {
        return name;
    }

    public UUID getOwnerUUID() {
        return ownerUUID;
    }

    public Set<UUID> getMembers() {
        return members;
    }

    public void addMember(UUID uuid) {
        members.add(uuid);
    }

    public void removeMember(UUID uuid) {
        members.remove(uuid);
    }

    public boolean isMember(UUID uuid) {
        return members.contains(uuid);
    }

    public boolean isOwner(UUID uuid) {
        return ownerUUID.equals(uuid);
    }

    public boolean isAdmin(UUID uuid) {
        return isOwner(uuid) || admins.contains(uuid);
    }

    public void addAdmin(UUID uuid) {
        admins.add(uuid);
    }

    public void removeAdmin(UUID uuid) {
        admins.remove(uuid);
    }

    public Set<UUID> getAdmins() {
        return admins;
    }

    public boolean isAlly(String clan) {
        return allies.contains(clan.toLowerCase());
    }

    public void addAlly(String clan) {
        allies.add(clan.toLowerCase());
    }

    public void removeAlly(String clan) {
        allies.remove(clan.toLowerCase());
    }

    public Set<String> getAllies() {
        return allies;
    }

    public TextColor getColor() {
        return color;
    }

    public void setColor(TextColor color) {
        this.color = color;
    }

    public int getKills() {
        return kills;
    }

    public void setKills(int kills) {
        this.kills = kills;
    }

    public int getDeaths() {
        return deaths;
    }

    public void setDeaths(int deaths) {
        this.deaths = deaths;
    }

    public double getKDRatio() {
        if (deaths == 0) return kills;
        return (double) kills / deaths;
    }
}
