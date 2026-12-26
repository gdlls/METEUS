//! Social & moderation features for METEUS (parties, friends, blocks, `/msg`/`/r`,
//! moderation commands, and reports).

pub mod friends;
pub mod moderation;
pub mod party;

#[cfg(test)]
mod tests {
    use super::friends::{DirectMessageResult, FriendRequestResult, FriendService, OnlineSummary};
    use super::moderation::{ModerationOutcome, ModerationService, PunishmentKind};
    use super::party::{INVITE_TTL_MS, PartyError, PartyEvent, PartyService};
    use platform_db::profiles::{Audience, PlayerSettings};
    use platform_db::ranks::Rank;
    use uuid::Uuid;

    #[test]
    fn party_fixes_all_four_section9_bugs() {
        let mut ps = PartyService::new();
        let alice = Uuid::from_u128(1);
        let bob = Uuid::from_u128(2);
        let carol = Uuid::from_u128(3);

        // Bug 3: invite when target offline/blocked/refuses must NOT create a party for inviter.
        assert_eq!(
            ps.invite(alice, Rank::Default, bob, false, false, true, 1_000),
            Err(PartyError::TargetOffline)
        );
        assert_eq!(ps.party_count(), 0);
        assert_eq!(
            ps.invite(alice, Rank::Default, bob, true, false, false, 1_000),
            Err(PartyError::TargetDisabled)
        );
        assert_eq!(ps.party_count(), 0);

        // Bug 2: deny(None) drops expired invites and denies newest non-expired invite.
        assert!(
            ps.invite(alice, Rank::Youtuber, bob, true, false, true, 1_000)
                .is_ok()
        );
        assert!(
            ps.invite(carol, Rank::Default, bob, true, false, true, 10_000)
                .is_ok()
        );
        // At t = 65_000: Alice's invite (1_000) expired (>60s), Carol's (10_000) is still live!
        let expired_only = ps.deny(bob, Some(alice), 65_000);
        assert_eq!(expired_only, Err(PartyError::NoInvite));

        let dave = Uuid::from_u128(4);
        assert!(
            ps.invite(dave, Rank::Default, bob, true, false, true, 64_000)
                .is_ok()
        );
        let denied = ps.deny(bob, None, 65_000).expect("newest invite denied");
        assert_eq!(
            denied,
            PartyEvent::Denied {
                inviter: dave,
                player: bob
            }
        );

        // Bug 1: single Joined event returned on accept (caller broadcasts once).
        let joined = ps.accept(bob, carol, 66_000).expect("carol's invite still live");
        match joined {
            PartyEvent::Joined {
                member, recipients, ..
            } => {
                assert_eq!(member, bob);
                assert_eq!(recipients, vec![carol, bob]);
            }
            other => panic!("unexpected: {other:?}"),
        }

        // Bug 4: transfer never introduces a social quota.
        let before = ps.party_of(carol).unwrap().max_size;
        assert_eq!(before, Rank::Default.max_party_members());
        let ev = ps.transfer(carol, bob, Rank::Youtuber).unwrap();
        match ev {
            PartyEvent::Transferred {
                new_leader,
                new_max_size,
                ..
            } => {
                assert_eq!(new_leader, bob);
                assert_eq!(new_max_size, Rank::Youtuber.max_party_members());
            }
            other => panic!("unexpected: {other:?}"),
        }
        assert_eq!(
            ps.party_of(bob).unwrap().max_size,
            Rank::Youtuber.max_party_members()
        );

        // D43: set_open / set_friendly_fire returns the post-toggle boolean.
        assert!(ps.set_open(bob, None).unwrap());
        assert!(!ps.set_open(bob, None).unwrap());

        let _ = INVITE_TTL_MS;
    }

    #[test]
    fn ordinary_accounts_have_no_social_quota_and_invites_are_scoped() {
        let p = Uuid::from_u128(2026);
        let mut ps = PartyService::new();
        let mut fs = FriendService::new();
        ps.create(p, Rank::Default).unwrap();
        for n in 1..=320 {
            let target = Uuid::from_u128(n);
            assert_eq!(
                fs.send_request(p, Rank::Default, target, Audience::All, 0),
                FriendRequestResult::Sent
            );
            ps.invite(p, Rank::Default, target, true, false, true, 0).unwrap();
            ps.accept(target, p, 1).unwrap();
        }
        assert_eq!(fs.outgoing_requests(p).len(), 320);
        for id in fs.outgoing_requests(p) {
            assert_eq!(fs.accept_request(id, None), Some(p));
        }
        assert_eq!(fs.friend_ids(p).len(), 320);
        assert_eq!(
            fs.send_request(p, Rank::Default, Uuid::nil(), Audience::All, 1),
            FriendRequestResult::Sent
        );
        assert_eq!(ps.party_of(p).unwrap().members.len(), 321);
        let guest = Uuid::from_u128(321);
        ps.invite(p, Rank::Default, guest, true, false, true, 1).unwrap();
        ps.disband(p).unwrap();
        ps.create(p, Rank::Default).unwrap();
        assert_eq!(ps.accept(guest, p, 2), Err(PartyError::NoInvite));
        let format = super::moderation::format_remaining_ms;
        assert_eq!(format(None), "영구");
        assert_eq!(format(Some(-1)), "0초");
        assert_eq!(format(Some(1)), "1초");
        assert_ne!(format(Some(i64::MAX - 1)), "0초");
    }

