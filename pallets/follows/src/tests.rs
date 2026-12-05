use crate as pallet_follows;
use crate::{Following,Followers,FollowingCount,FollowerCount,Error};
use frame_support::{assert_noop,assert_ok,construct_runtime,derive_impl};
construct_runtime!(pub enum Test { System: frame_system, Social: pallet_follows });
#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test { type Block=frame_system::mocking::MockBlock<Self>; }
impl crate::Config for Test {}
#[test] fn directed_edges_counts_and_removal() {
 frame_support::__private::TestExternalities::default().execute_with(|| {
  assert_ok!(Social::follow(RuntimeOrigin::signed(1),2));
  assert_ok!(Social::follow(RuntimeOrigin::signed(3),2));
  assert_ok!(Social::follow(RuntimeOrigin::signed(2),1));
  assert!(Following::<Test>::contains_key(1,2)); assert!(Followers::<Test>::contains_key(2,1));
  assert_eq!(FollowerCount::<Test>::get(2),2); assert_eq!(FollowingCount::<Test>::get(1),1);
  assert_noop!(Social::follow(RuntimeOrigin::signed(1),2),Error::<Test>::AlreadyFollowing);
  assert_ok!(Social::unfollow(RuntimeOrigin::signed(1),2));
  assert!(!Following::<Test>::contains_key(1,2)); assert!(!Followers::<Test>::contains_key(2,1));
  assert_eq!(FollowerCount::<Test>::get(2),1); assert_eq!(FollowingCount::<Test>::get(1),0);
  assert_noop!(Social::unfollow(RuntimeOrigin::signed(1),2),Error::<Test>::NotFollowing);
  assert_ok!(Social::follow(RuntimeOrigin::signed(1),2));
 });
}
#[test] fn origins_self_follow_overflow_and_atomicity() {
 frame_support::__private::TestExternalities::default().execute_with(|| {
  assert_noop!(Social::follow(RuntimeOrigin::none(),2),frame_support::pallet_prelude::DispatchError::BadOrigin);
  assert_noop!(Social::unfollow(RuntimeOrigin::none(),2),frame_support::pallet_prelude::DispatchError::BadOrigin);
  assert_noop!(Social::follow(RuntimeOrigin::signed(1),1),Error::<Test>::SelfFollow);
  FollowerCount::<Test>::insert(2,u32::MAX);
  assert_noop!(Social::follow(RuntimeOrigin::signed(1),2),Error::<Test>::CountExhausted);
  assert!(!Following::<Test>::contains_key(1,2)); assert_eq!(FollowingCount::<Test>::get(1),0);
 });
}
