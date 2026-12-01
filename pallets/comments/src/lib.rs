#![cfg_attr(not(feature = "std"), no_std)]

pub use pallet::*;

#[cfg(test)]
mod tests;

#[frame_support::pallet]
pub mod pallet {
    use frame_support::{
        pallet_prelude::*,
        traits::tokens::{
            fungible::{Inspect, Mutate},
            Preservation,
        },
        weights::Weight,
    };
    use frame_system::pallet_prelude::*;

    pub type CommentId = u64;
    pub type Revision = u32;
    pub type PageOf<T> = BoundedVec<u8, <T as Config>::MaxPageLength>;

    #[derive(Clone, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo)]
    #[scale_info(skip_type_params(T))]
    pub struct Comment<T: Config> {
        pub author: T::AccountId,
        pub page: PageOf<T>,
        pub parent: Option<CommentId>,
        pub revision: Revision,
        pub deleted: bool,
    }

    pub type BalanceOf<T> =
        <<T as Config>::Currency as Inspect<<T as frame_system::Config>::AccountId>>::Balance;
    pub type TermsOf<T> = (BalanceOf<T>, <T as frame_system::Config>::AccountId);

    #[pallet::config]
    pub trait Config: frame_system::Config {
        #[pallet::constant]
        type MaxPageLength: Get<u32>;
        type Currency: Mutate<Self::AccountId>;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    #[pallet::storage]
    pub type LastCommentId<T> = StorageValue<_, CommentId, ValueQuery>;

    #[pallet::storage]
    pub type Comments<T: Config> = StorageMap<_, Blake2_128Concat, CommentId, Comment<T>>;

    /// The body commitment is Blake2b-256 in the Wika runtime, over exact UTF-8 bytes.
    #[pallet::storage]
    pub type Revisions<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, CommentId, Blake2_128Concat, Revision, T::Hash>;

    #[pallet::storage]
    pub type PublishingTerms<T: Config> = StorageValue<_, TermsOf<T>>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        Published {
            id: CommentId,
            author: T::AccountId,
            page: PageOf<T>,
            parent: Option<CommentId>,
            body_hash: T::Hash,
        },
        Edited {
            id: CommentId,
            revision: Revision,
            body_hash: T::Hash,
        },
        Deleted {
            id: CommentId,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        InvalidPage,
        PageTooLong,
        UnknownComment,
        WrongPage,
        CommentDeleted,
        NotAuthor,
        StaleRevision,
        IdExhausted,
        RevisionExhausted,
        PublishingDisabled,
        TermsChanged,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        // Prototype weight. Benchmark with max-length pages before runtime integration.
        #[pallet::call_index(0)]
        #[pallet::weight(Weight::from_parts(250_000_000, 36_000).saturating_add(T::DbWeight::get().reads_writes(6, 5)))]
        pub fn publish(
            origin: OriginFor<T>,
            page: PageOf<T>,
            parent: Option<CommentId>,
            body_hash: T::Hash,
            expected_terms: TermsOf<T>,
        ) -> DispatchResult {
            let author = ensure_signed(origin)?;
            let page: PageOf<T> = wika_traits::page_identity::canonicalize(&page)
                .ok_or(Error::<T>::InvalidPage)?
                .try_into()
                .map_err(|_| Error::<T>::PageTooLong)?;
            if let Some(parent_id) = parent {
                let parent = Comments::<T>::get(parent_id).ok_or(Error::<T>::UnknownComment)?;
                ensure!(!parent.deleted, Error::<T>::CommentDeleted);
                ensure!(parent.page == page, Error::<T>::WrongPage);
            }

            let id = LastCommentId::<T>::get()
                .checked_add(1)
                .ok_or(Error::<T>::IdExhausted)?;
            Self::charge(&author, expected_terms)?;
            Comments::<T>::insert(
                id,
                Comment::<T> {
                    author: author.clone(),
                    page: page.clone(),
                    parent,
                    revision: 1,
                    deleted: false,
                },
            );
            Revisions::<T>::insert(id, 1, body_hash);
            LastCommentId::<T>::put(id);
            Self::deposit_event(Event::Published {
                id,
                author,
                page,
                parent,
                body_hash,
            });
            Ok(())
        }

        #[pallet::call_index(1)]
        #[pallet::weight(Weight::from_parts(175_000_000, 28_000).saturating_add(T::DbWeight::get().reads_writes(5, 4)))]
        pub fn edit(
            origin: OriginFor<T>,
            id: CommentId,
            expected_revision: Revision,
            body_hash: T::Hash,
            expected_terms: TermsOf<T>,
        ) -> DispatchResult {
            let author = ensure_signed(origin)?;
            let mut comment = Self::active_comment(id, &author, expected_revision)?;
            let revision = comment
                .revision
                .checked_add(1)
                .ok_or(Error::<T>::RevisionExhausted)?;
            Self::charge(&author, expected_terms)?;
            comment.revision = revision;
            Comments::<T>::insert(id, comment);
            Revisions::<T>::insert(id, revision, body_hash);
            Self::deposit_event(Event::Edited {
                id,
                revision,
                body_hash,
            });
            Ok(())
        }

        #[pallet::call_index(2)]
        #[pallet::weight(Weight::from_parts(75_000_000, 16_000).saturating_add(T::DbWeight::get().reads_writes(1, 1)))]
        pub fn delete(
            origin: OriginFor<T>,
            id: CommentId,
            expected_revision: Revision,
        ) -> DispatchResult {
            let author = ensure_signed(origin)?;
            let mut comment = Self::active_comment(id, &author, expected_revision)?;
            comment.deleted = true;
            Comments::<T>::insert(id, comment);
            Self::deposit_event(Event::Deleted { id });
            Ok(())
        }

        /// Configure or pause publishing. Existing comments can still be deleted.
        #[pallet::call_index(3)]
        #[pallet::weight(Weight::from_parts(35_000_000, 1_000).saturating_add(T::DbWeight::get().writes(1)))]
        pub fn set_publishing_terms(
            origin: OriginFor<T>,
            terms: Option<TermsOf<T>>,
        ) -> DispatchResult {
            ensure_root(origin)?;
            PublishingTerms::<T>::set(terms);
            Ok(())
        }
    }

    impl<T: Config> Pallet<T> {
        fn charge(author: &T::AccountId, expected: TermsOf<T>) -> DispatchResult {
            use sp_runtime::traits::Zero;
            let (fee, recipient) =
                PublishingTerms::<T>::get().ok_or(Error::<T>::PublishingDisabled)?;
            ensure!(
                expected == (fee, recipient.clone()),
                Error::<T>::TermsChanged
            );
            if !fee.is_zero() {
                T::Currency::transfer(author, &recipient, fee, Preservation::Preserve)?;
            }
            Ok(())
        }

        fn active_comment(
            id: CommentId,
            author: &T::AccountId,
            expected_revision: Revision,
        ) -> Result<Comment<T>, Error<T>> {
            let comment = Comments::<T>::get(id).ok_or(Error::<T>::UnknownComment)?;
            ensure!(comment.author == *author, Error::<T>::NotAuthor);
            ensure!(!comment.deleted, Error::<T>::CommentDeleted);
            ensure!(
                comment.revision == expected_revision,
                Error::<T>::StaleRevision
            );
            Ok(comment)
        }
    }
}
