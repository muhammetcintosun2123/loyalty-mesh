//! End-to-end integration test via solana-program-test / BanksClient. Proves the
//! processor works with real account plumbing (CPIs, PDA creation, signer checks),
//! not just the pure core: init two merchants -> issue points -> cross-merchant swap.

use borsh::BorshSerialize;
use loyalty_mesh::instruction::LoyaltyInstruction;
use loyalty_mesh::processor::process_instruction;
use loyalty_mesh::state::{Merchant, UserBalance};
use solana_program_test::{processor, ProgramTest};
use solana_sdk::{
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    system_program,
    transaction::Transaction,
};

fn ix_data(ix: &LoyaltyInstruction) -> Vec<u8> {
    borsh::to_vec(ix).unwrap()
}

fn name32(s: &str) -> [u8; 32] {
    let mut n = [0u8; 32];
    n[..s.len()].copy_from_slice(s.as_bytes());
    n
}

#[tokio::test]
async fn full_flow_init_issue_swap() {
    let program_id = Pubkey::new_unique();
    let pt = ProgramTest::new("loyalty_mesh", program_id, processor!(process_instruction));
    let (mut banks, payer, recent_blockhash) = pt.start().await;

    // Two merchants with different mesh rates. A worth 2 mesh/point, B worth 1 mesh/point.
    let auth_a = Keypair::new();
    let auth_b = Keypair::new();
    let name_a = name32("CoffeeClub");
    let name_b = name32("BookBarn");
    let (merchant_a, _) =
        Pubkey::find_program_address(&[b"merchant", auth_a.pubkey().as_ref(), &name_a], &program_id);
    let (merchant_b, _) =
        Pubkey::find_program_address(&[b"merchant", auth_b.pubkey().as_ref(), &name_b], &program_id);

    // init merchant A (mesh_rate 20000 = worth 2.0 mesh) and B (10000 = 1.0 mesh)
    for (auth, name, merchant, rate) in [
        (&auth_a, name_a, merchant_a, 20_000u64),
        (&auth_b, name_b, merchant_b, 10_000u64),
    ] {
        let ix = Instruction {
            program_id,
            accounts: vec![
                AccountMeta::new(payer.pubkey(), true),
                AccountMeta::new(merchant, false),
                AccountMeta::new_readonly(auth.pubkey(), true),
                AccountMeta::new_readonly(system_program::id(), false),
            ],
            data: ix_data(&LoyaltyInstruction::InitMerchant { mesh_rate_bps: rate, name }),
        };
        let tx = Transaction::new_signed_with_payer(
            &[ix],
            Some(&payer.pubkey()),
            &[&payer, auth],
            recent_blockhash,
        );
        banks.process_transaction(tx).await.unwrap();
    }

    // The loyalty user.
    let user = Keypair::new();
    let (balance_a, _) = Pubkey::find_program_address(
        &[b"balance", merchant_a.as_ref(), user.pubkey().as_ref()],
        &program_id,
    );
    let (balance_b, _) = Pubkey::find_program_address(
        &[b"balance", merchant_b.as_ref(), user.pubkey().as_ref()],
        &program_id,
    );

    // Issue 12_000 points at A (crosses the silver tier threshold of 10_000).
    let issue_ix = Instruction {
        program_id,
        accounts: vec![
            AccountMeta::new(payer.pubkey(), true),
            AccountMeta::new(merchant_a, false),
            AccountMeta::new_readonly(auth_a.pubkey(), true),
            AccountMeta::new_readonly(user.pubkey(), false),
            AccountMeta::new(balance_a, false),
            AccountMeta::new_readonly(system_program::id(), false),
        ],
        data: ix_data(&LoyaltyInstruction::IssuePoints { amount: 12_000 }),
    };
    // Also create an (empty) balance at B by issuing 0? No — issue rejects 0. Instead
    // issue a tiny amount at B so balance_b exists for the swap credit.
    let issue_b_ix = Instruction {
        program_id,
        accounts: vec![
            AccountMeta::new(payer.pubkey(), true),
            AccountMeta::new(merchant_b, false),
            AccountMeta::new_readonly(auth_b.pubkey(), true),
            AccountMeta::new_readonly(user.pubkey(), false),
            AccountMeta::new(balance_b, false),
            AccountMeta::new_readonly(system_program::id(), false),
        ],
        data: ix_data(&LoyaltyInstruction::IssuePoints { amount: 1 }),
    };
    let tx = Transaction::new_signed_with_payer(
        &[issue_ix, issue_b_ix],
        Some(&payer.pubkey()),
        &[&payer, &auth_a, &auth_b],
        recent_blockhash,
    );
    banks.process_transaction(tx).await.unwrap();

    // Verify tier at A is silver (1) after 12_000 lifetime.
    let bal_a: UserBalance = load(&mut banks, balance_a).await;
    assert_eq!(bal_a.amount, 12_000);
    assert_eq!(bal_a.tier, 1, "12k lifetime => silver");

    // Swap 1_000 A-points -> B. A worth 2 mesh, B worth 1 mesh => base 2_000, silver x1.05 => 2_100.
    let swap_ix = Instruction {
        program_id,
        accounts: vec![
            AccountMeta::new_readonly(user.pubkey(), true),
            AccountMeta::new_readonly(merchant_a, false),
            AccountMeta::new_readonly(merchant_b, false),
            AccountMeta::new(balance_a, false),
            AccountMeta::new(balance_b, false),
        ],
        data: ix_data(&LoyaltyInstruction::SwapPoints { amount_in: 1_000 }),
    };
    let tx = Transaction::new_signed_with_payer(
        &[swap_ix],
        Some(&payer.pubkey()),
        &[&payer, &user],
        recent_blockhash,
    );
    banks.process_transaction(tx).await.unwrap();

    let bal_a: UserBalance = load(&mut banks, balance_a).await;
    let bal_b: UserBalance = load(&mut banks, balance_b).await;
    assert_eq!(bal_a.amount, 11_000, "1000 burned from A");
    assert_eq!(bal_b.amount, 1 + 2_100, "B credited tier-boosted cross-rate output");
    // Swapping in must NOT raise B's lifetime/tier (anti-gaming).
    assert_eq!(bal_b.lifetime_earned, 1);
    assert_eq!(bal_b.tier, 0);

    // Merchant A total_issued reflects the issuance.
    let m_a: Merchant = load(&mut banks, merchant_a).await;
    assert_eq!(m_a.total_issued, 12_000);
}

async fn load<T: borsh::BorshDeserialize>(
    banks: &mut solana_program_test::BanksClient,
    key: Pubkey,
) -> T {
    let acct = banks.get_account(key).await.unwrap().expect("account exists");
    T::try_from_slice(&acct.data).unwrap()
}
