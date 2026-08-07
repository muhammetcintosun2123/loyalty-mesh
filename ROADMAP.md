# LoyaltyMesh roadmap — Token-2022 soulbound tier badges (implementation-ready spec)

Status: **NOT built** (honest). A correct + fully-tested Token-2022 CPI mint from a
native program is real complexity, and shipping a half-tested version would undercut
the project's honesty about what is and isn't proven. This spec makes it a concrete,
implementation-ready next step rather than a vague promise.

## Goal (addresses the bounty's 25% "Advanced Solana Features" axis)
When a user crosses a tier threshold, the merchant mints them a **non-transferable
(soulbound) Token-2022 "tier badge"** — an on-chain achievement they can't sell or
transfer, only earn.

## Design
New instruction `MintTierBadge { tier: u8 }`, signed by the merchant authority.
Accounts: `[payer(s,w), merchant(r), authority(s), user(r), badge_mint(w),
user_badge_ata(w), token_2022_program, ata_program, system_program, rent]`.

`badge_mint` PDA = `[b"badge", merchant, tier]` (one soulbound mint per merchant-tier;
every user who reaches that tier gets 1). Steps (all CPI to Token-2022 = `TokenzQd…`):
1. If `badge_mint` is empty: `create_account` sized for a mint + the
   `NonTransferable` extension (`ExtensionType::NonTransferable` → use
   `get_account_len_with_extensions`), owner = Token-2022.
2. CPI `InitializeNonTransferableMint(badge_mint)` — **must run before** InitializeMint2.
3. CPI `InitializeMint2(badge_mint, decimals=0, mint_authority=merchant_pda)`.
4. CPI `create_associated_token_account_idempotent(user_badge_ata, user, badge_mint,
   token_2022_program)`.
5. CPI `MintTo(badge_mint → user_badge_ata, amount=1)` signed by the merchant PDA.
Guard: require `UserBalance.tier >= tier` (can't mint a badge you haven't earned).

## Why non-transferable is the right primitive
A loyalty *achievement* that could be sold would be meaningless. Token-2022's
`NonTransferable` extension enforces soulbound-ness at the token-program level, so
the badge is a portable, wallet-visible, composable proof of status that other dApps
can gate perks on — while remaining un-sellable.

## Testing plan (must pass before it ships)
- `solana-program-test` with the SPL Token-2022 program loaded (`add_program`);
  assert: badge mint has the NonTransferable extension, user ATA balance == 1, and a
  transfer attempt fails with the non-transferable error.
- Host tests for the extension account-length + PDA derivation math.

## Effort / risk
~half a day: extension init ordering and account sizing are the fiddly parts;
everything else mirrors the existing PDA + CPI patterns already in `processor.rs`.
The Token-2022 extension semantics used here are well understood.
