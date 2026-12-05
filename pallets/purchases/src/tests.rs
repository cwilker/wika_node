use crate as pallet_purchases;
use frame_support::{
    assert_noop, assert_ok, construct_runtime, derive_impl,
    traits::{tokens::fungible::Mutate, ConstU32, Hooks},
};
use frame_system::mocking::MockBlock;
construct_runtime!(pub enum Test { System: frame_system, Balances: pallet_balances, Purchases: pallet_purchases });
#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
    type Block = MockBlock<Self>;
    type AccountData = pallet_balances::AccountData<u64>;
}
#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
    type AccountStore = System;
}
thread_local! { static NOW: core::cell::Cell<u64> = const { core::cell::Cell::new(100) }; }
pub struct Clock;
impl frame_support::traits::UnixTime for Clock { fn now() -> core::time::Duration { core::time::Duration::from_secs(NOW.with(|n| n.get())) } }
impl crate::Config for Test {
    type Time = Clock;
    type MinBillingInterval = ConstU32<10>;
    type MaxMandates = ConstU32<2>;
    type Currency = Balances;
    type MaxOrderLifetime = ConstU32<10>;
    type MaxPurchasesPerExpiry = ConstU32<2>;
}
fn run(f: impl FnOnce()) {
    let mut ext = frame_support::__private::TestExternalities::default();
    ext.execute_with(|| {
        NOW.with(|n| n.set(100));
        System::set_block_number(1);
        Balances::set_balance(&1, 100);
        f()
    });
}
fn pay(salt: u8, expires: u64) -> frame_support::dispatch::DispatchResult {
    Purchases::purchase(
        RuntimeOrigin::signed(1),
        2,
        10,
        expires,
        [salt; 32],
        [3; 32].into(),
    )
}
#[test]
fn transfer_once_and_prune_without_replay() {
    run(|| {
        assert_ok!(pay(1, 5));
        assert_eq!(Balances::free_balance(1), 90);
        assert_eq!(Balances::free_balance(2), 10);
        assert_noop!(pay(1, 5), crate::Error::<Test>::AlreadyPurchased);
        System::set_block_number(6);
        Purchases::on_initialize(6);
        assert_eq!(crate::Consumed::<Test>::iter().count(), 0);
        assert_noop!(pay(1, 5), crate::Error::<Test>::Expired);
    });
}
#[test]
fn capacity_and_failed_transfer_are_atomic() {
    run(|| {
        assert_ok!(pay(1, 5));
        assert_ok!(pay(2, 5));
        assert_noop!(pay(3, 5), crate::Error::<Test>::ExpiryCapacity);
        assert_eq!(Balances::free_balance(1), 80);
        let result = Purchases::purchase(
            RuntimeOrigin::signed(1),
            2,
            1000,
            6,
            [4; 32],
            [3; 32].into(),
        );
        assert!(result.is_err());
        assert!(crate::Expiring::<Test>::get(7).is_empty());
        assert_eq!(crate::Consumed::<Test>::iter().count(), 2);
    });
}
#[test]
fn expiry_boundaries_and_references() {
    run(|| {
        assert_noop!(pay(1, 12), crate::Error::<Test>::LifetimeTooLong);
        assert_ok!(pay(1, 1));
        assert_ok!(pay(1, 11));
        assert_ne!(
            Purchases::order_ref(&1, &2, 10, 1, [1; 32], [3; 32].into()),
            Purchases::order_ref(&1, &2, 10, 11, [1; 32], [3; 32].into())
        );
        assert_noop!(
            Purchases::purchase(RuntimeOrigin::signed(1), 1, 10, 5, [1; 32], [3; 32].into()),
            crate::Error::<Test>::SelfPurchase
        );
        assert_noop!(
            Purchases::purchase(RuntimeOrigin::signed(1), 2, 0, 5, [1; 32], [3; 32].into()),
            crate::Error::<Test>::ZeroAmount
        );
    });
}

#[test]
fn javascript_account32_fixture_matches_runtime_scale_and_hashing() {
    use sp_runtime::traits::Hash;
    let terms: [u8; 32] = [
        46, 194, 12, 251, 95, 248, 116, 249, 58, 127, 136, 251, 1, 208, 74, 85, 27, 239, 163, 37,
        150, 219, 100, 1, 41, 210, 67, 182, 84, 242, 9, 61,
    ];
    let reference = sp_runtime::traits::BlakeTwo256::hash_of(&(
        *b"WIKA_PURCHASE_V1",
        [1u8; 32],
        [2u8; 32],
        [3u8; 32],
        1_000_000_000_000u128,
        100u32,
        [4u8; 32],
        terms,
    ));
    assert_eq!(
        format!("{:?}", reference),
        "0x029623003eea5820254d7e2bd4d25a65f1951c1d39b1d23923e4eeb0afd9ede2"
    );
}

