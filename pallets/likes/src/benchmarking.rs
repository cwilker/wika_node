use crate::{
	economics::{Policy, Rules},
	referrals::Page,
	*,
};
use alloc::vec::Vec;
use codec::{Decode, Encode};
use frame_benchmarking::v2::*;
use frame_support::{
	traits::{
		fungible::{Inspect, Mutate},
		Get,
	},
	BoundedVec,
};
use frame_system::RawOrigin;
use sp_runtime::SaturatedConversion;
use wika_traits::{BenchmarkClock, BenchmarkOwnershipRegistry};

fn page(prefix: &[u8]) -> Page {
	let mut url = prefix.to_vec();
	url.resize(254, b'p');
	url.try_into().unwrap()
}

impl<T: Config> wika_traits::BenchmarkPageEconomics for Pallet<T> {
	fn policy_selection(page: &[u8]) -> wika_traits::PolicySelection {
		let treasury: T::AccountId = account("policy-treasury", 0, 0);
		EconomicsActive::<T>::put(true);
		EconomicRules::<T>::put(Rules {
			version: 1,
			owner_min: 0,
			owner_max: 9800,
			supporter_min: 100,
			supporter_max: 9800,
			referral_min: 100,
			referral_max: 9800,
			protocol_bps: 100,
			minimum_price: 100,
			treasury: treasury.clone(),
		});
		DefaultProfile::<T>::put(Policy {
			ruleset: 1,
			revision: 0,
			model: 1,
			owner_bps: 4500,
			supporter_bps: 4500,
			referral_bps: 900,
			protocol_bps: 100,
			rounds: 4,
			treasury,
			configurator: None,
			owner_period: None,
		});
		wika_traits::PolicySelection {
			owner_bps: 4000,
			supporter_bps: 5000,
			referral_bps: 900,
			ruleset: 1,
			expected_revision: 0,
			expected_hash: Pallet::<T>::page_economics(page).unwrap().policy_hash,
			inherit_if_changed: true,
		}
	}
}

fn payment_fixture<T: Config + BenchmarkClock>(
	n: u32,
) -> (Page, UrlOf<T>, T::AccountId, Vec<T::AccountId>)
where
	T::OwnershipRegistry: BenchmarkOwnershipRegistry<T::AccountId>,
{
	T::set_benchmark_time(600_000);
	frame_system::Pallet::<T>::set_block_number(T::ReferralActivation::get().max(1u32.into()));
	let target = page(b"https://target.example/");
	let target_key: UrlOf<T> = target.to_vec().try_into().unwrap();
	let author: T::AccountId = account("author", 0, 0);
	let payer: T::AccountId = account("payer", 0, 0);
	let treasury: T::AccountId = account("treasury", 0, 0);
	let price = 1_000_000_000_000u128;
	let fund = (price * 1_000).saturated_into();
	for who in [&author, &payer, &treasury] {
		T::Currency::mint_into(who, fund).unwrap();
	}
	T::OwnershipRegistry::set_verified_owner(&target, author);
	EconomicsActive::<T>::put(true);
	LikePrice::<T>::put(price);
	MaxLikes::<T>::put(DEFAULT_MAX_LIKES);
	EconomicRules::<T>::put(Rules {
		version: 1,
		owner_min: 0,
		owner_max: 9800,
		supporter_min: 100,
		supporter_max: 9800,
		referral_min: 100,
		referral_max: 9800,
		protocol_bps: 100,
		minimum_price: 100,
		treasury: treasury.clone(),
	});
	let policy = Policy {
		ruleset: 1,
		revision: 0,
		model: 1,
		owner_bps: 4500,
		supporter_bps: 4500,
		referral_bps: 900,
		protocol_bps: 100,
		rounds: 1,
		treasury,
		configurator: None,
		owner_period: None,
	};
	DefaultProfile::<T>::put(&policy);
	PagePolicies::<T>::insert(&target_key, policy);
	PolicyLocks::<T>::insert(&target_key, frame_system::Pallet::<T>::block_number());

	// One retired n-unit like can be followed by n single likes, each
	// consuming a unit of the retired like and joining with one unit owed.
	let supporters: Vec<T::AccountId> = (0..n).map(|i| account("supporter", i, 0)).collect();
	let pot = Pallet::<T>::pot_id();
	let retired: T::AccountId = account("retired-supporter", 0, 0);
	Likes::<T>::insert(&retired, &target_key, (0u64, n, 0u32, &supporters[0]));
	for (i, who) in supporters.iter().enumerate() {
		T::Currency::mint_into(who, T::Currency::minimum_balance()).unwrap();
		let next = supporters.get(i + 1).unwrap_or(&pot);
		Likes::<T>::insert(
			who,
			&target_key,
			(u64::from(n) + i as u64, 1u32, 1u32, next.clone()),
		);
	}
	let last = if n == 1 {
		&pot
	} else {
		supporters.last().unwrap()
	};
	Urls::<T>::insert(&target_key, (2 * u64::from(n), &supporters[0], last));
	(target, target_key, payer, supporters)
}

fn assert_supporters_paid<T: Config>(target: &UrlOf<T>, supporters: Vec<T::AccountId>) {
	for who in supporters {
		assert_eq!(Likes::<T>::get(&who, target).unwrap().2, 0);
		assert!(T::Currency::balance(&who) > T::Currency::minimum_balance());
	}
}

