//! On-chain glue: parse accounts, verify PDAs and signers, and apply the pure
//! [`crate::core`] logic. Keeps zero economic logic of its own.

use crate::core::{apply_issue, compute_swap_out, tier_multiplier_bps};
use crate::error::LoyaltyError;
use crate::instruction::LoyaltyInstruction;
use crate::state::{Merchant, UserBalance};
use borsh::{BorshDeserialize, BorshSerialize};
use solana_program::{
    account_info::{next_account_info, AccountInfo},
    entrypoint::ProgramResult,
    msg,
    program::invoke_signed,
    program_error::ProgramError,
    pubkey::Pubkey,
    rent::Rent,
    system_instruction,
    sysvar::Sysvar,
};

pub fn process_instruction(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let ix = LoyaltyInstruction::try_from_slice(data)
        .map_err(|_| ProgramError::InvalidInstructionData)?;
    match ix {
        LoyaltyInstruction::InitMerchant { mesh_rate_bps, name } => {
            init_merchant(program_id, accounts, mesh_rate_bps, name)
        }
        LoyaltyInstruction::IssuePoints { amount } => issue_points(program_id, accounts, amount),
        LoyaltyInstruction::SwapPoints { amount_in } => swap_points(program_id, accounts, amount_in),
        LoyaltyInstruction::RedeemPoints { amount } => redeem_points(program_id, accounts, amount),
    }
}

fn write_state<T: BorshSerialize>(account: &AccountInfo, state: &T) -> ProgramResult {
    let bytes = borsh::to_vec(state).map_err(|_| ProgramError::from(LoyaltyError::MathError))?;
    let mut data = account.data.borrow_mut();
    if data.len() < bytes.len() {
        return Err(ProgramError::AccountDataTooSmall);
    }
    data[..bytes.len()].copy_from_slice(&bytes);
    Ok(())
}

/// Create a PDA-owned account of exactly `space` bytes, rent-exempt, signed by the
/// program via `seeds`.
fn create_pda<'a>(
    payer: &AccountInfo<'a>,
    new_account: &AccountInfo<'a>,
    system_program: &AccountInfo<'a>,
    program_id: &Pubkey,
    seeds: &[&[u8]],
    space: usize,
) -> ProgramResult {
    let rent = Rent::get()?;
    let lamports = rent.minimum_balance(space);
    invoke_signed(
        &system_instruction::create_account(
            payer.key,
            new_account.key,
            lamports,
            space as u64,
            program_id,
        ),
        &[payer.clone(), new_account.clone(), system_program.clone()],
        &[seeds],
    )
}

fn init_merchant(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    mesh_rate_bps: u64,
    name: [u8; 32],
) -> ProgramResult {
    let ai = &mut accounts.iter();
    let payer = next_account_info(ai)?;
    let merchant_ai = next_account_info(ai)?;
    let authority = next_account_info(ai)?;
    let system_program = next_account_info(ai)?;

    if !authority.is_signer || !payer.is_signer {
        return Err(LoyaltyError::MissingSignature.into());
    }
    if mesh_rate_bps == 0 {
        return Err(LoyaltyError::MathError.into());
    }

    let (pda, bump) = Pubkey::find_program_address(
        &[b"merchant", authority.key.as_ref(), &name],
        program_id,
    );
    if pda != *merchant_ai.key {
        return Err(LoyaltyError::InvalidPda.into());
    }
    if !merchant_ai.data_is_empty() {
        return Err(LoyaltyError::AlreadyInitialized.into());
    }

    create_pda(
        payer,
        merchant_ai,
        system_program,
        program_id,
        &[b"merchant", authority.key.as_ref(), &name, &[bump]],
        Merchant::LEN,
    )?;

    let merchant = Merchant {
        is_initialized: true,
        authority: authority.key.to_bytes(),
        mesh_rate_bps,
        total_issued: 0,
        name,
        bump,
    };
    write_state(merchant_ai, &merchant)?;
    msg!("LoyaltyMesh: merchant initialized (mesh_rate_bps={})", mesh_rate_bps);
    Ok(())
}

