//! Social command and menu actions use the same UUID-based authorization checks.
use crate::HubService;
use crate::runtime::{SharedHub, ban_screen, now_ms};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_sim::commands::{Parser, ROOT};
use meteus_sim::hooks::{CommandFn, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::perms::STAFF;
use platform_db::profiles::{ActivePunishment, Audience, PlayerProfile};
use platform_db::ranks::Rank;
use platform_db::social as db_social;
use platform_social::friends::{DirectMessageResult, FriendRequestResult};
use platform_social::moderation::{
    ModerationOutcome, PunishmentKind, format_remaining_ms, is_protected_target, parse_duration_ms,
};
use platform_social::party::{PartyError, PartyEvent};
use platform_ui::chat::{MAX_CHAT_LENGTH, cooldown_notice};
use platform_ui::display::instance_label;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    #[default]
    Global,
    Friend,
    Party,
    /// A team or the spectators of a running match: the game says who hears it.
    Team,
}

/// Somebody who asks the same player again and again is only announced this often.
const ASK_AGAIN_MS: i64 = 15_000;

pub fn allowed(audience: Audience, friends: bool) -> bool {
    audience == Audience::All || audience == Audience::Friends && friends
}

fn party_error(err: PartyError) -> &'static str {
    match err {
        PartyError::AlreadyInParty => "이미 파티에 속해 있습니다.",
        PartyError::NotInParty => "파티에 속해 있지 않습니다.",
        PartyError::NotLeader => "파티장만 할 수 있습니다.",
        PartyError::NotMember => "파티원이 아닙니다.",
        PartyError::SelfAction => "자신을 선택할 수 없습니다.",
        PartyError::NoInvite => "유효한 초대가 없습니다.",
        PartyError::NoParty => "해당 파티를 찾을 수 없습니다.",
        PartyError::WrongPassword => "비밀번호를 확인해 주세요.",
        PartyError::Closed => "비공개 파티입니다.",
        PartyError::TargetOffline => "상대가 오프라인입니다.",
        PartyError::TargetDisabled => "상대가 파티 초대를 받지 않습니다.",
        PartyError::Blocked => "차단한 관계에서는 초대할 수 없습니다.",
        PartyError::Cooldown => "이미 초대를 보냈습니다.",
    }
}

pub type Outcome = Result<&'static str, &'static str>;

impl HubService {
    pub fn online_id(&self, name: &str) -> Option<Uuid> {
        self.snapshot.read().find_by_name(name).map(|p| p.uuid)
    }

    pub fn social_action(&mut self, p: Uuid, action: &str, target: Option<Uuid>) -> Outcome {
        self.social_action_with_password(p, action, target, None)
    }

