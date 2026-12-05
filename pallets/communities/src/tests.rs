use crate as pallet_communities;
use crate::*;
use frame_support::{assert_noop, assert_ok, construct_runtime, derive_impl, parameter_types};
use sp_runtime::{traits::BlakeTwo256, BuildStorage};
construct_runtime!(pub enum Test { System: frame_system, Balances:pallet_balances, CommunitiesPallet:pallet_communities });
#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
    type Block = frame_system::mocking::MockBlock<Self>;
    type AccountData = pallet_balances::AccountData<u64>;
}
#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
    type AccountStore = System;
}
parameter_types! {pub const Deposit:u64=10;}
impl crate::Config for Test {
    type Currency = Balances;
    type RegistrationDeposit = Deposit;
}
fn name(s: &str) -> Name {
    s.as_bytes().to_vec().try_into().unwrap()
}
fn hash(n: u8) -> <Test as frame_system::Config>::Hash {
    use sp_runtime::traits::Hash;
    BlakeTwo256::hash(&[n])
}
fn env(work: impl FnOnce()) {
    let mut t = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .unwrap();
    pallet_balances::GenesisConfig::<Test> {
        balances: vec![(1, 100), (2, 100), (3, 100), (4, 100), (5, 100)],
        ..Default::default()
    }
    .assimilate_storage(&mut t)
    .unwrap();
    frame_support::__private::TestExternalities::new(t).execute_with(|| {
        System::set_block_number(1);
        work();
    });
}
fn register() {
    assert_ok!(CommunitiesPallet::register(
        RuntimeOrigin::signed(1),
        name("Science"),
        Default::default(),
        1
    ));
}
fn join(account: u64, role: u8) {
    let rev = Members::<Test>::get(0, account).map_or(0, |m| m.revision);
    assert_ok!(CommunitiesPallet::invite(
        RuntimeOrigin::signed(1),
        0,
        account,
        role,
        None,
        rev
    ));
    assert_ok!(CommunitiesPallet::accept(
        RuntimeOrigin::signed(account),
        0,
        rev + 1
    ));
}
fn draft() {
    assert_ok!(CommunitiesPallet::create_article(
        RuntimeOrigin::signed(1),
        0,
        hash(1)
    ));
    assert_ok!(CommunitiesPallet::request_review(
        RuntimeOrigin::signed(1),
        0,
        1,
        0
    ));
}
#[test]
fn registration_and_custom_roles() {
    env(|| {
        register();
        assert_eq!(Balances::reserved_balance(1), 10);
        assert_eq!(Roles::<Test>::get(0, 1).unwrap().permissions, 15);
        assert_noop!(
            CommunitiesPallet::create_role(RuntimeOrigin::signed(2), 0, 3, name("Writer"), 9),
            Error::<Test>::Forbidden
        );
        assert_noop!(
            CommunitiesPallet::create_role(RuntimeOrigin::signed(1), 0, 3, name("Root"), 31),
            Error::<Test>::Invalid
        );
        assert_ok!(CommunitiesPallet::create_role(
            RuntimeOrigin::signed(1),
            0,
            3,
            name("Writer"),
            9
        ));
        assert_noop!(
            CommunitiesPallet::create_role(RuntimeOrigin::signed(1), 0, 3, name("Stale"), 1),
            Error::<Test>::Stale
        );
        join(2, 3);
        assert_eq!(CommunitiesPallet::permissions(0, &2), 9);
        assert_eq!(NextCommunity::<Test>::get(), 1);
    });
}
#[test]
fn consent_revocation_stale_and_expiry() {
    env(|| {
        register();
        assert_ok!(CommunitiesPallet::invite(
            RuntimeOrigin::signed(1),
            0,
            2,
            1,
            Some(5),
            0
        ));
        assert_eq!(CommunitiesPallet::permissions(0, &2), 0);
        assert_ok!(CommunitiesPallet::accept(RuntimeOrigin::signed(2), 0, 1));
        assert_eq!(CommunitiesPallet::permissions(0, &2), 15);
        System::set_block_number(5);
        assert_eq!(CommunitiesPallet::permissions(0, &2), 0);
        assert_ok!(CommunitiesPallet::revoke(RuntimeOrigin::signed(1), 0, 2, 2));
        assert_noop!(
            CommunitiesPallet::accept(RuntimeOrigin::signed(2), 0, 1),
            Error::<Test>::Stale
        );
        assert_noop!(
            CommunitiesPallet::invite(RuntimeOrigin::signed(1), 0, 2, 1, Some(5), 3),
            Error::<Test>::Expired
        );
        assert_ok!(CommunitiesPallet::invite(
            RuntimeOrigin::signed(1),
            0,
            2,
            0,
            None,
            3
        ));
        assert_ok!(CommunitiesPallet::revoke(RuntimeOrigin::signed(2), 0, 2, 4));
        assert_noop!(
            CommunitiesPallet::accept(RuntimeOrigin::signed(2), 0, 4),
            Error::<Test>::Stale
        );
    });
}
#[test]
fn manager_cannot_escalate_or_remove_owner_admin() {
    env(|| {
        register();
        join(2, 2);
        join(3, 2);
        assert_noop!(
            CommunitiesPallet::invite(RuntimeOrigin::signed(2), 0, 4, 2, None, 0),
            Error::<Test>::Forbidden
        );
        assert_noop!(
            CommunitiesPallet::revoke(RuntimeOrigin::signed(2), 0, 3, 2),
            Error::<Test>::Forbidden
        );
        assert_noop!(
            CommunitiesPallet::invite(RuntimeOrigin::signed(2), 0, 3, 0, None, 2),
            Error::<Test>::Forbidden
        );
        assert_noop!(
            CommunitiesPallet::revoke(RuntimeOrigin::signed(2), 0, 1, 0),
            Error::<Test>::Forbidden
        );
        assert_ok!(CommunitiesPallet::revoke(RuntimeOrigin::signed(2), 0, 2, 2));
    });
}
#[test]
fn exact_version_independent_review_and_release() {
    env(|| {
        register();
        join(2, 1);
        join(3, 0);
        draft();
        assert_noop!(
            CommunitiesPallet::review(RuntimeOrigin::signed(1), 0, 1, 1, true),
            Error::<Test>::SelfReview
        );
        assert_noop!(
            CommunitiesPallet::review(RuntimeOrigin::signed(3), 0, 1, 1, true),
            Error::<Test>::Forbidden
        );
        assert_noop!(
            CommunitiesPallet::publish(RuntimeOrigin::signed(1), 0, 1, 1, 0),
            Error::<Test>::WrongState
        );
        assert_ok!(CommunitiesPallet::review(
            RuntimeOrigin::signed(2),
            0,
            1,
            1,
            true
        ));
        assert_noop!(
            CommunitiesPallet::review(RuntimeOrigin::signed(2), 0, 1, 1, true),
            Error::<Test>::AlreadyApproved
        );
        assert_noop!(
            CommunitiesPallet::publish(RuntimeOrigin::signed(2), 0, 1, 1, 0),
            Error::<Test>::Forbidden
        );
        assert_ok!(CommunitiesPallet::publish(
            RuntimeOrigin::signed(1),
            0,
            1,
            1,
            0
        ));
        assert_eq!(Articles::<Test>::get(0).unwrap().state, 3);
        assert_ok!(CommunitiesPallet::publish(
            RuntimeOrigin::signed(1),
            0,
            1,
            1,
            1
        ));
        assert_ok!(CommunitiesPallet::revise(
            RuntimeOrigin::signed(1),
            0,
            1,
            hash(2)
        ));
        assert_eq!(Articles::<Test>::get(0).unwrap().state, 0);
        assert!(Articles::<Test>::get(0).unwrap().approvals.is_empty());
        assert_noop!(
            CommunitiesPallet::review(RuntimeOrigin::signed(2), 0, 1, 1, true),
            Error::<Test>::Stale
        );
        assert_noop!(
            CommunitiesPallet::publish(RuntimeOrigin::signed(1), 0, 2, 2, 1),
            Error::<Test>::WrongState
        );
    });
}
#[test]
fn revoked_vote_policy_and_change_request() {
    env(|| {
        register();
        join(2, 1);
        draft();
        assert_ok!(CommunitiesPallet::review(
            RuntimeOrigin::signed(2),
            0,
            1,
            1,
            true
        ));
        assert_ok!(CommunitiesPallet::revoke(RuntimeOrigin::signed(1), 0, 2, 2));
        assert_noop!(
            CommunitiesPallet::publish(RuntimeOrigin::signed(1), 0, 1, 1, 0),
            Error::<Test>::QuorumMissing
        );
        join(3, 1);
        assert_ok!(CommunitiesPallet::set_policy(
            RuntimeOrigin::signed(1),
            0,
            1,
            name("Science"),
            Default::default(),
            1
        ));
        assert_noop!(
            CommunitiesPallet::review(RuntimeOrigin::signed(3), 0, 1, 1, true),
            Error::<Test>::PolicyChanged
        );
        assert_ok!(CommunitiesPallet::request_review(
            RuntimeOrigin::signed(1),
            0,
            1,
            1
        ));
        assert!(Articles::<Test>::get(0).unwrap().approvals.is_empty());
        assert_ok!(CommunitiesPallet::review(
            RuntimeOrigin::signed(3),
            0,
            1,
            2,
            false
        ));
        assert_eq!(Articles::<Test>::get(0).unwrap().state, 0);
        assert_noop!(
            CommunitiesPallet::review(RuntimeOrigin::signed(3), 0, 1, 2, true),
            Error::<Test>::Stale
        );
        assert_ok!(CommunitiesPallet::request_review(
            RuntimeOrigin::signed(1),
            0,
            1,
            3
        ));
        assert_ok!(CommunitiesPallet::review(
            RuntimeOrigin::signed(3),
            0,
            1,
            4,
            true
        ));
        assert_ok!(CommunitiesPallet::publish(
            RuntimeOrigin::signed(1),
            0,
            1,
            4,
            0
        ));
        assert_ok!(CommunitiesPallet::withdraw(RuntimeOrigin::signed(1), 0, 1));
        assert_eq!(Articles::<Test>::get(0).unwrap().state, 5);
    });
}
#[test]
fn ownership_requires_consent() {
    env(|| {
        register();
        assert_noop!(
            CommunitiesPallet::accept_owner(RuntimeOrigin::signed(2), 0),
            Error::<Test>::Forbidden
        );
        assert_ok!(CommunitiesPallet::propose_owner(
            RuntimeOrigin::signed(1),
            0,
            2
        ));
        assert_ok!(CommunitiesPallet::accept_owner(RuntimeOrigin::signed(2), 0));
        assert_eq!(CommunitiesPallet::permissions(0, &1), 0);
        assert_eq!(CommunitiesPallet::permissions(0, &2), 31);
        assert_noop!(
            CommunitiesPallet::set_policy(
                RuntimeOrigin::signed(1),
                0,
                1,
                name("Stolen"),
                Default::default(),
                1
            ),
            Error::<Test>::Forbidden
        );
    });
}

