use crate::*;
use alloc::{format, vec, vec::Vec};
use frame_benchmarking::v2::*;
use frame_support::traits::{
	fungible::{Inspect, Mutate},
	Get, Hooks,
};
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::{traits::Saturating, SaturatedConversion};
use wika_traits::{BenchmarkClock, BenchmarkOwnershipRegistry, BenchmarkPageEconomics};

#[derive(Clone, Copy)]
enum TallyPath {
	Initial,
	Policy,
	Replacement,
}

fn setup<T: Config + BenchmarkClock>(path: TallyPath) -> (BlockNumberFor<T>, Vec<UrlOf<T>>)
where
	T::PageEconomics: BenchmarkPageEconomics,
{
	T::set_benchmark_time(600_000);
	let requested_at = 1u32.into();
	frame_system::Pallet::<T>::set_block_number(requested_at);
	for (id, _) in Verifiers::<T>::iter().collect::<Vec<_>>() {
		Verifiers::<T>::remove(id);
	}
	let members: Vec<T::AccountId> = (0..T::MaxVerifiers::get())
		.map(|i| account("verifier", i, 0))
		.collect();
	for member in &members {
		Verifiers::<T>::insert(member, (requested_at, true, 0, 0, 0, 0, 0, 0, 0));
	}

	// Even though this measures the hooks, set up the agendas, counters and
	// electorate using the runtime's normal safe-check registration helper.
	let mut pages = Vec::new();
	let funder: T::AccountId = account("backlog-funder", 0, 0);
	let backlog = T::Currency::minimum_balance();
	T::Currency::mint_into(
		&funder,
		backlog.saturating_mul((T::MaxRequestsPerBlock::get() + 1).into()),
	)
	.unwrap();
	for i in 0..T::MaxRequestsPerBlock::get() {
		let owner = account("page-owner", i, 0);
		let bond: BalanceOf<T> = ReplacementBond::<T>::get().saturated_into();
		T::Currency::mint_into(&owner, bond.saturating_add(T::Currency::minimum_balance()))
			.unwrap();
		let mut page = format!("https://benchmark.example/{i}/").into_bytes();
		page.resize((T::MaxLengthURL::get() - 1) as usize, b'p');
		let url: UrlOf<T> = page.try_into().unwrap();
		let mut proof = vec![b'p'; 2048];
		proof[..4].copy_from_slice(&i.to_le_bytes());
		let digest = sp_io::hashing::blake2_256(&proof);
		let mark: MarkOf = digest.to_vec().try_into().unwrap();
		if !matches!(path, TallyPath::Replacement) {
			Pallet::<T>::accrue_author(&funder, &url, backlog).unwrap();
		}
		let proof: ProofOf = proof.try_into().unwrap();
		let expires_at = Pallet::<T>::now_ms() + 60_000;
		let purpose = match path {
			TallyPath::Initial => CheckPurpose::Initial,
			TallyPath::Policy => {
				let selection = T::PageEconomics::policy_selection(&url);
				PolicyIntents::<T>::insert(
					&url,
					PolicyIntent {
						attempt: u64::from(i) + 1,
						slot: i as u16,
						account: owner.clone(),
						proof_digest: digest,
						selection,
						expires_at,
					},
				);
				PolicyIntentSlots::<T>::insert(i as u16, &url);
				CheckPurpose::Initial
			}
			TallyPath::Replacement => {
				let previous = account("previous-owner", i, 0);
				Pallet::<T>::set_verified_owner(&url, previous);
				Pallet::<T>::hold_check_bond(&url, &owner).unwrap();
				let bond = CheckBonds::<T>::take(&url);
				PendingReplacements::<T>::insert(
					&url,
					Replacement::<T> {
						id: digest,
						candidate: owner.clone(),
						previous_period: 1,
						proof: proof.clone(),
						opened_at: Pallet::<T>::now_ms(),
						earliest_activation: expires_at,
						deadline: expires_at + 60_000,
						bond,
						owner_approved: true,
						candidate_approved: true,
						objection: false,
					},
				);
				CheckPurpose::ReplacementFinal(digest)
			}
		};
		Pallet::<T>::start_claim_check(
			owner,
			url.clone(),
			ClaimCheck {
				purpose,
				proof,
				expires_at,
				retries_remaining: 1,
			},
			false,
		)
		.unwrap();
		for (index, member) in members.iter().enumerate() {
			let mut commitment = digest;
			commitment[..4].copy_from_slice(&(index as u32).to_le_bytes());
			Commits::<T>::insert(&url, member, commitment);
			Reveals::<T>::insert(&url, member, (true, IntroOf::default(), mark.clone()));
		}
		pages.push(url);
	}
	let reveal_end = Rounds::<T>::get(&pages[0]).unwrap().reveal_end;
	let now: BlockNumberFor<T> = reveal_end + 1u32.into();
	frame_system::Pallet::<T>::set_block_number(now);
	(now, pages)
}

fn assert_cleaned<T: Config>(now: BlockNumberFor<T>, pages: &[UrlOf<T>]) {
	assert_eq!(ActiveChecksTotal::<T>::get(), 0);
	assert!(TallyAgenda::<T>::get(now).is_empty());
	for page in pages {
		assert_eq!(
			LastClaimResults::<T>::get(page).unwrap().outcome,
			VerificationOutcome::Approved
		);
		assert!(!Requests::<T>::contains_key(page));
		assert!(!Rounds::<T>::contains_key(page));
		assert!(Commits::<T>::iter_prefix(page).next().is_none());
		assert!(Reveals::<T>::iter_prefix(page).next().is_none());
	}
}