    pub fn social_action_with_password(
        &mut self,
        p: Uuid,
        action: &str,
        target: Option<Uuid>,
        password: Option<&str>,
    ) -> Outcome {
        let now = now_ms();
        let snap = self.snapshot.read();
        let rank_of = |u| snap.players.get(&u).map_or(Rank::Default, |p| p.rank);
        let user = || target.ok_or("플레이어를 찾을 수 없습니다.");
        let online = || {
            user().and_then(|id| {
                snap.players
                    .contains_key(&id)
                    .then_some(id)
                    .ok_or("상대가 오프라인입니다.")
            })
        };
        let name = self.name(p).to_owned();
        match action {
            "friend.add" => {
                let q = online()?;
                let setting = self
                    .profile(q)
                    .ok_or("프로필을 불러오는 중입니다.")?
                    .settings
                    .friend_requests;
                match self.friends.send_request(p, rank_of(p), q, setting, now) {
                    FriendRequestResult::Sent => {
                        if let Some(db) = self.stored_change(p) {
                            db_social::write_friend_request(db.writer(), p, q);
                        }
                        self.announce_ask(p, q, "friend.received", "친구", now);
                        Ok("친구 요청을 보냈습니다.")
                    }
                    FriendRequestResult::AcceptedMutual => {
                        self.store_friendship(p, q);
                        self.tell(q, format!("{name} 님과 친구가 되었습니다."));
                        Ok("친구가 되었습니다.")
                    }
                    FriendRequestResult::SelfTarget => Err("자신에게 친구 요청을 보낼 수 없습니다."),
                    FriendRequestResult::AlreadyRequested => Err("이미 친구 요청을 보냈습니다."),
                    FriendRequestResult::AlreadyFriends => Err("이미 친구입니다."),
                    FriendRequestResult::Disabled => Err("상대가 친구 요청을 받지 않습니다."),
                    FriendRequestResult::Blocked => Err("차단한 관계에서는 친구 요청을 보낼 수 없습니다."),
                }
            }
            "friend.accept" | "friend.deny" => {
                let q = target
                    .or_else(|| self.friends.pending_requests(p).first().copied())
                    .ok_or("받은 친구 요청이 없습니다.")?;
                if self.friends.blocked_either_way(p, q) {
                    return Err("차단한 관계입니다.");
                }
                if action == "friend.accept" {
                    self.friends
                        .accept_request(p, Some(q))
                        .ok_or("받은 친구 요청이 없습니다.")?;
                    self.store_friendship(p, q);
                    self.tell(q, format!("{name} 님과 친구가 되었습니다."));
                    Ok("친구 요청을 수락했습니다.")
                } else if self.friends.deny_request(p, q) {
                    if let Some(db) = self.stored_change(p) {
                        db_social::write_friend_request_removed(db.writer(), q, p);
                    }
                    Ok("친구 요청을 거절했습니다.")
                } else {
                    Err("받은 친구 요청이 없습니다.")
                }
            }
            "friend.cancel" => {
                let q = user()?;
                if !self.friends.deny_request(q, p) {
                    return Err("보낸 요청이 없습니다.");
                }
                if let Some(db) = self.stored_change(p) {
                    db_social::write_friend_request_removed(db.writer(), p, q);
                }
                Ok("친구 요청을 취소했습니다.")
            }
            "friend.remove" => {
                let q = user()?;
                if !self.friends.remove_friend(p, q) {
                    return Err("친구가 아닙니다.");
                }
                if let Some(db) = self.stored_change(p) {
                    db_social::write_friend_removed(db.writer(), p, q);
                }
                Ok("친구를 삭제했습니다.")
            }
            "block" | "unblock" => {
                let q = user()?;
                let block = action == "block";
                if p == q {
                    return Err("자신을 차단할 수 없습니다.");
                }
                if block {
                    self.friends.block(p, q);
                } else {
                    self.friends.unblock(p, q);
                }
                if let Some(prof) = self.profile_mut(p) {
                    if block {
                        prof.blocked.insert(q);
                    } else {
                        prof.blocked.remove(&q);
                    }
                }
                if let Some(db) = self.stored_change(p) {
                    if block {
                        db_social::write_block(db.writer(), p, q);
                    } else {
                        platform_db::profiles::write_unblock(db.writer(), p, q);
                    }
                }
                Ok(if block {
                    "차단했습니다."
                } else {
                    "차단을 해제했습니다."
                })
            }
            "party.create" => self
                .parties
                .create(p, rank_of(p))
                .map(|_| "파티를 만들었습니다.")
                .map_err(party_error),
            "party.invite" => {
                let q = online()?;
                let audience = self
                    .profile(q)
                    .ok_or("프로필을 불러오는 중입니다.")?
                    .settings
                    .party_invites;
                self.parties
                    .invite(
                        p,
                        rank_of(p),
                        q,
                        true,
                        self.friends.blocked_either_way(p, q),
                        allowed(audience, self.friends.are_friends(p, q)),
                        now,
                    )
                    .map_err(party_error)?;
                self.announce_ask(p, q, "party.invite", "파티", now);
                Ok("파티 초대를 보냈습니다.")
            }
            "party.accept" | "party.join" => {
                let q = if action == "party.join" {
                    online()?
                } else {
                    target
                        .or_else(|| {
                            self.parties
                                .invites_of(p, now)
                                .into_iter()
                                .max_by_key(|i| i.created_ms)
                                .map(|i| i.inviter)
                        })
                        .ok_or("유효한 초대가 없습니다.")?
                };
                if self.friends.blocked_either_way(p, q) {
                    return Err("차단한 관계입니다.");
                }
                if action == "party.accept" {
                    self.parties.accept(p, q, now)
                } else {
                    self.parties.join_public(p, q, password)
                }
                .map_err(party_error)?;
                let members = self.parties.party_of(p).map(|g| g.members.clone());
                for member in members.into_iter().flatten().filter(|&m| m != p) {
                    self.tell(member, format!("{name} 님이 파티에 참가했습니다."));
                }
                Ok("파티에 참가했습니다.")
            }
            "party.deny" => {
                let denied = self.parties.deny(p, target, now).map_err(party_error)?;
                if let PartyEvent::Denied { inviter, .. } = denied {
                    let args = [("name", Placeholder::Text(name))];
                    self.notify(inviter, self.messages.get("party.was-denied", &args));
                }
                Ok("파티 초대를 거절했습니다.")
            }
            "party.warp" => {
                let party = self.parties.party_of(p).ok_or("파티에 속해 있지 않습니다.")?;
                if party.leader != p {
                    return Err("파티장만 할 수 있습니다.");
                }
                let here = snap.players.get(&p).map_or("", |o| o.instance.as_str());
                if !is_lobby(here) {
                    return Err("로비에서만 파티원을 부를 수 있습니다.");
                }
                let (here, followers) = (here.to_owned(), self.party_followers(p));
                if self.bring_followers(p, &followers, &here) == 0 {
                    return Err("부를 수 있는 파티원이 없습니다. 게임 중인 파티원은 부를 수 없습니다.");
                }
                Ok("파티원을 불렀습니다.")
            }
            "party.leave" => {
                if !self.leave_party(p) {
                    return Err("파티에 속해 있지 않습니다.");
                }
                Ok("파티에서 나왔습니다.")
            }
            "party.disband" => {
                for u in self.parties.disband(p).map_err(party_error)? {
                    self.leave_party_channel(u);
                    if u != p {
                        self.tell(u, "파티가 해산되었습니다.");
                    }
                }
                Ok("파티를 해산했습니다.")
            }
            "party.transfer" => {
                let q = online()?;
                self.parties.transfer(p, q, rank_of(q)).map_err(party_error)?;
                let members = self.parties.party_of(q).map(|g| g.members.clone());
                let leader = self.name(q).to_owned();
                for member in members.into_iter().flatten().filter(|&m| m != p && m != q) {
                    self.tell(member, format!("{leader} 님이 파티장이 되었습니다."));
                }
                self.tell(q, "파티장이 되었습니다.");
                Ok("파티장을 위임했습니다.")
            }
            "party.kick" => {
                let q = user()?;
                self.parties.kick(p, q, &rank_of).map_err(party_error)?;
                self.leave_party_channel(q);
                self.tell(q, "파티에서 추방되었습니다.");
                Ok("파티원을 추방했습니다.")
            }
            "party.public" | "party.private" | "party.toggle" => {
                let open = match action {
                    "party.public" => Some(true),
                    "party.private" => Some(false),
                    _ => None,
                };
                let public = self.parties.set_open(p, open).map_err(party_error)?;
                Ok(if public {
                    "파티를 공개했습니다."
                } else {
                    "파티를 비공개로 전환했습니다."
                })
            }
            "party.chat" | "friend.chat" => {
                let channel = if action == "party.chat" {
                    Channel::Party
                } else {
                    Channel::Friend
                };
                if channel == Channel::Party && self.parties.party_of(p).is_none() {
                    return Err("파티에 속해 있지 않습니다.");
                }
                if self.channels.get(&p) == Some(&channel) {
                    self.channels.remove(&p);
                    Ok("전체 채팅으로 전환했습니다.")
                } else {
                    self.channels.insert(p, channel);
                    Ok(if channel == Channel::Party {
                        "파티 채팅을 켰습니다."
                    } else {
                        "친구 채팅을 켰습니다."
                    })
                }
            }
            _ => Err("알 수 없는 명령입니다."),
        }
    }

