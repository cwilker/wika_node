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
        traits::UnixTime,
    };
    use frame_system::pallet_prelude::*;
    use sp_runtime::traits::{CheckedAdd, Hash, One, Zero};
    pub type BalanceOf<T> =
        <<T as Config>::Currency as Inspect<<T as frame_system::Config>::AccountId>>::Balance;
    /// Immutable principal and cadence. Times are Unix seconds, not block estimates.
    #[derive(Encode, Decode, DecodeWithMemTracking, Clone, PartialEq, Eq, Debug, TypeInfo, MaxEncodedLen)]
    #[scale_info(skip_type_params(T))]
    pub struct Mandate<T: Config> {
        pub payer: T::AccountId,
        pub merchant: T::AccountId,
        pub amount: BalanceOf<T>,
        pub terms_hash: T::Hash,
        pub first_due: u64,
        pub interval: u32,
        pub retry_window: u32,
        pub max_payments: u32,
        pub next_cycle: u32,
    }
    #[pallet::config]
    pub trait Config: frame_system::Config {
        type Currency: Mutate<Self::AccountId>;
        type Time: UnixTime;
        #[pallet::constant]
        type MinBillingInterval: Get<u32>;
        #[pallet::constant]
        type MaxMandates: Get<u32>;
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
    #[pallet::storage]
    pub type Mandates<T: Config> = StorageMap<_, Blake2_128Concat, T::Hash, Mandate<T>, OptionQuery>;
    #[pallet::storage]
    pub type MandateNonce<T: Config> = StorageMap<_, Blake2_128Concat, T::AccountId, u64, ValueQuery>;
    #[pallet::storage]
    pub type WalletMandates<T: Config> = StorageMap<_, Blake2_128Concat, T::AccountId, BoundedVec<T::Hash, T::MaxMandates>, ValueQuery>;
    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        MandateAuthorized { mandate_id: T::Hash, payer: T::AccountId, merchant: T::AccountId },
        MandateCancelled { mandate_id: T::Hash, payer: T::AccountId },
        SubscriptionPaid { mandate_id: T::Hash, payer: T::AccountId, merchant: T::AccountId, cycle: u32, amount: BalanceOf<T>, terms_hash: T::Hash, paid_at: u64, access_until: u64 },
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
        InvalidSchedule,
        MandateCapacity,
        UnknownMandate,
        NotPayer,
        NotMerchant,
        NotDue,
        RetryWindowClosed,
        CycleAlreadyPaid,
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
        /// A separate, explicit approval. Never implied by a purchase or login signature.
        #[pallet::call_index(1)]
        #[pallet::weight(Weight::from_parts(250_000_000, 40_000).saturating_add(T::DbWeight::get().reads_writes(4, 3)))]
        #[transactional]
        pub fn authorize_subscription(origin: OriginFor<T>, merchant: T::AccountId, amount: BalanceOf<T>, terms_hash: T::Hash, first_due: u64, interval: u32, retry_window: u32, max_payments: u32) -> DispatchResult {
            let payer = ensure_signed(origin)?;
            ensure!(!amount.is_zero(), Error::<T>::ZeroAmount);
            ensure!(payer != merchant, Error::<T>::SelfPurchase);
            let now = T::Time::now().as_secs();
            ensure!(interval >= T::MinBillingInterval::get() && interval <= 31_536_000 && retry_window > 0 && retry_window <= interval && retry_window <= 604_800 && max_payments > 0 && max_payments <= 1200 && first_due >= now && first_due <= now.saturating_add(31_536_000), Error::<T>::InvalidSchedule);
            first_due.checked_add(u64::from(interval).checked_mul(u64::from(max_payments)).ok_or(Error::<T>::Overflow)?).ok_or(Error::<T>::Overflow)?;
            let nonce = MandateNonce::<T>::get(&payer);
            let next = nonce.checked_add(1).ok_or(Error::<T>::Overflow)?;
            let id = T::Hashing::hash_of(&(*b"WIKA_SUBSCRIPTION_V1", frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::zero()), &payer, nonce));
            WalletMandates::<T>::try_mutate(&payer, |ids| ids.try_push(id).map_err(|_| Error::<T>::MandateCapacity))?;
            Mandates::<T>::insert(id, Mandate::<T> { payer: payer.clone(), merchant: merchant.clone(), amount, terms_hash, first_due, interval, retry_window, max_payments, next_cycle: 0 });
            MandateNonce::<T>::insert(&payer, next);
            Self::deposit_event(Event::MandateAuthorized { mandate_id: id, payer, merchant });
            Ok(())
        }
        /// Merchant signs and pays the network fee. No payer key is held by the worker.
        #[pallet::call_index(2)]
        #[pallet::weight(Weight::from_parts(250_000_000, 40_000).saturating_add(T::DbWeight::get().reads_writes(5, 4)))]
        #[transactional]
        pub fn charge_subscription(origin: OriginFor<T>, mandate_id: T::Hash, cycle: u32) -> DispatchResult {
            let merchant = ensure_signed(origin)?;
            let mut mandate = Mandates::<T>::get(mandate_id).ok_or(Error::<T>::UnknownMandate)?;
            ensure!(merchant == mandate.merchant, Error::<T>::NotMerchant);
            ensure!(cycle >= mandate.next_cycle, Error::<T>::CycleAlreadyPaid);
            ensure!(cycle < mandate.max_payments, Error::<T>::Expired);
            let now = T::Time::now().as_secs();
            let due = mandate.first_due.checked_add(u64::from(cycle) * u64::from(mandate.interval)).ok_or(Error::<T>::Overflow)?;
            ensure!(now >= due, Error::<T>::NotDue);
            // Exact current cycle only. Missed cycles cannot become arrears or burst charges.
            ensure!(now < due + u64::from(mandate.retry_window), Error::<T>::RetryWindowClosed);
            T::Currency::transfer(&mandate.payer, &merchant, mandate.amount, Preservation::Preserve)?;
            mandate.next_cycle = cycle + 1;
            let access_until = due + u64::from(mandate.interval);
            Self::deposit_event(Event::SubscriptionPaid { mandate_id, payer: mandate.payer.clone(), merchant, cycle, amount: mandate.amount, terms_hash: mandate.terms_hash, paid_at: now, access_until });
            if mandate.next_cycle == mandate.max_payments {
                Mandates::<T>::remove(mandate_id);
                WalletMandates::<T>::mutate(&mandate.payer, |ids| ids.retain(|id| *id != mandate_id));
            } else { Mandates::<T>::insert(mandate_id, mandate); }
            Ok(())
        }
        /// Direct owner revocation works even when the merchant or Discovery is offline.
        #[pallet::call_index(3)]
        #[pallet::weight(Weight::from_parts(150_000_000, 40_000).saturating_add(T::DbWeight::get().reads_writes(2, 2)))]
        #[transactional]
        pub fn cancel_subscription(origin: OriginFor<T>, mandate_id: T::Hash) -> DispatchResult {
            let payer = ensure_signed(origin)?;
            let mandate = Mandates::<T>::get(mandate_id).ok_or(Error::<T>::UnknownMandate)?;
            ensure!(payer == mandate.payer, Error::<T>::NotPayer);
            Mandates::<T>::remove(mandate_id);
            WalletMandates::<T>::mutate(&payer, |ids| ids.retain(|id| *id != mandate_id));
            Self::deposit_event(Event::MandateCancelled { mandate_id, payer });
            Ok(())
        }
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
