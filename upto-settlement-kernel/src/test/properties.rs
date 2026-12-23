//! Properties of `settle` over random amounts and ledgers.

use super::{fixture_in, SettlementTerms};
use proptest::prelude::*;
use soroban_sdk::{testutils::EnvTestConfig, testutils::Ledger as _, Env};

/// What `fixture_in` mints to the payer.
const BALANCE: i128 = 200_000;

/// Ordinary amounts, the values around zero and the whole range of `i128`.
fn amount() -> impl Strategy<Value = i128> {
    prop_oneof![6 => 1..=250_000_i128, 2 => -2..=2_i128, 1 => any::<i128>()]
}

/// An actual amount next to the maximum half of the time, else unrelated to it.
fn maximum_and_actual() -> impl Strategy<Value = (i128, i128)> {
    amount().prop_flat_map(|maximum| {
        let near = (-2..=2_i128).prop_map(move |offset| maximum.saturating_add(offset));
        (Just(maximum), prop_oneof![near, amount()])
    })
}

/// How far the deadline is from the ledger it probes: mostly right next to it.
fn deadline_offset() -> impl Strategy<Value = i64> {
    prop_oneof![4 => -2..=2_i64, 1 => -100..=1_000_000_i64]
}

proptest! {
    /// Settles exactly when the amounts, the window and the balance allow it.
    /// Then exactly the actual amount moves; otherwise nothing changes.
    #[test]
    fn settles_the_actual_amount_or_changes_nothing(
        (max_amount, actual_amount) in maximum_and_actual(),
        sequence in 100..=1_000_u32,
        valid_after_offset in -3..=1_i64,
        deadline_near_limit in prop::bool::weighted(0.2),
        deadline_offset in deadline_offset(),
    ) {
        let env = Env::new_with_config(EnvTestConfig {
            capture_snapshot_at_drop: false,
        });
        env.ledger().set_sequence_number(sequence);
        let limit = env.ledger().max_live_until_ledger();
        let f = fixture_in(env);
        let deadline_base = if deadline_near_limit { limit } else { sequence };
        let terms = SettlementTerms {
            max_amount,
            valid_after_ledger: (i64::from(sequence) + valid_after_offset) as u32,
            deadline_ledger: (i64::from(deadline_base) + deadline_offset) as u32,
            ..f.terms()
        };

        let settled = f.client().try_settle(&terms, &actual_amount).is_ok();

        let allowed = 0 < actual_amount
            && actual_amount <= max_amount
            && actual_amount <= BALANCE
            && terms.valid_after_ledger <= sequence
            && sequence <= terms.deadline_ledger
            && terms.deadline_ledger <= limit;
        prop_assert_eq!(settled, allowed);
        let (moved, allowance) = if settled {
            (actual_amount, max_amount - actual_amount)
        } else {
            (0, 0)
        };
        prop_assert_eq!(f.token().balance(&f.payer), BALANCE - moved);
        prop_assert_eq!(f.token().balance(&f.pay_to), moved);
        prop_assert_eq!(f.token().balance(&f.kernel), 0);
        prop_assert_eq!(f.token().allowance(&f.payer, &f.kernel), allowance);
    }
}
