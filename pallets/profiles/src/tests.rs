use crate as pallet_profiles;
use crate::{Profiles, Profile, Error, Location};
use frame_support::{assert_noop, assert_ok, construct_runtime, derive_impl};
construct_runtime!(pub enum Test { System: frame_system, Identity: pallet_profiles });
#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test { type Block = frame_system::mocking::MockBlock<Self>; }
impl crate::Config for Test {}
fn url() -> Location { b"https://example.org/profile.json".to_vec().try_into().unwrap() }
#[test] fn wallet_scoping_updates_removal_and_stale_writes() {
 frame_support::__private::TestExternalities::default().execute_with(|| {
  assert_ok!(Identity::set_profile(RuntimeOrigin::signed(1), 0, [1;32].into(), url()));
  assert_noop!(Identity::set_profile(RuntimeOrigin::signed(1), 0, [2;32].into(), url()), Error::<Test>::StaleRevision);
  assert_ok!(Identity::set_profile(RuntimeOrigin::signed(2), 0, [2;32].into(), url()));
  assert_eq!(Profiles::<Test>::get(1).unwrap().content.unwrap().0, [1;32].into());
  assert_ok!(Identity::remove_profile(RuntimeOrigin::signed(1), 1));
  assert!(Profiles::<Test>::get(1).unwrap().content.is_none());
  assert_noop!(Identity::set_profile(RuntimeOrigin::signed(1), 1, [3;32].into(), url()), Error::<Test>::StaleRevision);
  assert_ok!(Identity::set_profile(RuntimeOrigin::signed(1), 2, [3;32].into(), url()));
  assert_eq!(Profiles::<Test>::get(1).unwrap().revision, 3);
 });
}
#[test] fn bounds_origin_and_revision_exhaustion() {
 frame_support::__private::TestExternalities::default().execute_with(|| {
  assert_noop!(Identity::set_profile(RuntimeOrigin::none(), 0, [1;32].into(), url()), frame_support::pallet_prelude::DispatchError::BadOrigin);
  assert_noop!(Identity::set_profile(RuntimeOrigin::signed(1), 0, [0;32].into(), url()), Error::<Test>::EmptyHash);
  for value in ["http://example.org/p", "https://", "https://example.org/ with space", "https://example.org/\\bad"] {
   assert_noop!(Identity::set_profile(RuntimeOrigin::signed(1), 0, [1;32].into(), value.as_bytes().to_vec().try_into().unwrap()), Error::<Test>::InvalidLocation);
  }
  Profiles::<Test>::insert(1, Profile { revision: u32::MAX, content: None });
  assert_noop!(Identity::set_profile(RuntimeOrigin::signed(1), u32::MAX, [1;32].into(), url()), Error::<Test>::RevisionExhausted);
 });
}
