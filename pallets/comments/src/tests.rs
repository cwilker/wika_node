use crate as pallet_comments;
use crate::{Comments, Error, LastCommentId, PageOf, Revisions};
use frame_support::{assert_noop, assert_ok, construct_runtime, derive_impl, traits::ConstU32};
use frame_system::mocking::MockBlock;

construct_runtime!(
    pub enum Test {
        System: frame_system,
        Balances: pallet_balances,
        Discussion: pallet_comments,
    }
);

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
    type Block = MockBlock<Self>;
    type AccountData = pallet_balances::AccountData<u64>;
}

#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
    type AccountStore = System;
}

const FREE: (u64, u64) = (0, 9);

impl crate::Config for Test {
    type Currency = Balances;
    type MaxPageLength = ConstU32<512>;
}

fn page(url: &str) -> PageOf<Test> {
    url.as_bytes().to_vec().try_into().unwrap()
}

fn externalities() -> frame_support::__private::TestExternalities {
    let mut ext = frame_support::__private::TestExternalities::default();
    ext.execute_with(|| {
        assert_ok!(Discussion::set_publishing_terms(
            RuntimeOrigin::root(),
            Some(FREE)
        ));
    });
    ext
}

#[test]
fn replies_are_canonical_and_cannot_cross_pages() {
    externalities().execute_with(|| {
        let hash = [1; 32].into();
        let author = RuntimeOrigin::signed(1);
        assert_ok!(Discussion::publish(
            author.clone(),
            page("https://example.org/#part"),
            None,
            hash,
            FREE
        ));
        assert_noop!(
            Discussion::publish(
                author.clone(),
                page("https://other.org/"),
                Some(1),
                hash,
                FREE
            ),
            Error::<Test>::WrongPage
        );
        assert_noop!(
            Discussion::publish(
                author.clone(),
                page("https://example.org/"),
                Some(99),
                hash,
                FREE
            ),
            Error::<Test>::UnknownComment
        );
        assert_noop!(
            Discussion::publish(
                author.clone(),
                page("javascript:alert(1)"),
                None,
                hash,
                FREE
            ),
            Error::<Test>::InvalidPage
        );
        assert_noop!(
            Discussion::publish(
                RuntimeOrigin::none(),
                page("https://example.org/"),
                None,
                hash,
                FREE
            ),
            frame_support::pallet_prelude::DispatchError::BadOrigin
        );

        for parent in 1..=32 {
            assert_ok!(Discussion::publish(
                author.clone(),
                page("https://example.org/"),
                Some(parent),
                hash,
                FREE
            ));
        }
        assert_eq!(LastCommentId::<Test>::get(), 33);
        assert_eq!(Comments::<Test>::get(33).unwrap().parent, Some(32));
    });
}

#[test]
fn authorship_revisions_and_tombstones_preserve_replies() {
    externalities().execute_with(|| {
        let first = [1; 32].into();
        let second = [2; 32].into();
        let author = RuntimeOrigin::signed(1);
        let reader = RuntimeOrigin::signed(2);
        let url = page("https://example.org/");

        assert_ok!(Discussion::publish(
            author.clone(),
            url.clone(),
            None,
            first,
            FREE
        ));
        assert_ok!(Discussion::publish(
            reader.clone(),
            url.clone(),
            Some(1),
            first,
            FREE
        ));
        assert_noop!(
            Discussion::edit(reader.clone(), 1, 1, second, FREE),
            Error::<Test>::NotAuthor
        );
        assert_ok!(Discussion::edit(author.clone(), 1, 1, second, FREE));
        assert_noop!(
            Discussion::delete(author.clone(), 1, 1),
            Error::<Test>::StaleRevision
        );
        assert_noop!(
            Discussion::delete(reader.clone(), 1, 2),
            Error::<Test>::NotAuthor
        );
        assert_ok!(Discussion::delete(author.clone(), 1, 2));
        assert_noop!(
            Discussion::edit(author, 1, 2, first, FREE),
            Error::<Test>::CommentDeleted
        );
        assert_noop!(
            Discussion::publish(reader.clone(), url.clone(), Some(1), first, FREE),
            Error::<Test>::CommentDeleted
        );
        assert_ok!(Discussion::publish(reader, url, Some(2), second, FREE));

        let original = Comments::<Test>::get(1).unwrap();
        assert!(original.deleted);
        assert_eq!(original.author, 1);
        assert_eq!(original.revision, 2);
        assert_eq!(Revisions::<Test>::get(1, 1), Some(first));
        assert_eq!(Revisions::<Test>::get(1, 2), Some(second));
        assert_eq!(Comments::<Test>::get(2).unwrap().parent, Some(1));
        assert_eq!(Comments::<Test>::get(3).unwrap().parent, Some(2));
    });
}

#[test]
fn publishing_charges_only_for_accepted_terms_and_keeps_deletion_available() {
    use frame_support::traits::tokens::fungible::Mutate;

    externalities().execute_with(|| {
        let author = RuntimeOrigin::signed(1);
        let root = RuntimeOrigin::root();
        let terms = (5, 9);
        let url = page("https://example.org/");
        let body = [1; 32].into();
        assert_ok!(Balances::mint_into(&1, 30));
        assert_ok!(Discussion::set_publishing_terms(root.clone(), Some(terms)));
        assert_noop!(
            Discussion::publish(author.clone(), url.clone(), None, body, FREE),
            Error::<Test>::TermsChanged
        );
        assert_eq!(Balances::free_balance(1), 30);
        assert_eq!(Balances::free_balance(9), 0);
        assert_ok!(Discussion::publish(
            author.clone(),
            url.clone(),
            None,
            body,
            terms
        ));
        assert_ok!(Discussion::edit(author.clone(), 1, 1, body, terms));
        assert_eq!(Balances::free_balance(1), 20);
        assert_eq!(Balances::free_balance(9), 10);
        assert_ok!(Discussion::set_publishing_terms(root, None));
        assert_noop!(
            Discussion::publish(author.clone(), url, None, body, terms),
            Error::<Test>::PublishingDisabled
        );
        assert_ok!(Discussion::delete(author, 1, 2));
        assert_eq!(Balances::free_balance(9), 10);
    });
}
