//! Pure LoyaltyMesh business logic — NO solana-program dependency, so it compiles
//! and host-tests with a plain `cargo test`. The on-chain processor calls these
//! exact functions, so the tests exercise the real economic logic.
//!
//! Everything is deterministic and uses checked/`u128` arithmetic: a swap can
//! never mint value out of thin air or overflow.

/// Cumulative points earned to reach each loyalty tier.
pub const TIER_SILVER_THRESHOLD: u64 = 10_000;
pub const TIER_GOLD_THRESHOLD: u64 = 50_000;

/// Basis-point denominator (100% = 10_000 bps).
pub const BPS: u64 = 10_000;

/// Loyalty tier from lifetime points earned. 0 = bronze, 1 = silver, 2 = gold.
pub fn tier_for(lifetime_earned: u64) -> u8 {
    if lifetime_earned >= TIER_GOLD_THRESHOLD {
        2
    } else if lifetime_earned >= TIER_SILVER_THRESHOLD {
        1
    } else {
        0
    }
}

/// Swap bonus multiplier (in bps) granted by a tier — the loyalty perk: higher
/// tiers get a better cross-merchant swap rate. Bronze 1.00x, silver 1.05x, gold 1.10x.
pub fn tier_multiplier_bps(tier: u8) -> u64 {
    match tier {
        2 => 11_000,
        1 => 10_500,
        _ => 10_000,
    }
}

/// The headline op: convert `amount_in` of merchant A's points into merchant B's
/// points, priced through a shared "mesh credit" unit and boosted by the holder's
/// tier multiplier.
///
/// Each merchant sets `mesh_rate_bps` = how many mesh credits one of its points is
/// worth (×10_000). Value is conserved through mesh credits:
///   out = amount_in * from_mesh_rate_bps / to_mesh_rate_bps * tier_mult / 10_000
///
/// Returns `None` on any zero input or arithmetic overflow (fail-closed).
pub fn compute_swap_out(
    amount_in: u64,
    from_mesh_rate_bps: u64,
    to_mesh_rate_bps: u64,
    tier_mult_bps: u64,
) -> Option<u64> {
    if amount_in == 0 || from_mesh_rate_bps == 0 || to_mesh_rate_bps == 0 || tier_mult_bps == 0 {
        return None;
    }
    // mesh value of the input, scaled by 10_000 (the from_bps scale)
    let mesh = (amount_in as u128).checked_mul(from_mesh_rate_bps as u128)?;
    // base output in B points (the 10_000 scales cancel between from and to)
    let base_out = mesh.checked_div(to_mesh_rate_bps as u128)?;
    // apply the tier bonus
    let boosted = base_out
        .checked_mul(tier_mult_bps as u128)?
        .checked_div(BPS as u128)?;
    u64::try_from(boosted).ok()
}

/// Credit `amount` of freshly issued points to a balance and its lifetime total,
/// returning the new `(balance, lifetime_earned, tier)`. Fail-closed on overflow.
pub fn apply_issue(
    balance: u64,
    lifetime_earned: u64,
    amount: u64,
) -> Option<(u64, u64, u8)> {
    if amount == 0 {
        return None;
    }
    let new_balance = balance.checked_add(amount)?;
    let new_lifetime = lifetime_earned.checked_add(amount)?;
    Some((new_balance, new_lifetime, tier_for(new_lifetime)))
}

/// Burn `amount` from a balance for a redemption. Lifetime/tier are untouched
/// (redeeming what you earned doesn't lower your loyalty status). Fail-closed on
/// zero or insufficient balance.
pub fn apply_redeem(balance: u64, amount: u64) -> Option<u64> {
    if amount == 0 {
        return None;
    }
    balance.checked_sub(amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redeem_burns_without_touching_tier() {
        assert_eq!(apply_redeem(1_000, 400), Some(600));
        assert_eq!(apply_redeem(1_000, 0), None); // zero rejected
        assert_eq!(apply_redeem(100, 101), None); // insufficient rejected
    }

    #[test]
    fn tiers_have_correct_boundaries() {
        assert_eq!(tier_for(0), 0);
        assert_eq!(tier_for(TIER_SILVER_THRESHOLD - 1), 0);
        assert_eq!(tier_for(TIER_SILVER_THRESHOLD), 1);
        assert_eq!(tier_for(TIER_GOLD_THRESHOLD - 1), 1);
        assert_eq!(tier_for(TIER_GOLD_THRESHOLD), 2);
        assert_eq!(tier_multiplier_bps(0), 10_000);
        assert_eq!(tier_multiplier_bps(1), 10_500);
        assert_eq!(tier_multiplier_bps(2), 11_000);
    }

    #[test]
    fn equal_rates_bronze_is_identity() {
        // Same mesh rate, no tier bonus -> you get exactly what you put in.
        assert_eq!(compute_swap_out(1_000, 10_000, 10_000, 10_000), Some(1_000));
    }

    #[test]
    fn gold_tier_adds_ten_percent() {
        assert_eq!(compute_swap_out(1_000, 10_000, 10_000, 11_000), Some(1_100));
    }

    #[test]
    fn cross_rate_converts_value() {
        // A points worth 2 mesh each, B points worth 1 mesh each -> 1 A = 2 B.
        assert_eq!(compute_swap_out(100, 20_000, 10_000, 10_000), Some(200));
        // reverse: A worth 1, B worth 2 -> 100 A = 50 B.
        assert_eq!(compute_swap_out(100, 10_000, 20_000, 10_000), Some(50));
    }

    #[test]
    fn zero_and_overflow_fail_closed() {
        assert_eq!(compute_swap_out(0, 10_000, 10_000, 10_000), None);
        assert_eq!(compute_swap_out(100, 0, 10_000, 10_000), None);
        assert_eq!(compute_swap_out(100, 10_000, 0, 10_000), None);
        assert_eq!(compute_swap_out(100, 10_000, 10_000, 0), None);
        // huge inputs must not panic; u128 intermediates + try_from guard.
        assert!(compute_swap_out(u64::MAX, u64::MAX, 1, 11_000).is_none());
    }

    #[test]
    fn issue_updates_balance_lifetime_and_tier() {
        // cross the silver threshold in one issue
        let (bal, life, tier) = apply_issue(0, 9_999, 5).unwrap();
        assert_eq!(bal, 5);
        assert_eq!(life, 10_004);
        assert_eq!(tier, 1);
        assert_eq!(apply_issue(0, 0, 0), None); // zero rejected
        assert_eq!(apply_issue(u64::MAX, 0, 1), None); // overflow rejected
    }
}