#[test]
fn last_admin_cannot_resign() {
    env(|| {
        register();
        assert_noop!(
            CommunitiesPallet::resign_admin(RuntimeOrigin::signed(1), 0, 2),
            Error::<Test>::Forbidden
        );
        join(2, 1);
        assert_noop!(
            CommunitiesPallet::resign_admin(RuntimeOrigin::signed(1), 0, 2),
            Error::<Test>::Forbidden
        );
        join(2, 2);
        assert_ok!(CommunitiesPallet::resign_admin(
            RuntimeOrigin::signed(1),
            0,
            2
        ));
        assert_eq!(CommunitiesPallet::permissions(0, &1), 0);
        assert_eq!(CommunitiesPallet::permissions(0, &2), 31);
        assert_noop!(
            CommunitiesPallet::resign_admin(RuntimeOrigin::signed(2), 0, 1),
            Error::<Test>::Forbidden
        );
    });
}

#[test]
fn quorum_needs_distinct_eligible_reviewers() {
    env(|| {
        register();
        join(2, 1);
        join(3, 1);
        assert_ok!(CommunitiesPallet::set_policy(
            RuntimeOrigin::signed(1),
            0,
            1,
            name("Science"),
            Default::default(),
            2
        ));
        draft();
        assert_ok!(CommunitiesPallet::review(
            RuntimeOrigin::signed(2),
            0,
            1,
            1,
            true
        ));
        assert_eq!(Articles::<Test>::get(0).unwrap().state, 1);
        assert_noop!(
            CommunitiesPallet::publish(RuntimeOrigin::signed(1), 0, 1, 1, 0),
            Error::<Test>::WrongState
        );
        assert_ok!(CommunitiesPallet::review(
            RuntimeOrigin::signed(3),
            0,
            1,
            1,
            true
        ));
        assert_ok!(CommunitiesPallet::publish(
            RuntimeOrigin::signed(1),
            0,
            1,
            1,
            0
        ));
        assert_ok!(CommunitiesPallet::revoke(RuntimeOrigin::signed(1), 0, 2, 2));
        assert_eq!(Articles::<Test>::get(0).unwrap().state, 3);
    });
}
#[test]
fn expired_admin_cannot_receive_handover_and_no_empty_commitment() {
    env(|| {
        register();
        assert_ok!(CommunitiesPallet::invite(
            RuntimeOrigin::signed(1),
            0,
            2,
            2,
            Some(3),
            0
        ));
        assert_ok!(CommunitiesPallet::accept(RuntimeOrigin::signed(2), 0, 1));
        System::set_block_number(3);
        assert_noop!(
            CommunitiesPallet::resign_admin(RuntimeOrigin::signed(1), 0, 2),
            Error::<Test>::Forbidden
        );
        assert_noop!(
            CommunitiesPallet::create_article(RuntimeOrigin::signed(1), 0, Default::default()),
            Error::<Test>::Invalid
        );
        assert_noop!(
            CommunitiesPallet::create_article(RuntimeOrigin::signed(3), 0, hash(1)),
            Error::<Test>::Forbidden
        );
    });
}

