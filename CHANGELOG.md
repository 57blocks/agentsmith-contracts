# Changelog

## upto-settlement-kernel

### two-boundary-v3 — testnet

Deployed on testnet (`CBXO4ZUE…XUCZ`) from source commit `c0f47b4`; WASM hash `f2f5f6d5…dfb3`. Not
deployed on pubnet. **The ABI changes:** `SettlementTerms` has a new required field, so clients written
for `two-boundary-v2` cannot call this version, and signatures made for one cannot be used with the
other.

- `SettlementTerms` has a new field `payment_id` (`BytesN<32>`), chosen by the buyer's client and
  covered by the payer's signature. It lets a facilitator recognise two authorizations for the same
  payment. The kernel does not store it or check that it is used once.
- A successful `settle` emits a `Settled` event with the payer, facilitator, `payment_id`, asset,
  recipient, actual amount and maximum.
- `settle` clears the kernel's allowance after the transfer, with a second nested
  `approve(payer, kernel, 0, deadline_ledger)`. **The payer's authorization changes:** it must include
  both `approve` calls, or the settlement fails. `two-boundary-v2` leaves the unused part of
  `max_amount` approved until `deadline_ledger`.
- `settle` refuses a `deadline_ledger` past the longest allowance expiry the network accepts
  (`DeadlineTooFar`, 7) instead of failing inside the token's `approve`.
- `settle` refuses the kernel's own address as `pay_to` (`InvalidPayee`, 8), which would lock the
  tokens.
- The README states the facilitator's duty to check `asset` and `pay_to` before signing.
- Built with soroban-sdk 30.1.0 (was 25.3.0), which needs Stellar CLI 30 or later and targets
  protocol 30. Reproducing a build needs exactly CLI 30.1.0. The README gives the
  commands that reproduce the deployed WASM.

### two-boundary-v2 — pubnet

Deployed on pubnet (`CCV4RALF…ODNI`) and, before `two-boundary-v3`, on testnet (`CBB7WCIQ…XRE3`) from source commit
`dccd19c`; WASM hash `ba832b45…e916`.

- One entry point, `settle(terms, actual_amount)`. It approves the kernel for
  `terms.max_amount` until `terms.deadline_ledger` and transfers `actual_amount` from the payer to
  `terms.pay_to` in the same invocation.
- Signatures made for an earlier ABI cannot be reused with this one.
- The facilitator authorizes the full arguments `(terms, actual_amount)`.

### Earlier ABIs

`two-boundary-v1`, `single-deadline-v0` and `valid-after-plus-approval-terms-v0` are deprecated.
Their contract IDs are kept in `deployments/stellar-testnet.json` under `history`. Do not use them.