fn issue_points(program_id: &Pubkey, accounts: &[AccountInfo], amount: u64) -> ProgramResult {
    let ai = &mut accounts.iter();
    let payer = next_account_info(ai)?;
    let merchant_ai = next_account_info(ai)?;
    let authority = next_account_info(ai)?;
    let user = next_account_info(ai)?;
    let balance_ai = next_account_info(ai)?;
    let system_program = next_account_info(ai)?;

    if !authority.is_signer {
        return Err(LoyaltyError::MissingSignature.into());
    }
    let mut merchant = Merchant::try_from_slice(&merchant_ai.data.borrow())
        .map_err(|_| ProgramError::from(LoyaltyError::NotInitialized))?;
    if !merchant.is_initialized {
        return Err(LoyaltyError::NotInitialized.into());
    }
    if merchant.authority != authority.key.to_bytes() {
        return Err(LoyaltyError::AuthorityMismatch.into());
    }

    // Balance PDA: [b"balance", merchant_pda, user]
    let (bal_pda, bal_bump) = Pubkey::find_program_address(
        &[b"balance", merchant_ai.key.as_ref(), user.key.as_ref()],
        program_id,
    );
    if bal_pda != *balance_ai.key {
        return Err(LoyaltyError::InvalidPda.into());
    }

    // Create the balance account on first issue.
    let mut balance = if balance_ai.data_is_empty() {
        if !payer.is_signer {
            return Err(LoyaltyError::MissingSignature.into());
        }
        create_pda(
            payer,
            balance_ai,
            system_program,
            program_id,
            &[b"balance", merchant_ai.key.as_ref(), user.key.as_ref(), &[bal_bump]],
            UserBalance::LEN,
        )?;
        UserBalance {
            is_initialized: true,
            merchant: merchant_ai.key.to_bytes(),
            user: user.key.to_bytes(),
            amount: 0,
            lifetime_earned: 0,
            tier: 0,
            bump: bal_bump,
        }
    } else {
        let b = UserBalance::try_from_slice(&balance_ai.data.borrow())
            .map_err(|_| ProgramError::from(LoyaltyError::NotInitialized))?;
        if b.merchant != merchant_ai.key.to_bytes() || b.user != user.key.to_bytes() {
            return Err(LoyaltyError::BalanceMismatch.into());
        }
        b
    };

    let (new_amt, new_life, tier) = apply_issue(balance.amount, balance.lifetime_earned, amount)
        .ok_or(ProgramError::from(LoyaltyError::MathError))?;
    balance.amount = new_amt;
    balance.lifetime_earned = new_life;
    balance.tier = tier;
    merchant.total_issued = merchant
        .total_issued
        .checked_add(amount)
        .ok_or(ProgramError::from(LoyaltyError::MathError))?;

    write_state(balance_ai, &balance)?;
    write_state(merchant_ai, &merchant)?;
    msg!("LoyaltyMesh: issued {} points (tier now {})", amount, tier);
    Ok(())
}

