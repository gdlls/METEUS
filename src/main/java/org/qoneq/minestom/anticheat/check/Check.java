package org.qoneq.minestom.anticheat.check;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.ViolationHandler;

public abstract class Check {
    protected final CheckType type;
    protected final String subType;
    protected final ViolationHandler violationHandler;
    protected boolean enabled;
    
    public Check(CheckType type, String subType, ViolationHandler violationHandler) {
        this.type = type;
        this.subType = subType;
        this.violationHandler = violationHandler;
        this.enabled = true;
    }
    
    public abstract void handle(PlayerData data, Object context);
    
    public CheckType getType() {
        return type;
    }
    
    public String getSubType() {
        return subType;
    }
    
    public String getFullCheckName() {
        return type.getName() + "-" + subType;
    }
    
    public void setEnabled(boolean enabled) {
        this.enabled = enabled;
    }
    
    public boolean isEnabled() {
        return enabled;
    }
    
    protected void flag(PlayerData data, double vlIncrease, String info) {
        if (!enabled) return;
        violationHandler.flag(data, type, subType, vlIncrease, info);
    }
    
    protected void flag(PlayerData data, double vlIncrease) {
        flag(data, vlIncrease, "");
    }
}
