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
impl crate::Config for Test {
    type Currency = Balances;
    type MaxOrderLifetime = ConstU32<10>;
    type MaxPurchasesPerExpiry = ConstU32<2>;
}
fn run(f: impl FnOnce()) {
    let mut ext = frame_support::__private::TestExternalities::default();
    ext.execute_with(|| {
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