#[benchmarks(where T: BenchmarkClock, T::OwnershipRegistry: BenchmarkOwnershipRegistry<T::AccountId>)]
mod benchmarks {
	use super::*;

	#[benchmark]
	fn like_with_referral(n: Linear<1, { DEFAULT_MAX_LIKES }>) {
		let (target, target_key, payer, supporters) = payment_fixture::<T>(n);
		let source = page(b"https://host.example/");
		let host: T::AccountId = account("host", 0, 0);
		T::Currency::mint_into(&host, T::Currency::minimum_balance()).unwrap();
		T::OwnershipRegistry::set_verified_owner(&source, host.clone());

		let key_type = sp_core::crypto::KeyTypeId(*b"wkbm");
		let public =
			sp_io::crypto::sr25519_generate(key_type, Some(b"//WikaReferralBenchmark".to_vec()));
		let source_key: UrlOf<T> = source.to_vec().try_into().unwrap();
		let keys: BoundedVec<_, frame_support::traits::ConstU32<4>> = (1..=4u64)
			.map(|id| (1u64, id, if id == 4 { public.0 } else { [id as u8; 32] }))
			.collect::<Vec<_>>()
			.try_into()
			.unwrap();
		HostKeys::<T>::insert(source_key, keys);
		let terms = Pallet::<T>::economic_terms(&payer, &target, &source, n, 4).unwrap();
		let now = Pallet::<T>::referral_now();
		let expires_at = now + 300_000;
		let slot = ((expires_at / 1000) % 302) as u32;
		// The bucket wraps every 302 seconds. Fill it with expired entries
		// from the previous cycle to measure the maximum prune work.
		let old_expiry = expires_at - 302_000;
		let bucket: BoundedVec<_, frame_support::traits::ConstU32<64>> = (0..64u8)
			.map(|id| (4u64, [id; 32], old_expiry))
			.collect::<Vec<_>>()
			.try_into()
			.unwrap();
		for (id, request, expires) in &bucket {
			UsedRequests::<T>::insert(id, request, expires);
		}
		ReplayBuckets::<T>::insert(slot, bucket);

		let payload = ReferralPayload {
			domain: referrals::DOMAIN,
			version: 1,
			genesis_hash: terms.genesis_hash,
			source_page: source,
			source_period: 1,
			authorization_id: 4,
			target_page: target,
			payer: payer.clone(),
			count: n,
			request_id: [255; 32],
			issued_at: now,
			expires_at,
			terms_version: 2,
			terms_hash: sp_io::hashing::blake2_256(&terms.encode()),
		};
		let signature = sp_io::crypto::sr25519_sign(
			key_type,
			&public,
			&sp_io::hashing::blake2_256(&payload.encode()),
		)
		.expect("benchmark keystore can sign");
		let host_before = T::Currency::balance(&host);

		#[extrinsic_call]
		_(
			RawOrigin::Signed(payer.clone()),
			payload,
			public.0,
			signature.0,
		);

		assert_eq!(ReplayBuckets::<T>::get(slot).len(), 1);
		assert!((0..64u8).all(|id| !UsedRequests::<T>::contains_key(4, [id; 32])));
		assert!(UsedRequests::<T>::contains_key(4, [255; 32]));
		assert!(T::Currency::balance(&host) > host_before);
		assert_eq!(Likes::<T>::get(&payer, &target_key).unwrap().1, n);
		assert_supporters_paid::<T>(&target_key, supporters);
	}
	#[benchmark]
	fn like_with_personal_referral(n: Linear<1, { DEFAULT_MAX_LIKES }>) {
		use crate::personal::{ShareAuthorization, SHARE_DOMAIN};

		let (target, target_key, payer, supporters) = payment_fixture::<T>(n);
		let key_type = sp_core::crypto::KeyTypeId(*b"wkps");
		let public =
			sp_io::crypto::sr25519_generate(key_type, Some(b"//WikaPersonalBenchmark".to_vec()));
		let sharer = T::AccountId::decode(&mut public.0.as_slice())
			.expect("benchmark account has a 32-byte key");
		T::Currency::mint_into(&sharer, T::Currency::minimum_balance()).unwrap();
		let genesis_hash = frame_system::Pallet::<T>::block_hash(
			frame_system::pallet_prelude::BlockNumberFor::<T>::from(0u32),
		);
		let now = Pallet::<T>::referral_now();
		let share = ShareAuthorization {
			genesis_hash: genesis_hash.as_ref().try_into().unwrap(),
			target,
			sharer: sharer.clone(),
			issued_at: now,
			expires_at: now + 30 * 24 * 60 * 60 * 1000,
		};
		let mut message = b"<Bytes>".to_vec();
		message.extend((SHARE_DOMAIN, &share).encode());
		message.extend(b"</Bytes>");
		let signature = sp_io::crypto::sr25519_sign(key_type, &public, &message)
			.unwrap()
			.0;
		let quote_expiry = now + 120_000;
		let (_, terms_hash) =
			Pallet::<T>::personal_quote(&payer, &share, signature, n, quote_expiry).unwrap();
		let before = T::Currency::balance(&sharer);

		#[extrinsic_call]
		_(
			RawOrigin::Signed(payer.clone()),
			share,
			signature,
			n,
			quote_expiry,
			terms_hash,
		);

		assert!(T::Currency::balance(&sharer) > before);
		assert_eq!(Likes::<T>::get(&payer, &target_key).unwrap().1, n);
		assert_supporters_paid::<T>(&target_key, supporters);
	}
}
