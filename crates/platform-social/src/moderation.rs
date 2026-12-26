//! Moderation commands (`/ban`, `/unban`, `/mute`, `/unmute`, `/kick`, `/report`),
//! duration parsing, protection hierarchy, and explicit DB failure feedback.
//!
//! Fixes the Section 9 bug where DB errors during ban/mute/kick/unban/unmute were swallowed
//! instead of notifying the issuing staff member.

use platform_db::profiles::ActivePunishment;
use platform_db::ranks::Rank;
use std::collections::VecDeque;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PunishmentKind {
    Ban,
    Mute,
    Kick,
    Warn,
}

impl PunishmentKind {
    pub fn as_db_str(self) -> &'static str {
        match self {
            PunishmentKind::Ban => "ban",
            PunishmentKind::Mute => "mute",
            PunishmentKind::Kick => "kick",
            PunishmentKind::Warn => "warn",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PunishmentRecord {
    pub kind: PunishmentKind,
    pub target: Uuid,
    pub target_name: String,
    pub actor: Option<Uuid>,
    pub actor_name: String,
    pub reason: String,
    pub issued_at_ms: i64,
    pub expires_at_ms: Option<i64>,
}

impl PunishmentRecord {
    pub fn to_active(&self, id: i64) -> ActivePunishment {
        ActivePunishment {
            id,
            kind: self.kind.as_db_str().to_owned(),
            reason: self.reason.clone(),
            issued_by: self.actor,
            issued_at_ms: self.issued_at_ms,
            expires_at_ms: self.expires_at_ms,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerReport {
    pub id: u64,
    pub reporter: Uuid,
    pub reporter_name: String,
    pub target: Uuid,
    pub target_name: String,
    pub reason: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModerationOutcome<T> {
    Ok(T),
    ProtectedTarget,
    BadDuration,
    NoneActive,
    /// Returned explicitly when persistence fails so staff receive `common.storage-unavailable`
    /// instead of a silent no-op.
    StorageError(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidDuration;

/// Parses duration tokens (`30s`, `10m`, `7d`, `1d12h`, `perm`/`permanent`). Returns `Ok(None)` for permanent.
pub fn parse_duration_ms(token: &str) -> Result<Option<i64>, InvalidDuration> {
    let mut t = token.trim().to_ascii_lowercase();
    if matches!(
        t.as_str(),
        "perm" | "perma" | "permanent" | "forever" | "영구" | "무기한" | "영구정지"
    ) {
        return Ok(None);
    }
    for (korean, unit) in [("시간", "h"), ("분", "m"), ("초", "s"), ("일", "d"), ("주", "w")] {
        t = t.replace(korean, unit);
    }
    if t.len() < 2 || !t.is_ascii() {
        return Err(InvalidDuration);
    }
    let mut total = 0i64;
    let mut rest = t.as_str();
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit()).ok_or(InvalidDuration)?;
        let n: i64 = rest[..digits].parse().map_err(|_| InvalidDuration)?;
        if n <= 0 {
            return Err(InvalidDuration);
        }
        let mult_ms: i64 = match &rest[digits..=digits] {
            "s" => 1_000,
            "m" => 60_000,
            "h" => 3_600_000,
            "d" => 86_400_000,
            "w" => 7 * 86_400_000,
            _ => return Err(InvalidDuration),
        };
        total = n
            .checked_mul(mult_ms)
            .and_then(|ms| total.checked_add(ms))
            .ok_or(InvalidDuration)?;
        rest = &rest[digits + 1..];
    }
    Ok(Some(total))
}

/// A missing expiry is permanent. Round positive partial seconds up without addition overflow.
pub fn format_remaining_ms(remaining: Option<i64>) -> String {
    let Some(ms) = remaining else {
        return "영구".into();
    };
    let seconds = (ms.max(0) as u64).div_ceil(1000);
    if seconds < 60 {
        format!("{seconds}초")
    } else if seconds < 3600 {
        format!("{}분 {}초", seconds / 60, seconds % 60)
    } else if seconds < 86400 {
        format!("{}시간 {}분", seconds / 3600, seconds / 60 % 60)
    } else {
        format!("{}일 {}시간", seconds / 86400, seconds / 3600 % 24)
    }
}

/// Port of `ModerationCommands.isProtected`:
/// Console can punish anyone; staff cannot punish staff, except Admins punishing non-Admin staff.
pub fn is_protected_target(actor_rank: Option<Rank>, target_rank: Rank) -> bool {
    let Some(actor) = actor_rank else {
        // Console has no rank limit.
        return false;
    };
    if !target_rank.is_staff() {
        return false;
    }
    !(actor.is_at_least(Rank::Admin) && !target_rank.is_at_least(Rank::Admin))
}

#[derive(Debug, Default)]
pub struct ModerationService {
    next_report_id: u64,
    reports: VecDeque<PlayerReport>,
}

impl ModerationService {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn issue_punishment<F>(
        &self,
        kind: PunishmentKind,
        actor: Option<(Uuid, &str, Rank)>,
        target: (Uuid, &str, Rank),
        duration_token: Option<&str>,
        reason: &str,
        now_ms: i64,
        persist: F,
    ) -> ModerationOutcome<PunishmentRecord>
    where
        F: FnOnce(&PunishmentRecord) -> Result<(), String>,
    {
        if is_protected_target(actor.map(|a| a.2), target.2) {
            return ModerationOutcome::ProtectedTarget;
        }
        let expires_at_ms = match duration_token {
            Some(tok) => match parse_duration_ms(tok) {
                Ok(Some(dur)) => Some(now_ms.saturating_add(dur)),
                Ok(None) => None,
                Err(_) => return ModerationOutcome::BadDuration,
            },
            None => None,
        };
        let record = PunishmentRecord {
            kind,
            target: target.0,
            target_name: target.1.to_owned(),
            actor: actor.map(|a| a.0),
            actor_name: actor.map_or_else(|| "콘솔".to_owned(), |a| a.1.to_owned()),
            reason: reason.to_owned(),
            issued_at_ms: now_ms,
            expires_at_ms,
        };
        if let Err(err) = persist(&record) {
            tracing::warn!(
                "moderation {:?} persistence failed for target {}: {err}",
                kind,
                target.1
            );
            return ModerationOutcome::StorageError(err);
        }
        ModerationOutcome::Ok(record)
    }

    pub fn revoke_punishment<F>(
        &self,
        kind: PunishmentKind,
        target: Uuid,
        target_name: &str,
        persist_revoke: F,
    ) -> ModerationOutcome<usize>
    where
        F: FnOnce(PunishmentKind, Uuid) -> Result<usize, String>,
    {
        match persist_revoke(kind, target) {
            Ok(0) => ModerationOutcome::NoneActive,
            Ok(n) => ModerationOutcome::Ok(n),
            Err(err) => {
                tracing::warn!(
                    "moderation revoke {:?} persistence failed for {target_name}: {err}",
                    kind
                );
                ModerationOutcome::StorageError(err)
            }
        }
    }

    pub fn file_report(
        &mut self,
        reporter: Uuid,
        reporter_name: &str,
        target: Uuid,
        target_name: &str,
        reason: &str,
        now_ms: i64,
    ) -> PlayerReport {
        self.next_report_id += 1;
        let report = PlayerReport {
            id: self.next_report_id,
            reporter,
            reporter_name: reporter_name.to_owned(),
            target,
            target_name: target_name.to_owned(),
            reason: reason.to_owned(),
            created_at_ms: now_ms,
        };
        if self.reports.len() >= 256 {
            self.reports.pop_front();
        }
        self.reports.push_back(report.clone());
        report
    }

    /// Reports a player filed since `since_ms` (flood guard).
    pub fn reports_since(&self, reporter: Uuid, since_ms: i64) -> usize {
        self.reports
            .iter()
            .filter(|r| r.reporter == reporter && r.created_at_ms > since_ms)
            .count()
    }

    pub fn recent_reports(&self) -> impl Iterator<Item = &PlayerReport> {
        self.reports.iter().rev()
    }
}
