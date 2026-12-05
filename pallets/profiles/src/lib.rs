#![cfg_attr(not(feature = "std"), no_std)]
pub use pallet::*;
#[cfg(test)] mod tests;
#[frame_support::pallet]
pub mod pallet {
    use frame_support::{pallet_prelude::*, weights::Weight};
    use frame_system::pallet_prelude::*;
    pub type Location = BoundedVec<u8, ConstU32<512>>;
    #[derive(Clone, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo)]
    pub struct Profile<Hash> { pub revision: u32, pub content: Option<(Hash, Location)> }
    #[pallet::config]
    pub trait Config: frame_system::Config {}
    #[pallet::pallet] pub struct Pallet<T>(_);
    /// Tombstones retain the revision so stale updates cannot recreate removed profiles.
    #[pallet::storage]
    pub type Profiles<T: Config> = StorageMap<_, Blake2_128Concat, T::AccountId, Profile<T::Hash>>;
    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        Updated { account: T::AccountId, revision: u32, body_hash: T::Hash, location: Location },
        Removed { account: T::AccountId, revision: u32 },
    }
    #[pallet::error]
    pub enum Error<T> { StaleRevision, RevisionExhausted, InvalidLocation, EmptyHash, NoProfile }
    #[pallet::call]
    impl<T: Config> Pallet<T> {
        // Conservative pilot weights; benchmark before production runtime release.
        #[pallet::call_index(0)]
        #[pallet::weight(Weight::from_parts(100_000_000, 8_000).saturating_add(T::DbWeight::get().reads_writes(1, 1)))]
        pub fn set_profile(origin: OriginFor<T>, expected_revision: u32, body_hash: T::Hash, location: Location) -> DispatchResult {
            let account = ensure_signed(origin)?;
            ensure!(location.starts_with(b"https://") && location.len() > 8 && location.iter().all(|c| (33..=126).contains(c)) && !location.contains(&b'\\'), Error::<T>::InvalidLocation);
            ensure!(body_hash != T::Hash::default(), Error::<T>::EmptyHash);
            let revision = Self::next_revision(&account, expected_revision)?;
            Profiles::<T>::insert(&account, Profile { revision, content: Some((body_hash, location.clone())) });
            Self::deposit_event(Event::Updated { account, revision, body_hash, location });
            Ok(())
        }
        #[pallet::call_index(1)]
        #[pallet::weight(Weight::from_parts(75_000_000, 8_000).saturating_add(T::DbWeight::get().reads_writes(1, 1)))]
        pub fn remove_profile(origin: OriginFor<T>, expected_revision: u32) -> DispatchResult {
            let account = ensure_signed(origin)?;
            ensure!(Profiles::<T>::get(&account).and_then(|p| p.content).is_some(), Error::<T>::NoProfile);
            let revision = Self::next_revision(&account, expected_revision)?;
            Profiles::<T>::insert(&account, Profile::<T::Hash> { revision, content: None });
            Self::deposit_event(Event::Removed { account, revision });
            Ok(())
        }
    }
    impl<T: Config> Pallet<T> {
        fn next_revision(account: &T::AccountId, expected: u32) -> Result<u32, DispatchError> {
            let current = Profiles::<T>::get(account).map_or(0, |p| p.revision);
            ensure!(current == expected, Error::<T>::StaleRevision);
            current.checked_add(1).ok_or(Error::<T>::RevisionExhausted.into())
        }
    }
}