fn swap_points(program_id: &Pubkey, accounts: &[AccountInfo], amount_in: u64) -> ProgramResult {
    let ai = &mut accounts.iter();
    let user = next_account_info(ai)?;
    let merchant_a_ai = next_account_info(ai)?;
    let merchant_b_ai = next_account_info(ai)?;
    let balance_a_ai = next_account_info(ai)?;
    let balance_b_ai = next_account_info(ai)?;

    if !user.is_signer {
        return Err(LoyaltyError::MissingSignature.into());
    }
    if merchant_a_ai.key == merchant_b_ai.key {
        return Err(LoyaltyError::SameMerchant.into());
    }

    let merchant_a = Merchant::try_from_slice(&merchant_a_ai.data.borrow())
        .map_err(|_| ProgramError::from(LoyaltyError::NotInitialized))?;
    let merchant_b = Merchant::try_from_slice(&merchant_b_ai.data.borrow())
        .map_err(|_| ProgramError::from(LoyaltyError::NotInitialized))?;

    let mut balance_a = UserBalance::try_from_slice(&balance_a_ai.data.borrow())
        .map_err(|_| ProgramError::from(LoyaltyError::NotInitialized))?;
    let mut balance_b = UserBalance::try_from_slice(&balance_b_ai.data.borrow())
        .map_err(|_| ProgramError::from(LoyaltyError::NotInitialized))?;

    // Both balances must belong to the signing user and their respective merchants.
    let user_key = user.key.to_bytes();
    if balance_a.user != user_key || balance_b.user != user_key {
        return Err(LoyaltyError::BalanceMismatch.into());
    }
    if balance_a.merchant != merchant_a_ai.key.to_bytes()
        || balance_b.merchant != merchant_b_ai.key.to_bytes()
    {
        return Err(LoyaltyError::BalanceMismatch.into());
    }
    // Confirm the balance accounts are the canonical PDAs.
    verify_balance_pda(program_id, merchant_a_ai.key, user.key, balance_a_ai.key)?;
    verify_balance_pda(program_id, merchant_b_ai.key, user.key, balance_b_ai.key)?;

    if balance_a.amount < amount_in {
        return Err(LoyaltyError::InsufficientBalance.into());
    }

    let out = compute_swap_out(
        amount_in,
        merchant_a.mesh_rate_bps,
        merchant_b.mesh_rate_bps,
        tier_multiplier_bps(balance_a.tier),
    )
    .ok_or(ProgramError::from(LoyaltyError::MathError))?;

    balance_a.amount = balance_a
        .amount
        .checked_sub(amount_in)
        .ok_or(ProgramError::from(LoyaltyError::MathError))?;
    // Credit the destination WITHOUT touching lifetime_earned — a swap is not
    // "earning", so it can't be used to pump the tier.
    balance_b.amount = balance_b
        .amount
        .checked_add(out)
        .ok_or(ProgramError::from(LoyaltyError::MathError))?;

    write_state(balance_a_ai, &balance_a)?;
    write_state(balance_b_ai, &balance_b)?;
    msg!("LoyaltyMesh: swapped {} A-points -> {} B-points", amount_in, out);
    Ok(())
}

fn redeem_points(program_id: &Pubkey, accounts: &[AccountInfo], amount: u64) -> ProgramResult {
    let ai = &mut accounts.iter();
    let user = next_account_info(ai)?;
    let merchant_ai = next_account_info(ai)?;
    let balance_ai = next_account_info(ai)?;

    if !user.is_signer {
        return Err(LoyaltyError::MissingSignature.into());
    }
    let mut balance = UserBalance::try_from_slice(&balance_ai.data.borrow())
        .map_err(|_| ProgramError::from(LoyaltyError::NotInitialized))?;
    if balance.user != user.key.to_bytes() || balance.merchant != merchant_ai.key.to_bytes() {
        return Err(LoyaltyError::BalanceMismatch.into());
    }
    verify_balance_pda(program_id, merchant_ai.key, user.key, balance_ai.key)?;

    balance.amount = crate::core::apply_redeem(balance.amount, amount)
        .ok_or(ProgramError::from(LoyaltyError::InsufficientBalance))?;
    write_state(balance_ai, &balance)?;
    msg!("LoyaltyMesh: redeemed {} points", amount);
    Ok(())
}

fn verify_balance_pda(
    program_id: &Pubkey,
    merchant: &Pubkey,
    user: &Pubkey,
    balance: &Pubkey,
) -> ProgramResult {
    let (pda, _bump) = Pubkey::find_program_address(
        &[b"balance", merchant.as_ref(), user.as_ref()],
        program_id,
    );
    if pda != *balance {
        return Err(LoyaltyError::InvalidPda.into());
    }
    Ok(())
}