#[test]
fn names_descriptions_and_role_names_are_validated_on_chain() {
    env(|| {
        assert_noop!(
            CommunitiesPallet::register(
                RuntimeOrigin::signed(1),
                name("   "),
                Default::default(),
                1
            ),
            Error::<Test>::Invalid
        );
        assert_noop!(
            CommunitiesPallet::register(
                RuntimeOrigin::signed(1),
                name("Valid"),
                vec![255].try_into().unwrap(),
                1
            ),
            Error::<Test>::Invalid
        );
        register();
        assert_noop!(
            CommunitiesPallet::create_role(
                RuntimeOrigin::signed(1),
                0,
                3,
                name("administrator"),
                1
            ),
            Error::<Test>::Invalid
        );
    });
}
#[test]
fn reappointing_editor_cannot_resurrect_old_approval() {
    env(|| {
        register();
        join(2, 1);
        draft();
        assert_ok!(CommunitiesPallet::review(
            RuntimeOrigin::signed(2),
            0,
            1,
            1,
            true
        ));
        assert_ok!(CommunitiesPallet::revoke(RuntimeOrigin::signed(1), 0, 2, 2));
        join(2, 1);
        assert_noop!(
            CommunitiesPallet::publish(RuntimeOrigin::signed(1), 0, 1, 1, 0),
            Error::<Test>::QuorumMissing
        );
        assert_ok!(CommunitiesPallet::request_review(
            RuntimeOrigin::signed(1),
            0,
            1,
            1
        ));
        assert_ok!(CommunitiesPallet::review(
            RuntimeOrigin::signed(2),
            0,
            1,
            2,
            true
        ));
        assert_ok!(CommunitiesPallet::publish(
            RuntimeOrigin::signed(1),
            0,
            1,
            2,
            0
        ));
    });
}

#[test]
fn a_successor_admin_resigning_also_relinquishes_their_stored_admin_role() {
    env(|| {
        register();
        join(2, 2);
        join(3, 2);
        assert_ok!(CommunitiesPallet::resign_admin(
            RuntimeOrigin::signed(1),
            0,
            2
        ));
        assert_ok!(CommunitiesPallet::resign_admin(
            RuntimeOrigin::signed(2),
            0,
            3
        ));
        assert_eq!(CommunitiesPallet::permissions(0, &2), 0);
        assert!(Members::<Test>::get(0, 2).unwrap().role.is_none());
        assert_eq!(CommunitiesPallet::permissions(0, &3), 31);
    });
}
