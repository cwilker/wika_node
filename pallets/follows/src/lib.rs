#![cfg_attr(not(feature = "std"), no_std)]
pub use pallet::*;
#[cfg(test)] mod tests;
#[frame_support::pallet]
pub mod pallet {
 use frame_support::{pallet_prelude::*, weights::Weight, transactional};
 use frame_system::pallet_prelude::*;
 #[pallet::config] pub trait Config: frame_system::Config {}
 #[pallet::pallet] pub struct Pallet<T>(_);
 /// Public directed edges and reverse edges allow bounded prefix pagination.
 #[pallet::storage] pub type Following<T: Config> = StorageDoubleMap<_, Blake2_128Concat, T::AccountId, Blake2_128Concat, T::AccountId, (), OptionQuery>;
 #[pallet::storage] pub type Followers<T: Config> = StorageDoubleMap<_, Blake2_128Concat, T::AccountId, Blake2_128Concat, T::AccountId, (), OptionQuery>;
 #[pallet::storage] pub type FollowingCount<T: Config> = StorageMap<_, Blake2_128Concat, T::AccountId, u32, ValueQuery>;
 #[pallet::storage] pub type FollowerCount<T: Config> = StorageMap<_, Blake2_128Concat, T::AccountId, u32, ValueQuery>;
 #[pallet::event] #[pallet::generate_deposit(pub(super) fn deposit_event)]
 pub enum Event<T: Config> { Followed { follower: T::AccountId, target: T::AccountId }, Unfollowed { follower: T::AccountId, target: T::AccountId } }
 #[pallet::error] pub enum Error<T> { SelfFollow, AlreadyFollowing, NotFollowing, CountExhausted }
 #[pallet::call] impl<T: Config> Pallet<T> {
  // Conservative pilot weights; production benchmarking required.
  #[pallet::call_index(0)]
  #[pallet::weight(Weight::from_parts(100_000_000, 16_000).saturating_add(T::DbWeight::get().reads_writes(3,4)))]
  #[transactional]
  pub fn follow(origin: OriginFor<T>, target: T::AccountId) -> DispatchResult {
   let follower=ensure_signed(origin)?;
   ensure!(follower!=target, Error::<T>::SelfFollow);
   ensure!(!Following::<T>::contains_key(&follower,&target), Error::<T>::AlreadyFollowing);
   let outgoing=FollowingCount::<T>::get(&follower).checked_add(1).ok_or(Error::<T>::CountExhausted)?;
   let incoming=FollowerCount::<T>::get(&target).checked_add(1).ok_or(Error::<T>::CountExhausted)?;
   Following::<T>::insert(&follower,&target,()); Followers::<T>::insert(&target,&follower,());
   FollowingCount::<T>::insert(&follower,outgoing); FollowerCount::<T>::insert(&target,incoming);
   Self::deposit_event(Event::Followed{follower,target}); Ok(())
  }
  #[pallet::call_index(1)]
  #[pallet::weight(Weight::from_parts(100_000_000, 16_000).saturating_add(T::DbWeight::get().reads_writes(3,4)))]
  #[transactional]
  pub fn unfollow(origin: OriginFor<T>, target: T::AccountId) -> DispatchResult {
   let follower=ensure_signed(origin)?;
   ensure!(Following::<T>::contains_key(&follower,&target), Error::<T>::NotFollowing);
   let outgoing=FollowingCount::<T>::get(&follower).checked_sub(1).ok_or(Error::<T>::CountExhausted)?;
   let incoming=FollowerCount::<T>::get(&target).checked_sub(1).ok_or(Error::<T>::CountExhausted)?;
   Following::<T>::remove(&follower,&target); Followers::<T>::remove(&target,&follower);
   if outgoing==0 { FollowingCount::<T>::remove(&follower); } else { FollowingCount::<T>::insert(&follower,outgoing); }
   if incoming==0 { FollowerCount::<T>::remove(&target); } else { FollowerCount::<T>::insert(&target,incoming); }
   Self::deposit_event(Event::Unfollowed{follower,target}); Ok(())
  }
 }
}
