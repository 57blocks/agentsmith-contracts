# AgentSmith Soroban contracts

Soroban contracts for the Stellar x402 `upto` payment scheme, used by the
[AgentSmith x402 facilitator](https://github.com/57blocks/agentsmith-oss) and `agentsmith-x402-sdk`.

> [!WARNING]
> **These contracts have not been audited.** They move user funds. The ABI is experimental and
> may change in a new deployment. Review the code yourself before relying on it, and report
> vulnerabilities as described in [SECURITY.md](SECURITY.md).

## What the kernel does

In x402 `upto`, a buyer authorizes a **maximum** charge, the service runs, and the facilitator then
settles the **actual** amount, which may be lower. `upto-settlement-kernel` enforces that on chain:

- the buyer signs the settlement terms once, including the maximum;
- the facilitator named in those terms signs the actual amount;
- the contract checks both and moves the actual amount of a SEP-41 token directly from the buyer to
  the recipient, in one atomic invocation.

The contract is stateless. It has no owner, admin, upgrade, pause, withdrawal, arbitrary-call or
storage interface, and it never holds funds. A new version is a new deployment at a new contract
ID.

## Deployments

The networks run different versions. Testnet runs `two-boundary-v3`, built at source commit `c0f47b4`;
pubnet runs `two-boundary-v2`, built at `dccd19c`. Clients written for one cannot call the other.

| Network           | Contract ID                                                | WASM SHA-256                                                       |
| ----------------- | ---------------------------------------------------------- | ------------------------------------------------------------------ |
| `stellar:pubnet`  | `CCV4RALFBEE2QLKPK6H5ZX24CYMKIFN3723J5J4TMDEFWAFLELGYODNI` | `ba832b45c0ac604f3aabca40203099556235da24c45e76fdb3bb56dc239de916` |
| `stellar:testnet` | `CBXO4ZUEM7LIQVGMEEQULBVKDS2ATLH3RNCDOLKD3GY7GTTI3KUHXUCZ` | `f2f5f6d5d8c24a6cb959b36bc6f48ace2818584e46de0812e2cde395f3b2dfb3` |

Deployment details, verification evidence and deprecated contract IDs are in
[`deployments/`](deployments/). Use only the contract IDs above, with one exception:
`agentsmith-x402-sdk` does not support `two-boundary-v3` yet and still uses the previous testnet
contract, `CBB7WCIQOBOJ4G7JUPVOA3RI553HBSYQ3GLBJ25X7W7S7MRJIGVCXRE3`.

## Interface

This section describes the current source, which testnet runs. The pubnet contract is older: its
`SettlementTerms` has no `payment_id`, it emits no `Settled` event, it does not have error codes 7
and 8, and it does not clear the allowance after a settlement. See the [changelog](CHANGELOG.md).

### `settle(terms: SettlementTerms, actual_amount: i128)`

Validates the terms, checks both authorizations, then:

1. calls `approve(payer, kernel, max_amount, deadline_ledger)` on `asset`;
2. calls `transfer_from(kernel, payer, pay_to, actual_amount)` on `asset`;
3. calls `approve(payer, kernel, 0, deadline_ledger)` on `asset`, so no allowance is left.

If anything fails, the whole invocation reverts, including the approvals. Nothing is returned.
The token emits its usual `approve` and `transfer` events, and the kernel emits one `Settled`
event.

### `Settled` event

| Part   | Fields                                                  |
| ------ | ------------------------------------------------------- |
| Topics | `"settled"`, `payer`, `facilitator`, `payment_id`       |
| Data   | map of `asset`, `pay_to`, `actual_amount`, `max_amount` |

A `Settled` event alone does not prove that a payment was received. The kernel trusts `asset`, so a
token contract that moves nothing still produces the event. Before you count it as a payment, check
that the event comes from a kernel contract ID you trust, and that `facilitator` and `asset` are the
ones you expect.

### `SettlementTerms`

| Field                | Type         | Meaning                                                                          |
| -------------------- | ------------ | -------------------------------------------------------------------------------- |
| `payer`              | `Address`    | The buyer whose tokens are spent.                                                |
| `asset`              | `Address`    | The SEP-41 token contract.                                                       |
| `pay_to`             | `Address`    | The recipient.                                                                   |
| `facilitator`        | `Address`    | The only address that may choose the actual amount.                              |
| `max_amount`         | `i128`       | The most that can be settled, in the token's atomic units. Must be positive.     |
| `valid_after_ledger` | `u32`        | Settlement is refused before this ledger.                                        |
| `deadline_ledger`    | `u32`        | Settlement is refused after this ledger; the approval also expires here.         |
| `payment_id`         | `BytesN<32>` | Identifies the payment. Chosen by the buyer's client; not checked by the kernel. |

### Authorization

The transaction must carry two authorization entries:

```text
payer:        settle(terms)                         ← signs the terms, not the actual amount
              ├─ asset.approve(payer, kernel, max_amount, deadline_ledger)
              └─ asset.approve(payer, kernel, 0, deadline_ledger)
facilitator:  settle(terms, actual_amount)          ← signs the exact amount
```

The payer's entry must include both nested `approve` calls. An allowance the payer granted earlier
does not replace them.

### Errors

| Code | Name                    | When                                                                                  |
| ---- | ----------------------- | ------------------------------------------------------------------------------------- |
| 1    | `InvalidMaximum`        | `max_amount` is zero or negative.                                                     |
| 2    | `InvalidActualAmount`   | `actual_amount` is zero or negative.                                                  |
| 3    | `ExceedsMaximum`        | `actual_amount` is greater than `max_amount`.                                         |
| 4    | `Expired`               | The current ledger is after `deadline_ledger`.                                        |
| 5    | `NotYetValid`           | The current ledger is before `valid_after_ledger`.                                    |
| 6    | `InvalidValidityWindow` | `valid_after_ledger` is after `deadline_ledger`.                                      |
| 7    | `DeadlineTooFar`        | `deadline_ledger` is later than the longest allowance expiry the network accepts now. |
| 8    | `InvalidPayee`          | `pay_to` is the kernel itself, which could never pay the tokens out.                  |

A missing or wrong authorization fails with the host's authorization error.

## Notes

- `max_amount` caps one authorization, not all authorizations with the same terms. Separately
  signed authorizations can each settle up to that maximum.
- The kernel does not enforce that a `payment_id` is used once. A buyer's client must pick 32 random
  bytes for each payment and keep them when it signs that payment again. A facilitator must refuse a
  second settlement with the same `payer`, `pay_to` and `payment_id`.
- `settle` leaves the kernel no allowance. This also removes any allowance the buyer already granted
  the kernel, because SEP-41 `approve` sets rather than adds.
- Zero-value settlements are rejected. A facilitator that closes a zero charge without an on-chain
  transaction must enforce single use itself.
- The kernel trusts `asset`: any contract the payer named is called as a SEP-41 token. A
  facilitator must check `asset` and `pay_to` against the payment requirements it accepted, and
  `asset` against the tokens it supports, before it signs the actual amount.

## Repository layout

| Path                      | Contents                                                                                   |
| ------------------------- | ------------------------------------------------------------------------------------------ |
| `upto-settlement-kernel/` | The kernel and its tests.                                                                  |
| `e2e-simple-account/`     | A minimal contract account used only by integration tests. Never deploy it to hold funds. |
| `deployments/`            | One record per network: contract IDs, WASM hashes, source commits and verification.        |

## Development

Requirements: the Rust toolchain pinned in `rust-toolchain.toml` (installed by `rustup`
automatically) and the [Stellar CLI](https://developers.stellar.org/docs/tools/cli) 30 or later,
which soroban-sdk 30 requires to build a contract. Use exactly 30.1.0 to reproduce a build.

```sh
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
stellar contract build --package upto-settlement-kernel
```

To measure the kernel's test coverage, install
[`cargo-llvm-cov`](https://github.com/taiki-e/cargo-llvm-cov) and run:

```sh
cargo llvm-cov --package upto-settlement-kernel
```

The build writes `target/wasm32v1-none/release/upto_settlement_kernel.wasm`. The checked-in
`Cargo.lock` and toolchain pin keep builds reproducible with the same CLI version: the CLI writes
its version into the WASM, so another version gives a different hash. To compare a build with a
deployed contract, see [Verify a deployment](#verify-a-deployment).

### Verify a deployment

Build at the source commit of the deployment, fetch the deployed WASM and compare the hashes. The two
networks run different versions, which are built in different ways.

Testnet, built with Stellar CLI 30.1.0. Both hashes should be
`f2f5f6d5d8c24a6cb959b36bc6f48ace2818584e46de0812e2cde395f3b2dfb3`:

```sh
git checkout c0f47b4
stellar contract build --package upto-settlement-kernel
shasum -a 256 target/wasm32v1-none/release/upto_settlement_kernel.wasm

stellar contract fetch --network testnet \
  --id CBXO4ZUEM7LIQVGMEEQULBVKDS2ATLH3RNCDOLKD3GY7GTTI3KUHXUCZ --out-file deployed-testnet.wasm
shasum -a 256 deployed-testnet.wasm
```

Pubnet, a plain `cargo` build: `stellar contract build` with CLI 30 also optimizes the WASM and adds
the CLI version, so its hash does not match. Both hashes should be
`ba832b45c0ac604f3aabca40203099556235da24c45e76fdb3bb56dc239de916`:

```sh
git checkout dccd19c
CARGO_BUILD_RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src=" \
  cargo rustc --manifest-path=upto-settlement-kernel/Cargo.toml --crate-type=cdylib \
  --target=wasm32v1-none --release
shasum -a 256 target/wasm32v1-none/release/upto_settlement_kernel.wasm

# the CLI has no default mainnet RPC, so pass one
stellar contract fetch \
  --rpc-url "$MAINNET_RPC_URL" \
  --network-passphrase "Public Global Stellar Network ; September 2015" \
  --id CCV4RALFBEE2QLKPK6H5ZX24CYMKIFN3723J5J4TMDEFWAFLELGYODNI --out-file deployed.wasm
shasum -a 256 deployed.wasm
```

`MAINNET_RPC_URL` is any Stellar mainnet RPC endpoint; see the
[RPC providers](https://developers.stellar.org/docs/data/apis/rpc/providers) list.

### Record a deployment

After a deployment, update `deployments/<network>.json` in the same pull request that announces the
new contract ID. Record the contract ID, WASM hash, source commit, deployer, and the hash and ledger
of both the install and the deploy transaction. Move the previous deployment to `history`.

## Security

Not audited. See [SECURITY.md](SECURITY.md) to report a vulnerability.

## License

Licensed under the [Apache License, Version 2.0](LICENSE). Copyright 2026 57Blocks; see
[NOTICE](NOTICE).
