//! LoyaltyMesh instruction set (Borsh-encoded in instruction data).

use borsh::{BorshDeserialize, BorshSerialize};

#[derive(BorshSerialize, BorshDeserialize, Debug, Clone, PartialEq, Eq)]
pub enum LoyaltyInstruction {
    /// Register a merchant loyalty program.
    /// Accounts: [payer(s,w), merchant_pda(w), authority(s), system_program]
    InitMerchant { mesh_rate_bps: u64, name: [u8; 32] },

    /// Merchant credits points to a user (issuance/earning; raises the tier).
    /// Accounts: [payer(s,w), merchant_pda(w), authority(s), user, balance_pda(w), system_program]
    IssuePoints { amount: u64 },

    /// Cross-merchant swap: burn `amount_in` of merchant A's points from the
    /// caller and mint the tier-boosted equivalent in merchant B's points.
    /// Accounts: [user(s), merchant_a(r), merchant_b(r), balance_a(w), balance_b(w)]
    SwapPoints { amount_in: u64 },

    /// Burn `amount` of the caller's points to redeem a reward. Tier is untouched.
    /// Accounts: [user(s), merchant(r), balance(w)]
    RedeemPoints { amount: u64 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instruction_roundtrips() {
        for ix in [
            LoyaltyInstruction::InitMerchant { mesh_rate_bps: 10_000, name: [9u8; 32] },
            LoyaltyInstruction::IssuePoints { amount: 123 },
            LoyaltyInstruction::SwapPoints { amount_in: 456 },
            LoyaltyInstruction::RedeemPoints { amount: 789 },
        ] {
            let bytes = borsh::to_vec(&ix).unwrap();
            assert_eq!(LoyaltyInstruction::try_from_slice(&bytes).unwrap(), ix);
        }
    }
}
