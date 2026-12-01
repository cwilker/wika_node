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
        transactional,
    };
    use frame_system::pallet_prelude::*;
    use sp_runtime::traits::{CheckedAdd, Hash, One, Zero};
    pub type BalanceOf<T> =
        <<T as Config>::Currency as Inspect<<T as frame_system::Config>::AccountId>>::Balance;
    #[pallet::config]
    pub trait Config: frame_system::Config {
        type Currency: Mutate<Self::AccountId>;
        #[pallet::constant]
        type MaxOrderLifetime: Get<u32>;
        #[pallet::constant]
        type MaxPurchasesPerExpiry: Get<u32>;
    }
    #[pallet::pallet]
    pub struct Pallet<T>(_);
    #[pallet::storage]
    pub type Consumed<T: Config> = StorageMap<_, Blake2_128Concat, T::Hash, (), OptionQuery>;
    #[pallet::storage]
    pub type Expiring<T: Config> = StorageMap<
        _,
        Twox64Concat,
        BlockNumberFor<T>,
        BoundedVec<T::Hash, T::MaxPurchasesPerExpiry>,
        ValueQuery,
    >;
    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        Purchased {
            version: u8,
            payer: T::AccountId,
            merchant: T::AccountId,
            order_ref: T::Hash,
            amount: BalanceOf<T>,
            terms_hash: T::Hash,
            expires_at: BlockNumberFor<T>,
        },
    }
    #[pallet::error]
    pub enum Error<T> {
        ZeroAmount,
        SelfPurchase,
        Expired,
        LifetimeTooLong,
        Overflow,
        AlreadyPurchased,
        ExpiryCapacity,
    }
    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_initialize(now: BlockNumberFor<T>) -> Weight {
            let entries = Expiring::<T>::take(now);
            for reference in &entries {
                Consumed::<T>::remove(reference);
            }
            // Conservative pilot weight; measured runtime benchmarks required before production.
            Weight::from_parts(10_000_000, 4_000)
                .saturating_add(T::DbWeight::get().reads_writes(1, 1 + entries.len() as u64))
                .saturating_add(
                    Weight::from_parts(5_000_000, 3_000).saturating_mul(entries.len() as u64),
                )
        }
    }
    impl<T: Config> Pallet<T> {
        pub fn order_ref(
            payer: &T::AccountId,
            merchant: &T::AccountId,
            amount: BalanceOf<T>,
            expires_at: BlockNumberFor<T>,
            salt: [u8; 32],
            terms_hash: T::Hash,
        ) -> T::Hash {
            T::Hashing::hash_of(&(
                *b"WIKA_PURCHASE_V1",
                frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::zero()),
                payer,
                merchant,
                amount,
                expires_at,
                salt,
                terms_hash,
            ))
        }
    }
    #[pallet::call]
    impl<T: Config> Pallet<T> {
        #[pallet::call_index(0)]
        #[pallet::weight(Weight::from_parts(250_000_000, 40_000).saturating_add(T::DbWeight::get().reads_writes(6, 5)))]
        #[transactional]
        pub fn purchase(
            origin: OriginFor<T>,
            merchant: T::AccountId,
            amount: BalanceOf<T>,
            expires_at: BlockNumberFor<T>,
            salt: [u8; 32],
            terms_hash: T::Hash,
        ) -> DispatchResult {
            let payer = ensure_signed(origin)?;
            ensure!(!amount.is_zero(), Error::<T>::ZeroAmount);
            ensure!(payer != merchant, Error::<T>::SelfPurchase);
            let now = frame_system::Pallet::<T>::block_number();
            ensure!(now <= expires_at, Error::<T>::Expired);
            let max = now
                .checked_add(&T::MaxOrderLifetime::get().into())
                .ok_or(Error::<T>::Overflow)?;
            ensure!(expires_at <= max, Error::<T>::LifetimeTooLong);
            let cleanup = expires_at
                .checked_add(&One::one())
                .ok_or(Error::<T>::Overflow)?;
            let reference =
                Self::order_ref(&payer, &merchant, amount, expires_at, salt, terms_hash);
            ensure!(
                !Consumed::<T>::contains_key(reference),
                Error::<T>::AlreadyPurchased
            );
            Expiring::<T>::try_mutate(cleanup, |bucket| {
                bucket
                    .try_push(reference)
                    .map_err(|_| Error::<T>::ExpiryCapacity)
            })?;
            T::Currency::transfer(&payer, &merchant, amount, Preservation::Preserve)?;
            Consumed::<T>::insert(reference, ());
            Self::deposit_event(Event::Purchased {
                version: 1,
                payer,
                merchant,
                order_ref: reference,
                amount,
                terms_hash,
                expires_at,
            });
            Ok(())
        }
    }
}