fn authorize() -> sp_runtime::testing::H256 {
    assert_ok!(Purchases::authorize_subscription(RuntimeOrigin::signed(1), 2, 10, [7;32].into(), 100, 10, 4, 3));
    crate::WalletMandates::<Test>::get(1)[0]
}
#[test]
fn recurring_is_fixed_price_merchant_only_and_once_per_cycle() {
    run(|| {
        let id = authorize();
        assert_noop!(Purchases::charge_subscription(RuntimeOrigin::signed(3), id, 0), crate::Error::<Test>::NotMerchant);
        assert_noop!(Purchases::charge_subscription(RuntimeOrigin::signed(2), id, 1), crate::Error::<Test>::NotDue);
        assert_ok!(Purchases::charge_subscription(RuntimeOrigin::signed(2), id, 0));
        assert_eq!(Balances::free_balance(1),90);
        assert_noop!(Purchases::charge_subscription(RuntimeOrigin::signed(2), id, 0), crate::Error::<Test>::CycleAlreadyPaid);
        NOW.with(|n|n.set(110));
        assert_ok!(Purchases::charge_subscription(RuntimeOrigin::signed(2), id, 1));
        NOW.with(|n|n.set(120));
        assert_ok!(Purchases::charge_subscription(RuntimeOrigin::signed(2), id, 2));
        assert_eq!(Balances::free_balance(1),70);
        assert!(crate::Mandates::<Test>::get(id).is_none());
        assert!(crate::WalletMandates::<Test>::get(1).is_empty());
        assert_noop!(Purchases::charge_subscription(RuntimeOrigin::signed(2), id, 2), crate::Error::<Test>::UnknownMandate);
    });
}
#[test]
fn cancellation_is_owner_only_and_preserves_completed_payment() {
    run(|| {
        let id = authorize();
        assert_noop!(Purchases::cancel_subscription(RuntimeOrigin::signed(2), id), crate::Error::<Test>::NotPayer);
        assert_ok!(Purchases::charge_subscription(RuntimeOrigin::signed(2), id, 0));
        assert_ok!(Purchases::cancel_subscription(RuntimeOrigin::signed(1), id));
        assert_eq!(Balances::free_balance(2),10);
        NOW.with(|n|n.set(110));
        assert_noop!(Purchases::charge_subscription(RuntimeOrigin::signed(2), id, 1), crate::Error::<Test>::UnknownMandate);
        let second=authorize_at(110);
        assert_ne!(second,id); // cancelled mandates cannot be resurrected or replayed
    });
}
fn authorize_at(first:u64)->sp_runtime::testing::H256 {
    assert_ok!(Purchases::authorize_subscription(RuntimeOrigin::signed(1),2,10,[7;32].into(),first,10,4,3));
    *crate::WalletMandates::<Test>::get(1).last().unwrap()
}
#[test]
fn missed_cycles_are_skipped_never_charged_in_arrears() {
    run(|| {
        let id=authorize();
        NOW.with(|n|n.set(104));
        assert_noop!(Purchases::charge_subscription(RuntimeOrigin::signed(2),id,0),crate::Error::<Test>::RetryWindowClosed);
        NOW.with(|n|n.set(120));
        assert_noop!(Purchases::charge_subscription(RuntimeOrigin::signed(2),id,1),crate::Error::<Test>::RetryWindowClosed);
        assert_ok!(Purchases::charge_subscription(RuntimeOrigin::signed(2),id,2));
        assert_eq!(Balances::free_balance(1),90);
    });
}
#[test]
fn insufficient_funds_does_not_consume_cycle_and_retry_is_bounded() {
    run(|| {
        let id=authorize();
        Balances::set_balance(&1,5);
        assert!(Purchases::charge_subscription(RuntimeOrigin::signed(2),id,0).is_err());
        assert_eq!(crate::Mandates::<Test>::get(id).unwrap().next_cycle,0);
        Balances::set_balance(&1,100);
        NOW.with(|n|n.set(103));
        assert_ok!(Purchases::charge_subscription(RuntimeOrigin::signed(2),id,0));
        System::assert_last_event(crate::Event::SubscriptionPaid { mandate_id:id,payer:1,merchant:2,cycle:0,amount:10,terms_hash:[7;32].into(),paid_at:103,access_until:110 }.into());
    });
}
#[test]
fn schedule_and_capacity_are_bounded_and_cancellation_frees_slot() {
    run(|| {
        for (first,interval,window,max) in [(99,10,4,3),(100,9,4,3),(100,10,0,3),(100,10,11,3),(100,10,4,0),(100,10,4,1201)] {
            assert_noop!(Purchases::authorize_subscription(RuntimeOrigin::signed(1),2,10,[7;32].into(),first,interval,window,max),crate::Error::<Test>::InvalidSchedule);
        }
        let a=authorize(); let b=authorize_at(100);
        assert_noop!(Purchases::authorize_subscription(RuntimeOrigin::signed(1),2,10,[7;32].into(),100,10,4,3),crate::Error::<Test>::MandateCapacity);
        assert_ok!(Purchases::cancel_subscription(RuntimeOrigin::signed(1),a));
        let c=authorize_at(100); assert_ne!(b,c);assert_ne!(a,c);
    });
}