#[benchmarks(where T: BenchmarkClock, T::PageEconomics: BenchmarkPageEconomics)]
mod benchmarks {
	use super::*;

	#[benchmark]
	fn set_page_tags() {
		let owner: T::AccountId = account("tag-owner", 0, 0);
		let mut raw = b"https://benchmark.example/".to_vec();
		raw.resize((T::MaxLengthURL::get() - 1) as usize, b'p');
		let url: UrlOf<T> = raw.clone().try_into().unwrap();
		CurrentPeriod::<T>::insert(&url, 1);
		Owners::<T>::insert(&url, &owner);
		Periods::<T>::insert(&url, 1, OwnershipPeriod::<T> {
			owner: owner.clone(), started_at: 0, started_block: 1u32.into(), started_event_index: 0,
			ended_at: None, ended_block: None, ended_event_index: None, balance: Default::default(),
			proof: vec![b'p'; 2048].try_into().unwrap(), verified_at: None,
		});
		PageTags::<T>::insert(&url, PageTagRecord { period: 1, revision: 1, topics: vec![4, 5, 6].try_into().unwrap(), content_label: 2 });
		let topics: frame_support::BoundedVec<u8, frame_support::traits::ConstU32<3>> = vec![3, 2, 1].try_into().unwrap();

		#[extrinsic_call]
		_(frame_system::RawOrigin::Signed(owner), raw, 1, 1, topics, 1);

		assert_eq!(PageTags::<T>::get(&url).unwrap().topics.to_vec(), vec![1, 2, 3]);
		assert_eq!(PageTags::<T>::get(&url).unwrap().revision, 2);
	}

	#[benchmark]
	fn full_claim_tally_and_cleanup() {
		let (now, pages) = setup::<T>(TallyPath::Initial);

		#[block]
		{
			Pallet::<T>::on_initialize(now);
			Pallet::<T>::on_finalize(now);
		}

		assert_cleaned::<T>(now, &pages);
		for page in pages {
			assert_eq!(CurrentPeriod::<T>::get(&page), Some(1));
			assert_eq!(
				Periods::<T>::get(&page, 1).unwrap().balance,
				T::Currency::minimum_balance()
			);
		}
	}

	#[benchmark]
	fn full_policy_tally_and_cleanup() {
		let (now, pages) = setup::<T>(TallyPath::Policy);

		#[block]
		{
			Pallet::<T>::on_initialize(now);
			Pallet::<T>::on_finalize(now);
		}

		assert_cleaned::<T>(now, &pages);
		for page in pages {
			assert!(LastPolicyOutcomes::<T>::get(&page).unwrap().applied);
			assert!(!PolicyIntents::<T>::contains_key(&page));
		}
		assert!(PolicyIntentSlots::<T>::iter().next().is_none());
	}

	#[benchmark]
	fn full_replacement_tally_and_cleanup() {
		use frame_support::traits::fungible::InspectHold;

		let (now, pages) = setup::<T>(TallyPath::Replacement);

		#[block]
		{
			Pallet::<T>::on_initialize(now);
			Pallet::<T>::on_finalize(now);
		}

		assert_cleaned::<T>(now, &pages);
		for page in pages {
			assert_eq!(CurrentPeriod::<T>::get(&page), Some(2));
			assert!(Periods::<T>::get(&page, 1).unwrap().ended_at.is_some());
			assert!(!PendingReplacements::<T>::contains_key(&page));
			let owner = Owners::<T>::get(&page).unwrap();
			assert_eq!(
				T::Currency::balance_on_hold(&HoldReason::Replacement.into(), &owner),
				0u32.into()
			);
		}
	}
	#[benchmark]
	fn full_delayed_cleanup() {
		let (tally, pages) = setup::<T>(TallyPath::Initial);
		let now = tally + NumBlocksToDelete::<T>::get().into();
		frame_system::Pallet::<T>::set_block_number(now);
		TallyAgenda::<T>::remove(tally);
		let intro: IntroOf = vec![b'i'; crate::INTRO_LENGTH].try_into().unwrap();
		for page in &pages {
			ClaimChecks::<T>::remove(page);
			let round = Rounds::<T>::get(page).unwrap();
			let mark: MarkOf = vec![page[26]; crate::MARK_LENGTH].try_into().unwrap();
			for verifier in round.members {
				Reveals::<T>::insert(page, verifier, (true, intro.clone(), mark.clone()));
			}
			Results::<T>::insert(
				page,
				(
					tally,
					T::MaxVerifiers::get(),
					T::MaxVerifiers::get(),
					T::MaxVerifiers::get(),
					IntroOf::default(),
					mark,
					true,
				),
			);
		}
		assert_eq!(CleanupAgenda::<T>::get(now).len(), pages.len());

		#[block]
		{
			Pallet::<T>::on_initialize(now);
			Pallet::<T>::on_finalize(now);
		}

		assert!(CleanupAgenda::<T>::get(now).is_empty());
		for page in pages {
			assert!(!Requests::<T>::contains_key(&page));
			assert!(!Rounds::<T>::contains_key(&page));
			assert!(!Results::<T>::contains_key(&page));
			assert!(Commits::<T>::iter_prefix(&page).next().is_none());
			assert!(Reveals::<T>::iter_prefix(&page).next().is_none());
		}
	}
}
