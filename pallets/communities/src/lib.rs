#![cfg_attr(not(feature = "std"), no_std)]
pub use pallet::*;
#[cfg(test)]
mod tests;
#[frame_support::pallet]
pub mod pallet {
    use frame_support::{
        pallet_prelude::*,
        traits::{Currency, ReservableCurrency},
        transactional,
        weights::Weight,
    };
    use frame_system::pallet_prelude::*;
    pub type Name = BoundedVec<u8, ConstU32<80>>;
    pub type Description = BoundedVec<u8, ConstU32<500>>;
    pub type Resource = BoundedVec<u8, ConstU32<128>>;
    pub const READ: u8 = 1;
    pub const DRAFT: u8 = 2;
    pub const REVIEW: u8 = 4;
    pub const SUBMIT: u8 = 8;
    pub const MANAGE: u8 = 16;
    pub type BalanceOf<T> =
        <<T as Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;
    #[derive(Clone, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo)]
    pub struct Community<Account> {
        pub owner: Account,
        pub successor: Option<Account>,
        pub name: Name,
        pub description: Description,
        pub quorum: u8,
        pub policy: u32,
        pub next_role: u8,
        pub paid: Option<(Account, Resource)>,
    }
    #[derive(Clone, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo)]
    pub struct Role {
        pub name: Name,
        pub permissions: u8,
    }
    #[derive(Clone, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo)]
    pub struct Assignment<Block> {
        pub revision: u32,
        pub role: Option<u8>,
        pub expires: Option<Block>,
        pub invitation: Option<(u8, Option<Block>)>,
    }
    #[derive(Clone, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo)]
    pub struct Article<Account, Hash> {
        pub community: u64,
        pub author: Account,
        pub digest: Hash,
        pub revision: u32,
        pub round: u32,
        pub policy: u32,
        pub state: u8,
        pub approvals: BoundedVec<(Account, u32), ConstU32<16>>,
    }
    #[pallet::config]
    pub trait Config: frame_system::Config {
        type Currency: ReservableCurrency<Self::AccountId>;
        #[pallet::constant]
        type RegistrationDeposit: Get<BalanceOf<Self>>;
    }
    #[pallet::pallet]
    pub struct Pallet<T>(_);
    #[pallet::storage]
    pub type NextCommunity<T> = StorageValue<_, u64, ValueQuery>;
    #[pallet::storage]
    pub type Communities<T: Config> = StorageMap<_, Blake2_128Concat, u64, Community<T::AccountId>>;
    #[pallet::storage]
    pub type Roles<T> = StorageDoubleMap<_, Blake2_128Concat, u64, Blake2_128Concat, u8, Role>;
    #[pallet::storage]
    pub type Members<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u64,
        Blake2_128Concat,
        T::AccountId,
        Assignment<BlockNumberFor<T>>,
    >;
    #[pallet::storage]
    pub type NextArticle<T> = StorageValue<_, u64, ValueQuery>;
    #[pallet::storage]
    pub type Articles<T: Config> =
        StorageMap<_, Blake2_128Concat, u64, Article<T::AccountId, T::Hash>>;
    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        Registered {
            community: u64,
            owner: T::AccountId,
        },
        PolicyUpdated {
            community: u64,
            policy: u32,
        },
        RoleCreated {
            community: u64,
            role: u8,
        },
        Invited {
            community: u64,
            account: T::AccountId,
            role: u8,
            revision: u32,
        },
        Joined {
            community: u64,
            account: T::AccountId,
            role: u8,
            revision: u32,
        },
        Revoked {
            community: u64,
            account: T::AccountId,
            revision: u32,
        },
        OwnerProposed {
            community: u64,
            successor: T::AccountId,
        },
        OwnerChanged {
            community: u64,
            owner: T::AccountId,
        },
        ArticleCreated {
            article: u64,
            community: u64,
            author: T::AccountId,
            digest: T::Hash,
        },
        Revised {
            article: u64,
            revision: u32,
            digest: T::Hash,
        },
        ReviewRequested {
            article: u64,
            revision: u32,
            round: u32,
            policy: u32,
        },
        Reviewed {
            article: u64,
            revision: u32,
            round: u32,
            reviewer: T::AccountId,
            approve: bool,
        },
        Released {
            article: u64,
            revision: u32,
            audience: u8,
        },
        Withdrawn {
            article: u64,
        },
        PaidAccessChanged {
            community: u64,
        },
    }
    #[pallet::error]
    pub enum Error<T> {
        Missing,
        Forbidden,
        Invalid,
        Exhausted,
        Stale,
        Expired,
        NoInvitation,
        AlreadyApproved,
        SelfReview,
        WrongState,
        QuorumMissing,
        PolicyChanged,
        RoleLimit,
    }
    #[pallet::call]
    impl<T: Config> Pallet<T> {
        // Bounded pilot weights. Benchmark before production launch. All review scans <=16 accounts.
        #[pallet::call_index(0)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        #[transactional]
        pub fn register(
            origin: OriginFor<T>,
            name: Name,
            description: Description,
            quorum: u8,
        ) -> DispatchResult {
            let owner = ensure_signed(origin)?;
            Self::validate_name(&name)?;
            Self::validate_description(&description)?;
            ensure!((1..=5).contains(&quorum), Error::<T>::Invalid);
            let id = NextCommunity::<T>::get();
            let next = id.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            T::Currency::reserve(&owner, T::RegistrationDeposit::get())?;
            Communities::<T>::insert(
                id,
                Community {
                    owner: owner.clone(),
                    successor: None,
                    name,
                    description,
                    quorum,
                    policy: 1,
                    next_role: 3,
                    paid: None,
                },
            );
            for (role, label, permissions) in [
                (0, b"Member".as_slice(), READ),
                (1, b"Editor".as_slice(), READ | DRAFT | REVIEW | SUBMIT),
                (
                    2,
                    b"Administrator".as_slice(),
                    READ | DRAFT | REVIEW | SUBMIT | MANAGE,
                ),
            ] {
                Roles::<T>::insert(
                    id,
                    role,
                    Role {
                        name: label.to_vec().try_into().map_err(|_| Error::<T>::Invalid)?,
                        permissions,
                    },
                );
            }
            NextCommunity::<T>::put(next);
            Self::deposit_event(Event::Registered {
                community: id,
                owner,
            });
            Ok(())
        }
        #[pallet::call_index(1)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn set_policy(
            origin: OriginFor<T>,
            community: u64,
            expected: u32,
            name: Name,
            description: Description,
            quorum: u8,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut c = Self::owned(community, &who)?;
            ensure!(c.policy == expected, Error::<T>::Stale);
            Self::validate_name(&name)?;
            Self::validate_description(&description)?;
            ensure!((1..=5).contains(&quorum), Error::<T>::Invalid);
            c.policy = c.policy.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            c.name = name;
            c.description = description;
            c.quorum = quorum;
            let policy = c.policy;
            Communities::<T>::insert(community, c);
            Self::deposit_event(Event::PolicyUpdated { community, policy });
            Ok(())
        }
        #[pallet::call_index(2)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn create_role(
            origin: OriginFor<T>,
            community: u64,
            expected_role: u8,
            name: Name,
            permissions: u8,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut c = Self::owned(community, &who)?;
            ensure!(c.next_role == expected_role, Error::<T>::Stale);
            ensure!(c.next_role < 16, Error::<T>::RoleLimit);
            Self::validate_name(&name)?;
            ensure!(permissions > 0 && permissions <= 15, Error::<T>::Invalid);
            for id in 0..c.next_role {
                ensure!(
                    !Roles::<T>::get(community, id)
                        .is_some_and(|r| r.name.eq_ignore_ascii_case(&name)),
                    Error::<T>::Invalid
                );
            }
            let role = c.next_role;
            c.next_role += 1;
            Roles::<T>::insert(community, role, Role { name, permissions });
            Communities::<T>::insert(community, c);
            Self::deposit_event(Event::RoleCreated { community, role });
            Ok(())
        }
        #[pallet::call_index(3)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn invite(
            origin: OriginFor<T>,
            community: u64,
            account: T::AccountId,
            role: u8,
            expires: Option<BlockNumberFor<T>>,
            expected: u32,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let c = Self::community(community)?;
            ensure!(
                Self::permissions(community, &who) & MANAGE != 0,
                Error::<T>::Forbidden
            );
            ensure!(account != c.owner, Error::<T>::Forbidden);
            ensure!(
                Roles::<T>::contains_key(community, role),
                Error::<T>::Invalid
            );
            ensure!(role != 2 || who == c.owner, Error::<T>::Forbidden);
            let mut m = Self::assignment(community, &account);
            ensure!(m.revision == expected, Error::<T>::Stale);
            ensure!(
                (m.role != Some(2) && m.invitation.map(|x| x.0) != Some(2)) || who == c.owner,
                Error::<T>::Forbidden
            );
            Self::expiry(expires)?;
            m.revision = m.revision.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            m.invitation = Some((role, expires));
            let revision = m.revision;
            Members::<T>::insert(community, &account, m);
            Self::deposit_event(Event::Invited {
                community,
                account,
                role,
                revision,
            });
            Ok(())
        }
        #[pallet::call_index(4)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn accept(origin: OriginFor<T>, community: u64, expected: u32) -> DispatchResult {
            let account = ensure_signed(origin)?;
            Self::community(community)?;
            let mut m = Self::assignment(community, &account);
            ensure!(m.revision == expected, Error::<T>::Stale);
            let (role, expires) = m.invitation.ok_or(Error::<T>::NoInvitation)?;
            Self::expiry(expires)?;
            m.revision = m.revision.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            m.role = Some(role);
            m.expires = expires;
            m.invitation = None;
            let revision = m.revision;
            Members::<T>::insert(community, &account, m);
            Self::deposit_event(Event::Joined {
                community,
                account,
                role,
                revision,
            });
            Ok(())
        }
        #[pallet::call_index(5)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn revoke(
            origin: OriginFor<T>,
            community: u64,
            account: T::AccountId,
            expected: u32,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let c = Self::community(community)?;
            let mut m = Self::assignment(community, &account);
            ensure!(account != c.owner, Error::<T>::Forbidden);
            ensure!(
                who == account || Self::permissions(community, &who) & MANAGE != 0,
                Error::<T>::Forbidden
            );
            ensure!(
                who == account
                    || who == c.owner
                    || (m.role != Some(2) && m.invitation.map(|x| x.0) != Some(2)),
                Error::<T>::Forbidden
            );
            ensure!(m.revision == expected, Error::<T>::Stale);
            m.revision = m.revision.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            m.role = None;
            m.expires = None;
            m.invitation = None;
            let revision = m.revision;
            Members::<T>::insert(community, &account, m);
            Self::deposit_event(Event::Revoked {
                community,
                account,
                revision,
            });
            Ok(())
        }
        #[pallet::call_index(6)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn propose_owner(
            origin: OriginFor<T>,
            community: u64,
            successor: T::AccountId,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut c = Self::owned(community, &who)?;
            ensure!(successor != who, Error::<T>::Invalid);
            c.successor = Some(successor.clone());
            Communities::<T>::insert(community, c);
            Self::deposit_event(Event::OwnerProposed {
                community,
                successor,
            });
            Ok(())
        }
        #[pallet::call_index(7)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn accept_owner(origin: OriginFor<T>, community: u64) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut c = Self::community(community)?;
            ensure!(c.successor.as_ref() == Some(&who), Error::<T>::Forbidden);
            c.owner = who.clone();
            c.successor = None;
            Communities::<T>::insert(community, c);
            Self::deposit_event(Event::OwnerChanged {
                community,
                owner: who,
            });
            Ok(())
        }
        #[pallet::call_index(8)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn create_article(
            origin: OriginFor<T>,
            community: u64,
            digest: T::Hash,
        ) -> DispatchResult {
            let author = ensure_signed(origin)?;
            Self::community(community)?;
            ensure!(
                Self::permissions(community, &author) & SUBMIT != 0,
                Error::<T>::Forbidden
            );
            ensure!(digest != T::Hash::default(), Error::<T>::Invalid);
            let article = NextArticle::<T>::get();
            let next = article.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            Articles::<T>::insert(
                article,
                Article {
                    community,
                    author: author.clone(),
                    digest,
                    revision: 1,
                    round: 0,
                    policy: 0,
                    state: 0,
                    approvals: BoundedVec::default(),
                },
            );
            NextArticle::<T>::put(next);
            Self::deposit_event(Event::ArticleCreated {
                article,
                community,
                author,
                digest,
            });
            Ok(())
        }
        #[pallet::call_index(9)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn revise(
            origin: OriginFor<T>,
            article: u64,
            expected: u32,
            digest: T::Hash,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut a = Self::article(article)?;
            ensure!(who == a.author, Error::<T>::Forbidden);
            ensure!(expected == a.revision, Error::<T>::Stale);
            ensure!(
                Self::permissions(a.community, &who) & SUBMIT != 0,
                Error::<T>::Forbidden
            );
            ensure!(
                digest != T::Hash::default() && digest != a.digest,
                Error::<T>::Invalid
            );
            a.revision = a.revision.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            a.round = a.round.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            a.digest = digest;
            a.state = 0;
            a.approvals.clear();
            let revision = a.revision;
            Articles::<T>::insert(article, a);
            Self::deposit_event(Event::Revised {
                article,
                revision,
                digest,
            });
            Ok(())
        }
        #[pallet::call_index(10)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn request_review(
            origin: OriginFor<T>,
            article: u64,
            expected: u32,
            expected_round: u32,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut a = Self::article(article)?;
            ensure!(
                who == a.author && Self::permissions(a.community, &who) & SUBMIT != 0,
                Error::<T>::Forbidden
            );
            ensure!(
                a.revision == expected && a.round == expected_round,
                Error::<T>::Stale
            );
            let c = Self::community(a.community)?;
            ensure!(
                a.state <= 2 || a.state == 5 || a.policy != c.policy,
                Error::<T>::WrongState
            );
            a.round = a.round.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            a.policy = c.policy;
            a.state = 1;
            a.approvals.clear();
            let round = a.round;
            let revision = a.revision;
            Articles::<T>::insert(article, a);
            Self::deposit_event(Event::ReviewRequested {
                article,
                revision,
                round,
                policy: c.policy,
            });
            Ok(())
        }
        #[pallet::call_index(11)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn review(
            origin: OriginFor<T>,
            article: u64,
            expected: u32,
            round: u32,
            approve: bool,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut a = Self::article(article)?;
            ensure!(a.author != who, Error::<T>::SelfReview);
            ensure!(
                a.revision == expected && a.round == round,
                Error::<T>::Stale
            );
            ensure!(a.state == 1 || a.state == 2, Error::<T>::WrongState);
            ensure!(
                Self::permissions(a.community, &who) & REVIEW != 0,
                Error::<T>::Forbidden
            );
            let c = Self::community(a.community)?;
            ensure!(a.policy == c.policy, Error::<T>::PolicyChanged);
            if approve {
                ensure!(
                    !a.approvals.iter().any(|v| v.0 == who),
                    Error::<T>::AlreadyApproved
                );
                a.approvals
                    .try_push((who.clone(), Self::assignment(a.community, &who).revision))
                    .map_err(|_| Error::<T>::Exhausted)?;
                if Self::votes(&a) >= c.quorum as usize {
                    a.state = 2;
                }
            } else {
                a.approvals.clear();
                a.state = 0;
                a.round = a.round.checked_add(1).ok_or(Error::<T>::Exhausted)?;
            }
            Articles::<T>::insert(article, a);
            Self::deposit_event(Event::Reviewed {
                article,
                revision: expected,
                round,
                reviewer: who,
                approve,
            });
            Ok(())
        }
        #[pallet::call_index(12)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn publish(
            origin: OriginFor<T>,
            article: u64,
            expected: u32,
            round: u32,
            audience: u8,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut a = Self::article(article)?;
            ensure!(a.author == who, Error::<T>::Forbidden);
            ensure!(
                a.revision == expected && a.round == round,
                Error::<T>::Stale
            );
            ensure!(audience <= 1, Error::<T>::Invalid);
            ensure!(
                a.state == 2 || (a.state == 3 && audience == 1),
                Error::<T>::WrongState
            );
            let c = Self::community(a.community)?;
            if a.state == 2 {
                ensure!(a.policy == c.policy, Error::<T>::PolicyChanged);
                ensure!(
                    Self::votes(&a) >= c.quorum as usize,
                    Error::<T>::QuorumMissing
                );
            }
            a.state = if audience == 0 { 3 } else { 4 };
            Articles::<T>::insert(article, a);
            Self::deposit_event(Event::Released {
                article,
                revision: expected,
                audience,
            });
            Ok(())
        }
        #[pallet::call_index(13)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn withdraw(origin: OriginFor<T>, article: u64, expected: u32) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut a = Self::article(article)?;
            ensure!(
                a.author == who || Self::community(a.community)?.owner == who,
                Error::<T>::Forbidden
            );
            ensure!(a.revision == expected, Error::<T>::Stale);
            a.state = 5;
            a.approvals.clear();
            Articles::<T>::insert(article, a);
            Self::deposit_event(Event::Withdrawn { article });
            Ok(())
        }
        #[pallet::call_index(14)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn set_paid_access(
            origin: OriginFor<T>,
            community: u64,
            merchant: Option<T::AccountId>,
            resource: Resource,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut c = Self::owned(community, &who)?;
            ensure!(
                merchant.is_none()
                    || (!resource.is_empty()
                        && resource
                            .iter()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_:".contains(b))),
                Error::<T>::Invalid
            );
            c.paid = merchant.map(|m| (m, resource));
            Communities::<T>::insert(community, c);
            Self::deposit_event(Event::PaidAccessChanged { community });
            Ok(())
        }
        #[pallet::call_index(15)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn resign_admin(
            origin: OriginFor<T>,
            community: u64,
            successor: T::AccountId,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let mut c = Self::owned(community, &who)?;
            ensure!(who != successor, Error::<T>::Invalid);
            let m = Self::assignment(community, &successor);
            ensure!(
                m.role == Some(2) && Self::expiry(m.expires).is_ok(),
                Error::<T>::Forbidden
            );
            let mut old = Self::assignment(community, &who);
            if old.role == Some(2) || old.invitation.map(|x| x.0) == Some(2) {
                old.revision = old.revision.checked_add(1).ok_or(Error::<T>::Exhausted)?;
                old.role = None;
                old.expires = None;
                old.invitation = None;
                Members::<T>::insert(community, &who, old);
            }
            c.owner = successor.clone();
            c.successor = None;
            Communities::<T>::insert(community, c);
            Self::deposit_event(Event::OwnerChanged {
                community,
                owner: successor,
            });
            Ok(())
        }
    }
    impl<T: Config> Pallet<T> {
        pub fn operation_weight() -> Weight {
            Weight::from_parts(500_000_000, 100_000)
                .saturating_add(T::DbWeight::get().reads_writes(60, 8))
        }
        fn validate_name(value: &Name) -> DispatchResult {
            ensure!(
                core::str::from_utf8(value)
                    .is_ok_and(|s| !s.trim().is_empty() && !s.chars().any(char::is_control)),
                Error::<T>::Invalid
            );
            Ok(())
        }
        fn validate_description(value: &Description) -> DispatchResult {
            ensure!(core::str::from_utf8(value).is_ok(), Error::<T>::Invalid);
            Ok(())
        }
        pub fn community(id: u64) -> Result<Community<T::AccountId>, DispatchError> {
            Communities::<T>::get(id).ok_or(Error::<T>::Missing.into())
        }
        fn owned(id: u64, who: &T::AccountId) -> Result<Community<T::AccountId>, DispatchError> {
            let c = Self::community(id)?;
            ensure!(&c.owner == who, Error::<T>::Forbidden);
            Ok(c)
        }
        fn article(id: u64) -> Result<Article<T::AccountId, T::Hash>, DispatchError> {
            Articles::<T>::get(id).ok_or(Error::<T>::Missing.into())
        }
        fn assignment(id: u64, who: &T::AccountId) -> Assignment<BlockNumberFor<T>> {
            Members::<T>::get(id, who).unwrap_or(Assignment {
                revision: 0,
                role: None,
                expires: None,
                invitation: None,
            })
        }
        fn expiry(expires: Option<BlockNumberFor<T>>) -> DispatchResult {
            ensure!(
                expires.map_or(true, |n| n > frame_system::Pallet::<T>::block_number()),
                Error::<T>::Expired
            );
            Ok(())
        }
        pub fn permissions(id: u64, who: &T::AccountId) -> u8 {
            if Communities::<T>::get(id).is_some_and(|c| c.owner == *who) {
                return 31;
            }
            let m = Self::assignment(id, who);
            if Self::expiry(m.expires).is_err() {
                return 0;
            }
            m.role
                .and_then(|r| Roles::<T>::get(id, r))
                .map_or(0, |r| r.permissions)
        }
        fn votes(a: &Article<T::AccountId, T::Hash>) -> usize {
            a.approvals
                .iter()
                .filter(|(who, revision)| {
                    Self::permissions(a.community, who) & REVIEW != 0
                        && *who != a.author
                        && Self::assignment(a.community, who).revision == *revision
                })
                .count()
        }
    }
}
