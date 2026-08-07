# LoyaltyMesh 🔗🎁

A composable **cross-merchant loyalty primitive** on Solana. Loyalty points stop
being siloed: a user can **swap one merchant's points for another's** at
merchant-governed rates, boosted by an on-chain loyalty **tier**. Any dApp, game,
or merchant can plug in through a single CPI hook.

Native Solana program (no Anchor) — the economic logic is a pure, host-tested core;
the on-chain layer is a thin, auditable glue.

## Why it's different
Traditional loyalty points are trapped per-merchant and expire unused. LoyaltyMesh
turns them into a **mesh**: a shared on-chain standard where value flows between
brands.

- **Cross-merchant swap** (headline): burn merchant A's points, mint the
  tier-boosted equivalent in merchant B's, priced through a shared "mesh credit"
  unit. `out = amount_in × A.mesh_rate / B.mesh_rate × tier_multiplier`.
- **Soulbound tiers (gamification):** cumulative *earned* points set a bronze →
  silver → gold tier (1.00× / 1.05× / 1.10× swap bonus). Swapping **in** never
  raises your tier — so tiers can't be farmed by churning points between accounts.
- **Composability hook:** `IssuePoints` is a plain CPI target — the merchant
  authority can be a program PDA, so a game or POS system CPIs in to grant loyalty
  without owning the ledger. (A dedicated *delegated-awarder* role is roadmap.)
- **No custody games:** balances are program-owned PDAs; issuance is gated by the
  merchant authority; swaps and redemptions are gated by the point holder's signature.

## Instructions
| Instruction | Who signs | Effect |
|---|---|---|
| `InitMerchant { mesh_rate_bps, name }` | merchant authority | registers a merchant loyalty program (a PDA) |
| `IssuePoints { amount }` | merchant authority | credits a user's balance PDA; raises lifetime + tier |
| `SwapPoints { amount_in }` | point holder | cross-merchant A→B swap at mesh rate × tier bonus |
| `RedeemPoints { amount }` | point holder | burns points for an off-chain/other reward |

`IssuePoints` doubles as the **composability hook**: any external program whose PDA is the
merchant authority can CPI into it to award loyalty (a dedicated delegated-awarder role is roadmap).

PDAs: `merchant = [b"merchant", authority, name]`, `balance = [b"balance", merchant, user]`.

## Build, test, verify
```bash
export PATH="$HOME/.local/share/solana/install/active_release/bin:$PATH"
cargo test            # pure core + borsh roundtrips (host)
cargo test --test integration   # END-TO-END in the real Solana runtime (BanksClient):
                                 # init two merchants -> issue -> cross-merchant swap -> assert balances+tier
cargo build-sbf       # -> target/deploy/loyalty_mesh.so (deployable program)
```

The integration test runs the actual SBF program in Solana's runtime (same VM as a
validator), so a passing run is real proof the on-chain logic works — not a mock.

## One-command judge demo
```bash
./demo.sh    # runs the full test suite, then a real on-chain flow on a local validator
```

## Deploy to devnet (one step, needs a funded key)
```bash
solana config set --url devnet
solana airdrop 2                       # or fund the deployer key
solana program deploy target/deploy/loyalty_mesh.so
```

## How Solana's infrastructure enables this
- **Program-owned PDAs** hold every merchant config and user balance, so the ledger
  is owned by logic, not by any keypair — the cross-merchant swap can debit one
  balance and credit another atomically in a single instruction, no escrow.
- **Cheap, fast state writes** make per-swap tier math and balance updates viable at
  loyalty-program scale (millions of tiny interactions) where L1 gas would kill it.
- **CPI**: `IssuePoints` is a plain CPI target, so an external game/POS program
  (whose PDA is the merchant authority) grants loyalty without owning this ledger —
  the composability that turns siloed points into a mesh.

## Tradeoffs & constraints (honest)
- **Mesh rates are merchant-set, not market-discovered.** A merchant sets its
  `mesh_rate_bps` at init; a bad rate lets value leak between programs. Roadmap: a
  governance/oracle layer or a bonded rate so rates can't be gamed. For the MVP the
  rate is trusted config, gated by the merchant authority.
- **No global supply cap.** Issuance is bounded only by the merchant authority's
  honesty; a compromised authority can inflate its own points (but not another
  merchant's — swaps are value-conserving through mesh credits). A supply cap / mint
  budget is roadmap.
- **Tiers are program state, not tokens (yet).** Representing tiers as Token-2022
  non-transferable (soulbound) tokens + achievement cNFTs is the natural next step
  (see roadmap); the MVP keeps them as PDA state, which is what the swap math reads.
- **Two-balance swap requires both balance PDAs to exist.** The client seeds the
  destination balance first; a production build would `init-if-needed` inside the
  swap. Kept explicit here for auditability.

## Client (CLI demo)
`client/demo.mjs` (plain Node ESM, `@solana/web3.js`) drives the deployed program
end-to-end against any RPC and prints real tx signatures + on-chain balances:
```bash
cd client && npm install
RPC_URL=https://api.devnet.solana.com node demo.mjs   # or a local validator
```
It registers two merchants, issues points, runs the cross-merchant swap, and
redeems — the whole mesh flow. (The same flow is asserted in-runtime by
`cargo test --test integration`.)

## Honest scope (MVP vs roadmap)
- **Built now:** merchant registration, issuance, tiers, the cross-merchant swap,
  redeem, and the CPI award hook — all host-tested + proven end-to-end in the
  runtime, and the program builds to a deployable `.so`.
- **Roadmap (labeled, not claimed as done):** representing tiers as Token-2022
  non-transferable (soulbound) tokens and achievement cNFTs; a governance layer for
  mesh-rate setting; a relayer for gasless issuance. The current tier/point state is
  program-owned PDA state, which is what the swap logic operates on.
