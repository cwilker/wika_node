use crate::{mock::*, *};
use crate::mock::Owners;
use frame_support::{assert_noop, assert_ok};

fn activate(period: u64) -> UrlOf<Test> {
    let page: UrlOf<Test> = b"https://example.com/tags".to_vec().try_into().unwrap();
    CurrentPeriod::<Test>::insert(&page, period);
    crate::Owners::<Test>::insert(&page, account("Alice"));
    Periods::<Test>::insert(&page, period, OwnershipPeriod::<Test> {
        owner: account("Alice"), started_at: 0, started_block: 1, started_event_index: 0,
        ended_at: None, ended_block: None, ended_event_index: None, balance: 0,
        proof: Default::default(), verified_at: None,
    });
    page
}

#[test]
fn owner_tags_are_bounded_canonical_and_guarded_by_period_and_revision() {
    new_test_ext().ext.execute_with(|| {
        let page = activate(1);
        let tags: frame_support::BoundedVec<u8, frame_support::traits::ConstU32<3>> = vec![3, 1, 2].try_into().unwrap();
        assert_noop!(Owners::set_page_tags(RuntimeOrigin::signed(account("Bob")), page.to_vec(), 1, 0, tags.clone(), 0), Error::<Test>::NotPeriodOwner);
        assert_ok!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 1, 0, tags, 2));
        let record = PageTags::<Test>::get(&page).unwrap();
        assert_eq!(record.topics.to_vec(), vec![1, 2, 3]);
        assert_eq!(record.revision, 1);
        assert_noop!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 1, 0, Default::default(), 0), Error::<Test>::StalePageTags);
        for (tags, label) in [(vec![1, 1], 0), (vec![7], 0), (vec![], 3)] {
            assert_noop!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 1, 1, tags.try_into().unwrap(), label), Error::<Test>::InvalidPageTags);
        }
        assert_noop!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 1, 1, vec![1, 2, 3].try_into().unwrap(), 2), Error::<Test>::PageTagsUnchanged);
        assert_ok!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 1, 1, Default::default(), 0));
        assert!(PageTags::<Test>::get(&page).unwrap().topics.is_empty());
        activate(2);
        assert_noop!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 1, 2, Default::default(), 0), Error::<Test>::StalePageTags);
        assert_ok!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 2, 0, vec![6].try_into().unwrap(), 1));
        assert_eq!(PageTags::<Test>::get(&page).unwrap().revision, 1);
    });
}

#[test]
fn empty_defaults_closed_periods_and_revision_overflow_do_not_mutate_tags() {
    new_test_ext().ext.execute_with(|| {
        let page = activate(1);
        assert_noop!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 1, 0, Default::default(), 0), Error::<Test>::PageTagsUnchanged);
        PageTags::<Test>::insert(&page, PageTagRecord { period: 1, revision: u64::MAX, topics: vec![1].try_into().unwrap(), content_label: 0 });
        assert_noop!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 1, u64::MAX, vec![2].try_into().unwrap(), 0), Error::<Test>::ArithmeticOverflow);
        Periods::<Test>::mutate(&page, 1, |value| value.as_mut().unwrap().ended_at = Some(1));
        assert_noop!(Owners::set_page_tags(RuntimeOrigin::signed(account("Alice")), page.to_vec(), 1, u64::MAX, vec![2].try_into().unwrap(), 0), Error::<Test>::NotPeriodOwner);
    });
}
