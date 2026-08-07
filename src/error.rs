//! LoyaltyMesh program errors.

use solana_program::program_error::ProgramError;
use thiserror::Error;

#[derive(Error, Debug, Copy, Clone)]
pub enum LoyaltyError {
    #[error("account not initialized")]
    NotInitialized,
    #[error("account already initialized")]
    AlreadyInitialized,
    #[error("missing required signature")]
    MissingSignature,
    #[error("account does not match the expected PDA")]
    InvalidPda,
    #[error("merchant authority mismatch")]
    AuthorityMismatch,
    #[error("balance does not belong to this user/merchant")]
    BalanceMismatch,
    #[error("insufficient point balance")]
    InsufficientBalance,
    #[error("swap must cross two distinct merchants")]
    SameMerchant,
    #[error("arithmetic overflow or invalid amount")]
    MathError,
}

impl From<LoyaltyError> for ProgramError {
    fn from(e: LoyaltyError) -> Self {
        ProgramError::Custom(e as u32)
    }
}
