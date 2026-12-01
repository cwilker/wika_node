use crate::{economics::EconomicTerms, referrals::Page, *};
use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::ensure;
use frame_system::pallet_prelude::BlockNumberFor;
use scale_info::TypeInfo;
use sp_runtime::{traits::Zero, DispatchError};

pub const SHARE_DOMAIN: [u8; 13] = *b"WIKA_SHARE_V1";
const SHARE_LIFETIME: u64 = 30 * 24 * 60 * 60 * 1000;
const QUOTE_LIFETIME: u64 = 300_000;

#[derive(
	Encode, Decode, DecodeWithMemTracking, Clone, PartialEq, Eq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct ShareAuthorization<AccountId> {
	pub genesis_hash: [u8; 32],
	pub target: Page,
	pub sharer: AccountId,
	pub issued_at: u64,
	pub expires_at: u64,
}

sp_api::decl_runtime_apis! {
	pub trait PersonalReferralApi<AccountId> where AccountId: codec::Codec {
		fn quote(payer: AccountId, share: ShareAuthorization<AccountId>, signature: [u8; 64], count: u32, quote_expiry: u64) -> Result<(EconomicTerms<AccountId>, [u8; 32]), DispatchError>;
	}
}

impl<T: Config> Pallet<T> {
	pub fn personal_quote(
		payer: &T::AccountId,
		share: &ShareAuthorization<T::AccountId>,
		signature: [u8; 64],
		count: u32,
		quote_expiry: u64,
	) -> Result<(EconomicTerms<T::AccountId>, [u8; 32]), DispatchError> {
		let now = Self::referral_now();
		let genesis = frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::zero());
		ensure!(
			genesis.as_ref() == share.genesis_hash && payer != &share.sharer,
			Error::<T>::InvalidReferral
		);
		ensure!(
			share.issued_at <= now
				&& share.expires_at.saturating_sub(share.issued_at) <= SHARE_LIFETIME
				&& quote_expiry > now
				&& quote_expiry <= share.expires_at
				&& quote_expiry - now <= QUOTE_LIFETIME,
			Error::<T>::ReferralExpired
		);
		let account = share.sharer.encode();
		let public = sp_core::sr25519::Public::try_from(account.as_slice())
			.map_err(|_| Error::<T>::InvalidReferral)?;
		let mut message = b"<Bytes>".to_vec();
		message.extend((SHARE_DOMAIN, share).encode());
		message.extend(b"</Bytes>");
		ensure!(
			sp_io::crypto::sr25519_verify(
				&sp_core::sr25519::Signature::from_raw(signature),
				&message,
				&public
			),
			Error::<T>::InvalidReferral
		);
		let mut terms = Self::economic_terms(payer, &share.target, &[], count, 0)?;
		ensure!(
			terms.policy.model != 0
				&& share.sharer != terms.policy.treasury
				&& share.sharer != Self::pot_id()
				&& share.sharer
					!= <T::OwnershipRegistry as wika_traits::OwnershipRegistry<_, _>>::pot_id(),
			Error::<T>::InvalidReferral
		);
		terms.recipient = share.sharer.clone();
		terms.referral_to_target = false;
		terms.retained_owner = if terms.target_owner == *payer {
			terms.owner_amount
		} else {
			0
		};
		let hash = sp_io::hashing::blake2_256(
			&(SHARE_DOMAIN, share, signature, quote_expiry, &terms).encode(),
		);
		Ok((terms, hash))
	}
}