    /// The members a party leader takes along: everyone online who is in a lobby, not in a game.
    pub fn party_followers(&self, leader: Uuid) -> Vec<Uuid> {
        let Some(party) = self.parties.party_of(leader).filter(|p| p.leader == leader) else {
            return Vec::new();
        };
        let online = self.snapshot.read();
        let in_lobby = |m: &Uuid| online.players.get(m).is_some_and(|o| is_lobby(&o.instance));
        let members = party.members.iter().copied();
        members.filter(|m| *m != leader && in_lobby(m)).collect()
    }

    /// Queues the followers for `target` and tells them why; their instances move them. Returns
    /// how many are not there yet.
    pub fn bring_followers(&mut self, leader: Uuid, followers: &[Uuid], target: &str) -> usize {
        let args = [("name", Placeholder::Text(self.name(leader).to_owned()))];
        let line = self.messages.get("party.following", &args);
        let online = self.snapshot.read();
        let mut moved = 0;
        for &m in followers {
            if online.players.get(&m).is_none_or(|o| o.instance == target) {
                continue;
            }
            self.notify(m, line.clone());
            self.follows.insert(m, target.to_owned());
            moved += 1;
        }
        moved
    }

    /// Shows a request with buttons to answer it, unless the same one was shown a moment ago.
    fn announce_ask(&mut self, from: Uuid, to: Uuid, key: &str, command: &'static str, now: i64) {
        self.asked
            .retain(|_, at| (0..ASK_AGAIN_MS).contains(&(now - *at)));
        if self.asked.insert((from, to, command), now).is_some() {
            return;
        }
        let line = self.request_line(from, key, command, &[]);
        self.notify(to, line);
    }

    /// The text `key` with its `<accept>` and `<deny>` parts answering `from` by `/command`.
    pub fn request_line(
        &self,
        from: Uuid,
        key: &str,
        command: &str,
        args: &[(&str, Placeholder)],
    ) -> Component {
        let name = self.name(from).to_owned();
        let mut text = self.messages.raw(key).unwrap_or("<name>").to_owned();
        for (tag, verb) in [("accept", "수락"), ("deny", "거절")] {
            let run = format!("/{command} {verb} {name}");
            text = text
                .replace(
                    &format!("<{tag}>"),
                    &format!("<click:run_command:'{run}'><hover:show_text:'<gray>{run}'>"),
                )
                .replace(&format!("</{tag}>"), "</hover></click>");
        }
        let mut all = vec![("name", Placeholder::Text(name))];
        all.extend_from_slice(args);
        self.messages.parse(&text, &all)
    }

    fn store_friendship(&mut self, a: Uuid, b: Uuid) {
        if let Some(db) = self.stored_change(a) {
            db_social::write_friendship(db.writer(), a, b);
        }
    }

    /// Back to global chat for somebody who was talking to their party.
    pub(crate) fn leave_party_channel(&mut self, player: Uuid) {
        if self.channels.get(&player) == Some(&Channel::Party) {
            self.channels.remove(&player);
        }
    }

    pub fn report(&mut self, p: Uuid, outcome: Outcome) -> bool {
        let (color, text) = match outcome {
            Ok(text) => ("<ok>", text),
            Err(text) => ("<error>", text),
        };
        let line = self
            .messages
            .parse(&format!("{color}<text>"), &[("text", Placeholder::text(text))]);
        self.notify(p, line);
        outcome.is_ok()
    }
}

/// A main lobby or the lobby of a game, by the instance's name.
fn is_lobby(instance: &str) -> bool {
    instance.starts_with("lobby-") || instance.ends_with("lobby")
}

