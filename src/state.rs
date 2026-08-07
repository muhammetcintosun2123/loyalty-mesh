//! On-chain account state. Pubkeys are stored as raw `[u8; 32]` so this module
//! stays free of solana-program and host-testable; the processor converts at the
//! boundary.

use borsh::{BorshDeserialize, BorshSerialize};

/// A merchant's loyalty program config. PDA seeds: [b"merchant", authority, name].
#[derive(BorshSerialize, BorshDeserialize, Debug, Clone, PartialEq, Eq)]
pub struct Merchant {
    pub is_initialized: bool,
    pub authority: [u8; 32],
    /// Mesh credits one of this merchant's points is worth, ×10_000 (bps).
    pub mesh_rate_bps: u64,
    pub total_issued: u64,
    /// UTF-8 label, zero-padded.
    pub name: [u8; 32],
    pub bump: u8,
}

impl Merchant {
    pub const LEN: usize = 1 + 32 + 8 + 8 + 32 + 1;
}

/// A user's balance at one merchant. PDA seeds: [b"balance", merchant_pda, user].
#[derive(BorshSerialize, BorshDeserialize, Debug, Clone, PartialEq, Eq)]
pub struct UserBalance {
    pub is_initialized: bool,
    pub merchant: [u8; 32],
    pub user: [u8; 32],
    pub amount: u64,
    /// Cumulative points EARNED (issued/awarded), never reduced by spends or
    /// swaps — this drives the loyalty tier so it can't be gamed by churn.
    pub lifetime_earned: u64,
    pub tier: u8,
    pub bump: u8,
}

impl UserBalance {
    pub const LEN: usize = 1 + 32 + 32 + 8 + 8 + 1 + 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merchant_roundtrips_and_len_matches() {
        let m = Merchant {
            is_initialized: true,
            authority: [7u8; 32],
            mesh_rate_bps: 12_000,
            total_issued: 42,
            name: *b"CoffeeClub\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
            bump: 254,
        };
        let bytes = borsh::to_vec(&m).unwrap();
        assert_eq!(bytes.len(), Merchant::LEN);
        assert_eq!(Merchant::try_from_slice(&bytes).unwrap(), m);
    }

    #[test]
    fn user_balance_roundtrips_and_len_matches() {
        let u = UserBalance {
            is_initialized: true,
            merchant: [1u8; 32],
            user: [2u8; 32],
            amount: 500,
            lifetime_earned: 12_000,
            tier: 1,
            bump: 250,
        };
        let bytes = borsh::to_vec(&u).unwrap();
        assert_eq!(bytes.len(), UserBalance::LEN);
        assert_eq!(UserBalance::try_from_slice(&bytes).unwrap(), u);
    }
}
