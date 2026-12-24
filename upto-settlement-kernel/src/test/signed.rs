//! Settlements authorized by real Ed25519 signatures of contract accounts,
//! checked by the host instead of the authorization mocks.

extern crate std;

use super::{fixture, Fixture, SettlementTerms};
use core::{cell::Cell, ops::Deref};
use e2e_simple_account::E2eSimpleAccount;
use ed25519_dalek::{Signer, SigningKey};
use soroban_sdk::{
    token::StellarAssetClient,
    xdr::{
        Hash, HashIdPreimage, HashIdPreimageSorobanAuthorization, InvokeContractArgs, Limits,
        ScBytes, ScSymbol, ScVal, SorobanAddressCredentials, SorobanAuthorizationEntry,
        SorobanAuthorizedFunction, SorobanAuthorizedInvocation, SorobanCredentials, WriteXdr,
    },
    Address, Bytes, BytesN, Env, IntoVal, TryFromVal, Val, Vec,
};

pub struct SignedFixture {
    fixture: Fixture,
    payer_key: SigningKey,
    facilitator_key: SigningKey,
    facilitator_nonce: Cell<i64>,
}

impl Deref for SignedFixture {
    type Target = Fixture;

    fn deref(&self) -> &Fixture {
        &self.fixture
    }
}

/// `fixture()` with contract accounts as payer and facilitator.
pub fn signed_fixture() -> SignedFixture {
    let mut fixture = fixture();
    let payer_key = SigningKey::from_bytes(&[7; 32]);
    let facilitator_key = SigningKey::from_bytes(&[8; 32]);
    fixture.payer = register_account(&fixture.env, &payer_key);
    fixture.facilitator = register_account(&fixture.env, &facilitator_key);
    StellarAssetClient::new(&fixture.env, &fixture.asset).mint(&fixture.payer, &200_000);
    SignedFixture {
        fixture,
        payer_key,
        facilitator_key,
        facilitator_nonce: Cell::new(1_000),
    }
}

impl SignedFixture {
    /// Installs exactly the payer's and the facilitator's signed entries,
    /// replacing whatever was authorized before. The facilitator always signs
    /// with a new nonce, so only a reused `payer_nonce` can be a replay.
    pub fn sign_settlement(&self, terms: &SettlementTerms, actual_amount: i128, payer_nonce: i64) {
        self.sign_settlement_with(&self.payer_key, terms, actual_amount, payer_nonce);
    }

    /// As `sign_settlement`, with the payer's entry signed by `payer_key`.
    pub fn sign_settlement_with(
        &self,
        payer_key: &SigningKey,
        terms: &SettlementTerms,
        actual_amount: i128,
        payer_nonce: i64,
    ) {
        let env = &self.env;
        let facilitator_nonce = self.facilitator_nonce.get();
        self.facilitator_nonce.set(facilitator_nonce + 1);
        let approvals = [terms.max_amount, 0].map(|amount| {
            invocation(
                env,
                &self.asset,
                "approve",
                (
                    self.payer.clone(),
                    self.kernel.clone(),
                    amount,
                    terms.deadline_ledger,
                )
                    .into_val(env),
                std::vec![],
            )
        });
        let payer = invocation(
            env,
            &self.kernel,
            "settle",
            (terms.clone(),).into_val(env),
            approvals.into(),
        );
        let facilitator = invocation(
            env,
            &self.kernel,
            "settle",
            (terms.clone(), actual_amount).into_val(env),
            std::vec![],
        );
        let expiration = terms.deadline_ledger;
        env.set_auths(&[
            signed_entry(
                env,
                payer_key,
                &self.payer,
                (payer_nonce, expiration),
                payer,
            ),
            signed_entry(
                env,
                &self.facilitator_key,
                &self.facilitator,
                (facilitator_nonce, expiration),
                facilitator,
            ),
        ]);
    }
}

fn register_account(env: &Env, key: &SigningKey) -> Address {
    let owner = BytesN::from_array(env, key.verifying_key().as_bytes());
    env.register(E2eSimpleAccount, (owner,))
}

fn invocation(
    env: &Env,
    contract: &Address,
    function: &str,
    args: Vec<Val>,
    sub_invocations: std::vec::Vec<SorobanAuthorizedInvocation>,
) -> SorobanAuthorizedInvocation {
    let args: std::vec::Vec<ScVal> = args
        .iter()
        .map(|arg| ScVal::try_from_val(env, &arg).unwrap())
        .collect();
    SorobanAuthorizedInvocation {
        function: SorobanAuthorizedFunction::ContractFn(InvokeContractArgs {
            contract_address: contract.into(),
            function_name: ScSymbol(function.try_into().unwrap()),
            args: args.try_into().unwrap(),
        }),
        sub_invocations: sub_invocations.try_into().unwrap(),
    }
}

fn signed_entry(
    env: &Env,
    key: &SigningKey,
    account: &Address,
    (nonce, signature_expiration_ledger): (i64, u32),
    root_invocation: SorobanAuthorizedInvocation,
) -> SorobanAuthorizationEntry {
    let preimage = HashIdPreimage::SorobanAuthorization(HashIdPreimageSorobanAuthorization {
        network_id: Hash(env.ledger().network_id().to_array()),
        nonce,
        signature_expiration_ledger,
        invocation: root_invocation.clone(),
    });
    let preimage = Bytes::from_slice(env, &preimage.to_xdr(Limits::none()).unwrap());
    let payload = env.crypto().sha256(&preimage).to_array();
    let signature = key.sign(&payload).to_bytes().to_vec();
    SorobanAuthorizationEntry {
        credentials: SorobanCredentials::Address(SorobanAddressCredentials {
            address: account.into(),
            nonce,
            signature_expiration_ledger,
            signature: ScVal::Bytes(ScBytes(signature.try_into().unwrap())),
        }),
        root_invocation,
    }
}