fn direct(h: &mut HubService, p: Uuid, reply: bool, args: &str) {
    let (target, msg) = if reply {
        (h.friends.reply_target(p), args)
    } else {
        let (who, msg) = args.split_once(' ').unwrap_or_default();
        (h.online_id(who), msg)
    };
    let msg = msg.trim();
    if reply && target.is_none() {
        return h.notify(p, h.messages.get("msg.no-reply", &[]));
    }
    if msg.is_empty() {
        h.tell(
            p,
            if reply {
                "/답장 <내용>"
            } else {
                "/귓속말 <플레이어> <내용>"
            },
        );
        return;
    }
    let Some(q) = target.filter(|id| h.snapshot.read().players.contains_key(id)) else {
        h.tell(p, "플레이어를 찾을 수 없습니다.");
        return;
    };
    let now = now_ms();
    if msg.chars().count() > MAX_CHAT_LENGTH {
        let max = [("max", Placeholder::text(MAX_CHAT_LENGTH))];
        return h.notify(p, h.messages.get("chat.too-long", &max));
    }
    if !h.rank(p).is_staff()
        && let Some(left) = h.chat_guard.private_line(p, now)
    {
        return h.notify(p, cooldown_notice(&h.messages, left));
    }
    let Some(settings) = h.profile(q).map(|prof| prof.settings.clone()) else {
        return;
    };
    let name = |h: &HubService, u: Uuid| ("name", Placeholder::Text(h.name(u).to_owned()));
    match h
        .friends
        .send_direct_message(p, h.rank(p), h.muted(p), q, &settings, msg)
    {
        DirectMessageResult::Delivered { text, .. } => {
            let text = ("message", Placeholder::Text(text));
            let sent = h.messages.get("msg.to", &[name(h, q), text.clone()]);
            let received = h.messages.get("msg.from", &[name(h, p), text]);
            h.notify(p, sent);
            h.notify(q, received);
        }
        DirectMessageResult::RefusedKey(key) => {
            let mute = h.profile(p).and_then(|prof| prof.active_mute.as_ref());
            let (left, reason) = mute.map_or_else(Default::default, |m| {
                let left = format_remaining_ms(m.expires_at_ms.map(|t| t.saturating_sub(now)));
                (left, m.reason.clone())
            });
            let args = [
                name(h, q),
                ("remaining", Placeholder::Text(left)),
                ("reason", Placeholder::Text(reason)),
            ];
            h.notify(p, h.messages.get(key, &args));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModerationCommand {
    Mute,
    Unmute,
    Ban,
    Unban,
    Kick,
    Warn,
}

impl ModerationCommand {
    fn parse(label: &str) -> Option<Self> {
        Some(match label {
            "mute" => Self::Mute,
            "unmute" => Self::Unmute,
            "ban" => Self::Ban,
            "unban" => Self::Unban,
            "kick" => Self::Kick,
            "warn" => Self::Warn,
            _ => return None,
        })
    }

    fn punishment(self) -> PunishmentKind {
        match self {
            Self::Mute | Self::Unmute => PunishmentKind::Mute,
            Self::Ban | Self::Unban => PunishmentKind::Ban,
            Self::Kick => PunishmentKind::Kick,
            Self::Warn => PunishmentKind::Warn,
        }
    }

    fn revokes(self) -> bool {
        matches!(self, Self::Unmute | Self::Unban)
    }
}

struct ModerationTarget {
    uuid: Uuid,
    name: String,
    rank: Rank,
    online: bool,
}

fn moderation_target(h: &HubService, name: &str) -> Option<ModerationTarget> {
    let snap = h.snapshot.read();
    if let Some(online) = snap.find_by_name(name) {
        return Some(ModerationTarget {
            uuid: online.uuid,
            name: online.name.clone(),
            rank: online.rank,
            online: true,
        });
    }
    // The current owner of a name comes first: a name given up or taken as a nickname must not get
    // somebody else punished. Chat shows nicknames, so those of online players count after that.
    let nicked = || {
        let mut online = snap.players.keys().filter_map(|u| h.profiles.get(u));
        let mine = |p: &&PlayerProfile| p.nick.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name));
        online.find(mine).map(|p| p.uuid)
    };
    let owner = h.friends.id_by_name(name).or_else(nicked)?;
    let profile = h.profiles.get(&owner)?;
    Some(ModerationTarget {
        uuid: profile.uuid,
        name: profile.name.clone(),
        rank: profile.active_rank(now_ms()),
        online: snap.players.contains_key(&profile.uuid),
    })
}

/// The punishment that lasts longer, like the login query picks it. An expired one never wins.
fn longer(old: Option<ActivePunishment>, new: ActivePunishment, now: i64) -> ActivePunishment {
    let end = |a: &ActivePunishment| a.expires_at_ms.unwrap_or(i64::MAX);
    match old.filter(|o| o.is_active(now)) {
        Some(old) if end(&old) > end(&new) => old,
        _ => new,
    }
}

/// Looks an offline player up in the database, then repeats the command with their profile.
fn moderate_offline(
    shared: &Arc<SharedHub>,
    h: &HubService,
    p: Uuid,
    cmd: ModerationCommand,
    args: &str,
) -> bool {
    let Some(db) = h.db.clone() else {
        return false;
    };
    let (shared, handle, args) = (shared.clone(), db.clone(), args.to_owned());
    db.spawn(async move {
        let (name, rest) = args.split_once(' ').unwrap_or((&args, ""));
        let found = handle
            .read(|db| async move { platform_db::profiles::load_profile_by_name(&db, name).await })
            .await;
        let mut h = shared.lock();
        match found {
            Ok(Some(profile)) => {
                // By the stored name: the argument may be a nickname.
                let args = format!("{} {rest}", profile.name);
                h.friends.remember_name(profile.uuid, &profile.name);
                if h.profile(profile.uuid).is_none() {
                    h.cache_profile(profile);
                }
                moderate(None, &mut h, p, cmd, &args);
            }
            Ok(None) => h.tell(p, "플레이어를 찾을 수 없습니다."),
            Err(e) => {
                tracing::warn!("offline player lookup failed: {e}");
                h.tell(p, "지금은 오프라인 플레이어를 조회할 수 없습니다.");
            }
        }
    });
    true
}

/// `<player> [duration] [reason]` with the duration filled in: an hour unless one is given.
fn with_mute_duration(args: &str) -> String {
    let (name, rest) = args.split_once(' ').unwrap_or((args, ""));
    let rest = rest.trim();
    let first = rest.split(' ').next().unwrap_or("");
    // A mistyped `10x` is an error, not a reason.
    if first.starts_with(|c: char| c.is_ascii_digit()) || parse_duration_ms(first).is_ok() {
        return format!("{name} {rest}");
    }
    format!("{name} 1h {rest}")
}

const MUTED_SHOWN: usize = 20;

/// The players this process knows who may not chat now, by name.
fn muted_players(h: &HubService, now: i64) -> Vec<&PlayerProfile> {
    let muted = |p: &&PlayerProfile| p.active_mute.as_ref().is_some_and(|m| m.is_active(now));
    let mut found: Vec<_> = h.profiles.values().filter(muted).collect();
    found.sort_by_cached_key(|p| p.name.to_lowercase());
    found
}

/// `/staff`: mutes in one place, over the same punishments as `/mute` and `/unmute`.
fn staff_command(shared: &Arc<SharedHub>, h: &mut HubService, p: Uuid, args: &str) {
    if !h.rank(p).is_staff() {
        return h.notify(p, h.messages.get("common.no-permission", &[]));
    }
    let (sub, rest) = args.split_once(' ').unwrap_or((args, ""));
    let now = now_ms();
    let about = |prof: &PlayerProfile| {
        let mute = prof.active_mute.as_ref();
        let left = mute.and_then(|m| m.expires_at_ms).map(|t| t.saturating_sub(now));
        [
            ("name", Placeholder::text(&prof.name)),
            ("remaining", Placeholder::Text(format_remaining_ms(left))),
            (
                "reason",
                Placeholder::text(mute.map_or("", |m| m.reason.as_str())),
            ),
        ]
    };
    match sub.to_ascii_lowercase().as_str() {
        "mute" | "뮤트" => moderate(Some(shared), h, p, ModerationCommand::Mute, rest),
        "unmute" | "언뮤트" | "해제" => {
            moderate(Some(shared), h, p, ModerationCommand::Unmute, rest);
        }
        "muted" | "mutelist" | "목록" | "리스트" => {
            let muted = muted_players(h, now);
            if muted.is_empty() {
                return h.notify(p, h.messages.get("staff.muted.empty", &[]));
            }
            let count = |n: usize| [("count", Placeholder::text(n))];
            let mut lines = vec![h.messages.get("staff.muted.header", &count(muted.len()))];
            for prof in muted.iter().take(MUTED_SHOWN) {
                lines.push(h.messages.get("staff.muted.line", &about(prof)));
            }
            if muted.len() > MUTED_SHOWN {
                let more = count(muted.len() - MUTED_SHOWN);
                lines.push(h.messages.get("staff.muted.more", &more));
            }
            for line in lines {
                h.notify(p, line);
            }
        }
        "info" | "정보" if !rest.trim().is_empty() => {
            let target = moderation_target(h, rest.trim());
            let Some(prof) = target.and_then(|t| h.profile(t.uuid)) else {
                return h.tell(p, "플레이어를 찾을 수 없습니다.");
            };
            let args = about(prof);
            let rank = h.rank_label(prof.active_rank(now));
            let muted = prof.active_mute.as_ref().is_some_and(|m| m.is_active(now));
            let mute = if muted {
                "staff.info.muted"
            } else {
                "staff.info.clear"
            };
            let lines = [
                h.messages.get("staff.info.header", &args),
                h.messages.get("staff.info.rank", &[("rank", rank)]),
                h.messages.get(mute, &args),
            ];
            for line in lines {
                h.notify(p, line);
            }
        }
        _ => h.notify(p, h.messages.get("staff.help", &[])),
    }
}

/// What can follow `/staff `.
fn suggest_staff(inst: &Instance, p: Uuid, typed: &str) -> (usize, Vec<String>) {
    let start = typed.rfind(' ').map_or(0, |i| i + 1);
    let prefix = typed[start..].to_lowercase();
    let words: Vec<&str> = typed[..start].split_whitespace().collect();
    let Some(shared) = inst.service::<SharedHub>() else {
        return (start, Vec::new());
    };
    let h = shared.lock();
    if !h.rank(p).is_staff() {
        return (start, Vec::new());
    }
    let owned = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let mut found = match words[..] {
        [] if prefix.is_empty() => owned(&["mute", "unmute", "muted", "info", "help"]),
        [] => owned(&[
            "mute",
            "unmute",
            "muted",
            "info",
            "help",
            "뮤트",
            "언뮤트",
            "해제",
            "목록",
            "정보",
        ]),
        ["unmute" | "언뮤트" | "해제"] => muted_players(&h, now_ms())
            .into_iter()
            .map(|prof| prof.name.clone())
            .collect(),
        ["mute" | "뮤트" | "info" | "정보"] => {
            let snap = h.snapshot.read();
            snap.players.values().map(|q| q.name.clone()).collect()
        }
        ["mute" | "뮤트", _] => owned(&["10m", "30m", "1h", "6h", "1d", "7d", "영구"]),
        _ => Vec::new(),
    };
    found.retain(|s| s.to_lowercase().starts_with(&prefix));
    (start, found)
}

/// `shared` allows a database lookup when the target is not known here.
pub(crate) fn moderate(
    shared: Option<&Arc<SharedHub>>,
    h: &mut HubService,
    p: Uuid,
    cmd: ModerationCommand,
    args: &str,
) {
    if !h.rank(p).is_staff() {
        h.tell(p, "관리 권한이 필요합니다.");
        return;
    }
    let args = args.trim();
    let mute_args;
    let args = if cmd == ModerationCommand::Mute {
        mute_args = with_mute_duration(args);
        mute_args.as_str()
    } else {
        args
    };
    let (target_name, duration, reason) = match cmd {
        ModerationCommand::Kick | ModerationCommand::Warn => {
            let (name, reason) = args.split_once(' ').unwrap_or((args, ""));
            (name.trim(), None, reason.trim())
        }
        ModerationCommand::Unmute | ModerationCommand::Unban => (args, None, ""),
        ModerationCommand::Mute | ModerationCommand::Ban => {
            let mut parts = args.splitn(3, ' ');
            let name = parts.next().unwrap_or("").trim();
            (name, parts.next(), parts.next().unwrap_or("").trim())
        }
    };
    let Some(target) = (!target_name.is_empty())
        .then(|| moderation_target(h, target_name))
        .flatten()
    else {
        let looking = !target_name.is_empty()
            && cmd != ModerationCommand::Kick
            && shared.is_some_and(|shared| moderate_offline(shared, h, p, cmd, args));
        if !looking {
            h.tell(p, "플레이어를 찾을 수 없습니다.");
        }
        return;
    };
    let actor_rank = h.rank(p);
    if is_protected_target(Some(actor_rank), target.rank) {
        h.tell(p, "대상에 대한 권한이 없습니다.");
        return;
    }
    let now = now_ms();
    if cmd.revokes() {
        let kind = cmd.punishment();
        let had_active = match kind {
            PunishmentKind::Ban => h
                .profile(target.uuid)
                .and_then(|prof| prof.active_ban.as_ref())
                .is_some_and(|ban| ban.is_active(now)),
            _ => h
                .profile(target.uuid)
                .and_then(|prof| prof.active_mute.as_ref())
                .is_some_and(|mute| mute.is_active(now)),
        };
        let db = h.stored_change(target.uuid);
        let outcome = h
            .moderation
            .revoke_punishment(kind, target.uuid, &target.name, |kind, uuid| {
                if let Some(db) = &db {
                    platform_db::profiles::write_punishment_revoke(
                        db.writer(),
                        uuid,
                        kind.as_db_str(),
                        Some(p),
                        "명령으로 해제",
                    );
                }
                Ok(usize::from(had_active))
            });
        match outcome {
            ModerationOutcome::Ok(_) | ModerationOutcome::NoneActive => {
                if let Some(prof) = h.profile_mut(target.uuid) {
                    if kind == PunishmentKind::Ban {
                        prof.active_ban = None;
                    } else {
                        prof.active_mute = None;
                    }
                }
                if kind == PunishmentKind::Ban {
                    return h.tell(p, "밴을 해제했습니다.");
                }
                let name = [("name", Placeholder::text(&target.name))];
                if !had_active {
                    return h.notify(p, h.messages.get("mute.none", &name));
                }
                h.notify(p, h.messages.get("mute.lifted", &name));
                h.notify(target.uuid, h.messages.get("mute.lifted-received", &[]));
            }
            ModerationOutcome::StorageError(_) => h.tell(
                p,
                if kind == PunishmentKind::Ban {
                    "밴을 해제할 수 없습니다."
                } else {
                    "채팅 제한을 해제할 수 없습니다."
                },
            ),
            ModerationOutcome::ProtectedTarget => h.tell(p, "대상에 대한 권한이 없습니다."),
            ModerationOutcome::BadDuration => {}
        }
        return;
    }
    let kind = cmd.punishment();
    let default_reason = match kind {
        PunishmentKind::Mute => "채팅 규칙 위반",
        _ => "규칙 위반",
    };
    let reason = if reason.is_empty() { default_reason } else { reason };
    let actor_name = h.name(p).to_owned();
    let db = h.stored_change(target.uuid);
    let outcome = h.moderation.issue_punishment(
        kind,
        Some((p, actor_name.as_str(), actor_rank)),
        (target.uuid, &target.name, target.rank),
        duration,
        reason,
        now,
        |record| {
            if let Some(db) = &db {
                platform_db::profiles::write_punishment(
                    db.writer(),
                    record.target,
                    record.kind.as_db_str(),
                    &record.reason,
                    record.actor,
                    record.issued_at_ms,
                    record.expires_at_ms,
                );
            }
            Ok(())
        },
    );
    match outcome {
        ModerationOutcome::Ok(record) => {
            if let Some(prof) = h.profile_mut(target.uuid) {
                match kind {
                    PunishmentKind::Ban => {
                        prof.active_ban = Some(longer(prof.active_ban.take(), record.to_active(0), now));
                    }
                    PunishmentKind::Mute => {
                        prof.active_mute = Some(longer(prof.active_mute.take(), record.to_active(0), now));
                    }
                    PunishmentKind::Kick | PunishmentKind::Warn => {}
                }
            }
            match kind {
                PunishmentKind::Mute => {
                    let left = record.expires_at_ms.map(|t| t.saturating_sub(now));
                    let args = [
                        ("name", Placeholder::text(&target.name)),
                        ("remaining", Placeholder::Text(format_remaining_ms(left))),
                        ("reason", Placeholder::text(reason)),
                    ];
                    h.notify(p, h.messages.get("mute.done", &args));
                    h.notify(target.uuid, h.messages.get("mute.received", &args));
                    h.notify(target.uuid, h.messages.get("mute.received-note", &[]));
                }
                PunishmentKind::Ban => {
                    h.tell(p, "플레이어를 밴했습니다.");
                    if target.online {
                        // The target may be on another instance; its next tick disconnects them.
                        let screen = ban_screen(&h.messages, reason, record.expires_at_ms, now);
                        h.kicks.insert(target.uuid, screen);
                    }
                }
                PunishmentKind::Kick => {
                    h.tell(p, "플레이어를 추방했습니다.");
                    if target.online {
                        let why = [("reason", Placeholder::text(reason))];
                        let screen = h.messages.get_in("proxy", "login.kicked", &why);
                        h.kicks.insert(target.uuid, screen);
                    }
                }
                PunishmentKind::Warn => {
                    h.tell(p, "경고를 보냈습니다.");
                    h.tell(target.uuid, format!("경고: {reason}"));
                }
            }
        }
        ModerationOutcome::BadDuration => {
            h.tell(p, "기간을 확인해 주세요. 30s, 10m, 2h, 7d, 1d12h, perm");
        }
        ModerationOutcome::ProtectedTarget => {
            h.tell(p, "대상에 대한 권한이 없습니다.");
        }
        ModerationOutcome::StorageError(_) => {
            h.tell(
                p,
                match kind {
                    PunishmentKind::Mute => "채팅을 제한할 수 없습니다.",
                    _ => "제재를 저장할 수 없습니다.",
                },
            );
        }
        ModerationOutcome::NoneActive => {}
    }
}

const REPORT_FLOOD_MS: i64 = 60_000;
const REPORT_FLOOD_MAX: usize = 3;

/// `/report <player> <reason>`: stored for `/reports` and shown to the staff online now.
fn file_report(h: &mut HubService, p: Uuid, args: &str, server: &str) {
    let Some((name, reason)) = args.split_once(' ').filter(|a| !a.1.trim().is_empty()) else {
        h.tell(p, "/신고 <플레이어> <사유>");
        return;
    };
    let target = h
        .online_id(name)
        .or_else(|| moderation_target(h, name).map(|t| t.uuid))
        .or_else(|| h.friends.id_by_name(name));
    let Some(target) = target else {
        h.tell(p, "플레이어를 찾을 수 없습니다.");
        return;
    };
    if target == p {
        return h.notify(p, h.messages.get("report.self", &[]));
    }
    let now = now_ms();
    if h.moderation.reports_since(p, now - REPORT_FLOOD_MS) >= REPORT_FLOOD_MAX {
        return h.notify(p, h.messages.get("report.too-many", &[]));
    }
    let reason: String = reason.trim().chars().take(200).collect();
    let (reporter_name, target_name) = (h.name(p).to_owned(), h.name(target).to_owned());
    h.moderation
        .file_report(p, &reporter_name, target, &target_name, &reason, now);
    if let Some(db) = &h.db {
        db_social::write_report(db.writer(), p, target, &reason, server);
    }
    let filed = h
        .messages
        .get("report.filed", &[("name", Placeholder::text(&target_name))]);
    h.notify(p, filed);
    let line = Component::text(format!(
        "[신고] {reporter_name} → {target_name} ({server})  {reason}  · /reports"
    ));
    let snap = h.snapshot.read();
    for staff in snap.players.values().filter(|o| o.rank.is_staff()) {
        h.notify(staff.uuid, line.clone());
    }
}

/// `/reports`: the open reports; `/reports accept|reject <id>` closes one.
fn reports(shared: &Arc<SharedHub>, h: &mut HubService, p: Uuid, args: &str) {
    if !h.rank(p).is_staff() {
        h.tell(p, "관리 권한이 필요합니다.");
        return;
    }
    let Some(db) = h.db.clone() else {
        // Without a database only this process's reports exist, and they cannot be closed.
        let lines: Vec<String> = h
            .moderation
            .recent_reports()
            .take(10)
            .map(|r| format!("#{} {} → {}  {}", r.id, r.reporter_name, r.target_name, r.reason))
            .collect();
        if lines.is_empty() {
            h.notify(p, h.messages.get("report.none", &[]));
        }
        for line in lines {
            h.tell(p, line);
        }
        return;
    };
    let mut words = args.split_whitespace();
    let handle = match (words.next(), words.next().map(str::parse::<i64>)) {
        (None, _) => None,
        (Some("accept" | "수락"), Some(Ok(id))) => Some((id, true)),
        (Some("reject" | "반려"), Some(Ok(id))) => Some((id, false)),
        _ => {
            h.tell(p, "/reports · /reports accept <번호> · /reports reject <번호>");
            return;
        }
    };
    let (shared, reader, messages) = (shared.clone(), db.clone(), h.messages.clone());
    db.spawn(async move {
        // Reports filed a moment ago are still in the writer's queue.
        let _ = reader.flush().await;
        let result = match handle {
            Some((id, accepted)) => reader
                .read(|db| async move { db_social::handle_report(&db, id, accepted, p).await })
                .await
                .map(|closed| {
                    let key = match (closed, accepted) {
                        (false, _) => "report.not-open",
                        (true, true) => "report.accepted",
                        (true, false) => "report.rejected",
                    };
                    vec![messages.get(key, &[("id", Placeholder::text(id))])]
                }),
            None => reader
                .read(|db| async move { db_social::open_reports(&db, 10).await })
                .await
                .map(|open| report_list(&messages, &open)),
        };
        let mut h = shared.lock();
        match result {
            Ok(lines) => lines.into_iter().for_each(|line| h.notify(p, line)),
            Err(e) => {
                tracing::warn!("reports: {e}");
                h.tell(p, "지금은 신고를 조회할 수 없습니다.");
            }
        }
    });
}

fn report_list(messages: &platform_ui::lang::Messages, open: &[db_social::OpenReport]) -> Vec<Component> {
    if open.is_empty() {
        return vec![messages.get("report.none", &[])];
    }
    let count = Placeholder::text(open.len());
    let mut lines = vec![messages.get("report.list-header", &[("count", count)])];
    let now = now_ms();
    lines.extend(open.iter().map(|r| {
        let ago = format_remaining_ms(Some(now.saturating_sub(r.created_at_ms)));
        messages.get(
            "report.list-line",
            &[
                ("id", Placeholder::text(r.id)),
                ("time", Placeholder::Text(format!("{ago} 전"))),
                ("reporter", Placeholder::text(&r.reporter_name)),
                ("target", Placeholder::text(&r.target_name)),
                ("reason", Placeholder::text(&r.reason)),
                ("server", Placeholder::text(&r.server)),
            ],
        )
    }));
    lines
}

fn command(inst: &mut Instance, p: Uuid, label: &str, args: &str) {
    let Some(shared) = inst.service::<SharedHub>() else {
        return;
    };
    let mut h = shared.lock();
    let args = args.trim();
    match label {
        "msg" | "reply" => return direct(&mut h, p, label == "reply", args),
        "pc" if !args.is_empty() => return h.send_chat(p, args, Channel::Party, &[], None),
        "fc" if !args.is_empty() => return h.send_chat(p, args, Channel::Friend, &[], None),
        _ => {}
    }
    if let Some(cmd) = ModerationCommand::parse(label) {
        return moderate(Some(&shared), &mut h, p, cmd, args);
    }
    match label {
        "report" => return file_report(&mut h, p, args, inst.name()),
        "reports" => return reports(&shared, &mut h, p, args),
        "staff" => return staff_command(&shared, &mut h, p, args),
        _ => {}
    }
    let (sub, rest) = args.split_once(' ').unwrap_or((args, ""));
    let sub = sub.to_ascii_lowercase();
    let (mut name, password) = if label == "party" && matches!(sub.as_str(), "join" | "참가" | "입장") {
        match rest.trim().split_once(char::is_whitespace) {
            Some((leader, pass)) => (leader.trim(), Some(pass.trim()).filter(|s| !s.is_empty())),
            None => (rest.trim(), None),
        }
    } else {
        (rest.trim(), None)
    };
    let action = match (label, sub.as_str()) {
        ("friend", "add" | "추가" | "요청") => "friend.add",
        ("friend", "accept" | "수락" | "승낙") => "friend.accept",
        ("friend", "deny" | "거절") => "friend.deny",
        ("friend", "cancel" | "취소") => "friend.cancel",
        ("friend", "remove" | "삭제") => "friend.remove",
        ("friend", "block" | "차단") | ("ignore", "add" | "추가" | "차단" | "block") => "block",
        ("friend", "unblock" | "해제") | ("ignore", "remove" | "삭제" | "해제" | "unblock") => {
            "unblock"
        }
        ("friend", "chat" | "채팅") | ("fc", _) => "friend.chat",
        ("party", "chat" | "채팅") | ("pc", _) => "party.chat",
        ("party", "create" | "생성" | "만들기") => "party.create",
        ("party", "invite" | "초대" | "inv") => "party.invite",
        ("party", "join" | "참가" | "입장") => "party.join",
        ("party", "accept" | "수락") => "party.accept",
        ("party", "deny" | "거절") => "party.deny",
        ("party", "leave" | "나가기" | "탈퇴") => "party.leave",
        ("party", "kick" | "추방" | "강퇴") => "party.kick",
        ("party", "transfer" | "위임") => "party.transfer",
        ("party", "public" | "공개") => "party.public",
        ("party", "private" | "비공개") => "party.private",
        ("party", "disband" | "해산") => "party.disband",
        ("party", "warp" | "소환" | "부르기") => "party.warp",
        ("channel", key) => {
            let channel = match key {
                "party" | "p" | "파티" if h.parties.party_of(p).is_some() => Channel::Party,
                "friend" | "f" | "친구" => Channel::Friend,
                "global" | "g" | "전체" => Channel::Global,
                _ => {
                    h.tell(p, "/채널 전체 · 친구 · 파티");
                    return;
                }
            };
            h.channels.insert(p, channel);
            h.tell(p, "채팅 채널을 변경했습니다.");
            return;
        }
        ("party", "" | "info" | "정보" | "list" | "목록")
        | ("friend" | "ignore", "" | "list" | "목록" | "menu" | "메뉴") => {
            let mut ids = match label {
                "party" => h
                    .parties
                    .party_of(p)
                    .map_or_else(Vec::new, |party| party.members.clone()),
                "friend" => h.friends.friend_ids(p),
                _ => h.friends.blocked_ids(p),
            };
            ids.sort_by_cached_key(|id| h.name(*id).to_lowercase());
            let lines = list_lines(&h, p, label, &ids);
            for line in lines {
                h.notify(p, line);
            }
            return;
        }
        ("friend" | "party" | "ignore", _) if name.is_empty() && h.online_id(args).is_some() => {
            name = args;
            match label {
                "friend" => "friend.add",
                "party" => "party.invite",
                _ => "block",
            }
        }
        _ => {
            h.tell(p,match label {
                "friend"=>"/친구 추가 · 수락 · 거절 · 삭제 · 취소 · 목록 · 채팅",
                "party"=>"/파티 생성 · 초대 · 수락 · 거절 · 참가 · 나가기 · 정보 · 위임 · 추방 · 소환 · 공개 · 비공개 · 해산 · 채팅",
                _=>"/차단 추가 · 해제 · 목록",
            });
            return;
        }
    };
    if action.ends_with(".chat") && !name.is_empty() {
        h.send_chat(
            p,
            name,
            if action == "party.chat" {
                Channel::Party
            } else {
                Channel::Friend
            },
            &[],
            None,
        );
        return;
    }
    let target = if name.is_empty() {
        None
    } else {
        let id = h.online_id(name).or_else(|| h.friends.id_by_name(name));
        if id.is_none() {
            h.tell(p, "플레이어를 찾을 수 없습니다.");
            return;
        }
        id
    };
    let result = h.social_action_with_password(p, action, target, password);
    h.report(p, result);
}

/// What `/friend`, `/party` and `/ignore` list: who, and where they are.
fn list_lines(h: &HubService, p: Uuid, label: &str, ids: &[Uuid]) -> Vec<Component> {
    let text = |key: &str, args: &[(&str, Placeholder)]| h.messages.get(key, args);
    let name = |id: Uuid| ("name", Placeholder::text(h.name(id)));
    let online = h.snapshot.read();
    let place = |id: Uuid| online.players.get(&id).map(|who| instance_label(&who.instance));
    let count = ("count", Placeholder::text(ids.len()));
    if ids.is_empty() {
        return vec![match label {
            "party" => text("party.not-in-party", &[]),
            "friend" => text("friend.list.empty", &[]),
            _ => text("block.list.empty", &[]),
        }];
    }
    let leader = h.parties.party_of(p).map(|party| party.leader);
    let mut lines = vec![match label {
        "party" => text("party.list.header", &[count]),
        "friend" => text("friend.list.header", &[count]),
        _ => text("block.list.header", &[count]),
    }];
    lines.extend(ids.iter().map(|&id| match (label, place(id)) {
        ("party", place) => {
            let place = place.unwrap_or_else(|| "오프라인".to_owned());
            let key = if leader == Some(id) {
                "party.list.leader"
            } else {
                "party.list.member"
            };
            text(key, &[name(id), ("server", Placeholder::text(place))])
        }
        ("friend", Some(place)) => text(
            "friend.list.online",
            &[name(id), ("server", Placeholder::text(place))],
        ),
        _ => text("friend.list.offline", &[name(id)]),
    }));
    lines
}

pub fn install(r: &mut Registry) {
    macro_rules! bind {
        ($label:literal $(, $alias:literal)*) => { bind!(@ 0, $label $(, $alias)*) };
        (@ $perms:expr, $label:literal $(, $alias:literal)*) => {
            for name in [$label,$($alias),*] {
                let root=r.commands.literal(ROOT,name);
                if $perms != 0 {
                    r.commands.requires(root,$perms);
                }
                let handler=CommandFn(|inst,p,args|command(inst,p,$label,args.str("args")));
                r.commands.executes(root,handler);
                let args=r.commands.argument(root,"args",Parser::Greedy);
                r.commands.executes(args,handler);
                if $label == "staff" {
                    r.commands.ask_server(args);
                    r.suggest.insert(args, suggest_staff);
                }
            }
        };
    }
    bind!("friend", "f", "친구");
    bind!("party", "p", "파티");
    bind!("ignore", "차단");
    bind!("pc", "파티채팅");
    bind!("fc", "친구채팅");
    bind!("channel", "채널", "ch", "채팅", "챗");
    bind!("msg", "m", "w", "tell", "귓", "귓속말");
    bind!("reply", "r", "답장");
    bind!(@ STAFF, "staff", "운영", "운영진");
    bind!(@ STAFF, "mute", "뮤트");
    bind!(@ STAFF, "unmute", "언뮤트");
    bind!(@ STAFF, "ban", "밴");
    bind!(@ STAFF, "unban", "언밴");
    bind!(@ STAFF, "kick", "킥", "추방");
    bind!(@ STAFF, "warn", "경고");
    bind!("report", "신고");
    bind!(@ STAFF, "reports", "신고목록");
}