    #[test]
    fn friends_network_online_lookup_and_dm_rules() {
        let mut fs = FriendService::new();
        let a = Uuid::from_u128(10);
        let b = Uuid::from_u128(20);
        assert_eq!(
            fs.send_request(a, Rank::Default, b, Audience::All, 1_000),
            FriendRequestResult::Sent
        );
        assert_eq!(fs.accept_request(b, None), Some(a));

        // Friend is on bedwars-2 even though viewer is on lobby-1 -> appears online!
        let list = fs.list_friends(a, &|id| {
            (id == b).then(|| OnlineSummary {
                uuid: b,
                name: "Buddy".into(),
                instance: "bedwars-2".into(),
                role: "bedwars".into(),
            })
        });
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].online.as_ref().unwrap().instance, "bedwars-2");

        // Block terminates friendship and blocks DMs.
        assert!(fs.block(b, a));
        assert!(!fs.are_friends(a, b));
        let dm = fs.send_direct_message(a, Rank::Default, false, b, &PlayerSettings::default(), "hello");
        assert_eq!(dm, DirectMessageResult::RefusedKey("msg.blocked"));
    }

    #[test]
    fn moderation_reports_db_failure_to_staff() {
        let ms = ModerationService::new();
        let mod_id = Uuid::from_u128(100);
        let target_id = Uuid::from_u128(101);

        let res = ms.issue_punishment(
            PunishmentKind::Ban,
            Some((mod_id, "ModOne", Rank::Moderator)),
            (target_id, "Cheater", Rank::Default),
            Some("7d"),
            "cheat",
            5_000,
            |_| Err("connection refused".into()),
        );
        assert_eq!(res, ModerationOutcome::StorageError("connection refused".into()));

        let revoke = ms.revoke_punishment(PunishmentKind::Mute, target_id, "Cheater", |_, _| {
            Err("db timeout".into())
        });
        assert_eq!(revoke, ModerationOutcome::StorageError("db timeout".into()));
    }

    #[test]
    fn party_open_password_is_required_and_invite_cleared_on_join() {
        let mut ps = PartyService::new();
        let leader = Uuid::from_u128(10);
        let friend = Uuid::from_u128(11);
        let third = Uuid::from_u128(12);

        ps.create(leader, Rank::Default).unwrap();
        ps.set_open(leader, Some(true)).unwrap();
        ps.set_password(leader, Some("secret".into())).unwrap();

        // Wrong or missing password fails even when party is open.
        assert_eq!(
            ps.join_public(friend, leader, None),
            Err(PartyError::WrongPassword)
        );
        assert_eq!(
            ps.join_public(friend, leader, Some("wrong")),
            Err(PartyError::WrongPassword)
        );

        // Stale invites to friend are cleaned on public join; invite auto-create cleans inviter's invites.
        ps.create(third, Rank::Default).unwrap();
        ps.invite(third, Rank::Default, friend, true, false, true, 1_000)
            .unwrap();
        ps.join_public(friend, leader, Some("secret")).unwrap();
        assert!(ps.invites_of(friend, 1_000).is_empty());
    }

    #[test]
    fn durations_combine_units() {
        let parse = super::moderation::parse_duration_ms;
        assert_eq!(parse("30s"), Ok(Some(30_000)));
        assert_eq!(parse("1d12h"), Ok(Some(36 * 3_600_000)));
        assert_eq!(parse("영구"), Ok(None));
        for bad in [
            "",
            "5",
            "d",
            "0m",
            "-5m",
            "1d12",
            "1x",
            "5 m",
            "99999999999999w",
            "3é",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn stored_relations_replace_memory_and_leave_nothing_behind() {
        use platform_db::social::{Relation, Relations};
        let ids: Vec<Uuid> = (1..=5).map(Uuid::from_u128).collect();
        let (me, friend, asks, asked, blocked) = (ids[0], ids[1], ids[2], ids[3], ids[4]);
        let request = |uuid, name: &str| Relation {
            uuid,
            name: name.into(),
            created_ms: 5,
        };
        let stored = Relations {
            friends: vec![(friend, "Friend".into())],
            incoming: vec![request(asks, "Asks")],
            outgoing: vec![request(asked, "Asked")],
        };
        let mut fs = FriendService::new();
        fs.seed_friends(me, asks);
        for _ in 0..2 {
            fs.restore(me, &stored, &[(blocked, "Blocked".into())]);
        }
        assert_eq!(fs.friend_ids(me), vec![friend]);
        assert!(fs.are_friends(friend, me) && !fs.are_friends(asks, me));
        assert_eq!(fs.pending_requests(me), vec![asks]);
        assert_eq!(fs.outgoing_requests(me), vec![asked]);
        assert!(fs.blocks(me, blocked));
        assert_eq!(fs.id_by_name("blocked"), Some(blocked));
        assert_eq!(fs.accept_request(me, None), Some(asks));
        fs.forget(me);
        assert!(fs.friend_ids(friend).is_empty() && fs.friend_ids(me).is_empty());
        assert!(fs.outgoing_requests(me).is_empty() && !fs.blocks(me, blocked));
    }

    #[test]
    fn a_new_party_can_invite_again_after_the_old_one_ended() {
        let mut ps = PartyService::new();
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        ps.invite(a, Rank::Default, b, true, false, true, 0).unwrap();
        assert_eq!(
            ps.invite(a, Rank::Default, b, true, false, true, 1),
            Err(PartyError::Cooldown)
        );
        ps.leave(a, &|_| Rank::Default);
        ps.invite(a, Rank::Default, b, true, false, true, 2).unwrap();
        ps.accept(b, a, 3).unwrap();
        ps.invite(a, Rank::Default, c, true, false, true, 4).unwrap();
        // The leader disconnects: the next member leads and the leader's invites are gone.
        ps.remove_player(a, &|_| Rank::Default);
        assert_eq!(ps.party_of(b).unwrap().leader, b);
        assert_eq!(ps.accept(c, a, 5), Err(PartyError::NoInvite));
    }
}
