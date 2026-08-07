//! LoyaltyMesh — a composable cross-merchant loyalty primitive on Solana.
//!
//! A native Solana program. The economic logic lives in [`core`] (pure, no
//! solana-program dependency, host-tested with `cargo test`); the on-chain glue
//! (accounts, PDAs, signer checks) lives in [`processor`] and calls that logic.

pub mod core;
pub mod error;
pub mod instruction;
pub mod state;

#[cfg(not(feature = "no-entrypoint"))]
pub mod processor;

#[cfg(not(feature = "no-entrypoint"))]
mod entrypoint_mod {
    use crate::processor::process_instruction;
    use solana_program::entrypoint;
    entrypoint!(process_instruction);
}
