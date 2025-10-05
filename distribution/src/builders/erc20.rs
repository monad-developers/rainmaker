use crate::prelude::*;

sol! {
    contract ERC20 {
        function transfer(address to, uint256 amount) external returns (bool);
        function balanceOf(address account) external view returns (uint256);
    }

    // Or a batch contract
    contract ERC20BatchSender {
        function batchTransfer(
            address tokenAddress,
            address[] calldata recipients,
            uint256[] calldata amounts
        ) external;
    }
}

// Decimal converter - handles any token decimal (6, 8, 18, etc.)
fn float_to_token_amount(amount: f64, decimals: u8) -> U256 {
    let decimal_multiplier = U256::from(10).pow(U256::from(decimals));

    let integer_part = amount.floor() as u64;
    let fractional_part = ((amount - integer_part as f64) * 10_f64.powi(decimals as i32)) as u64;

    U256::from(integer_part) * decimal_multiplier + U256::from(fractional_part)
}

// ERC20 Direct transfer builder (one tx per recipient)
pub struct ERC20TransferBuilder {
    pub provider: Box<dyn Provider>,
    pub signer: PrivateKeySigner,
    pub token_address: Address,
    pub recipients: Vec<Address>,
    pub amounts: Vec<f64>,
    pub decimals: u8,
}

#[async_trait]
impl Builder for ERC20TransferBuilder {
    async fn build_transactions(&self, start_nonce_override: Option<u64>) -> Result<Vec<String>> {
        assert!(
            self.recipients.len() == self.amounts.len(),
            "Recipients and amounts must be the same length"
        );

        let starting_nonce = if let Some(start_nonce) = start_nonce_override {
            start_nonce
        } else {
            self.provider
                .get_transaction_count(self.signer.address())
                .await?
        };

        Ok(self
            .recipients
            .par_iter()
            .enumerate()
            .map(|(i, recipient)| {
                let amount_in_tokens = float_to_token_amount(self.amounts[i], self.decimals);

                let mut tx = TxLegacy::default();
                tx.nonce = starting_nonce + i as u64;
                tx.gas_price = 52_000_000_000u128;
                tx.gas_limit = 100_000u64; // ERC20 transfers typically need ~65k gas
                tx.to = TxKind::Call(self.token_address); // Token contract, not recipient
                tx.value = U256::ZERO; // No native currency sent
                tx.input = ERC20::transferCall {
                    to: *recipient,
                    amount: amount_in_tokens,
                }
                .abi_encode()
                .into();
                tx.chain_id = Some(10143);

                let signature = self
                    .signer
                    .sign_transaction_sync(&mut tx)
                    .expect("Failed to sign transaction");
                let signed_tx = tx.into_signed(signature);

                let mut buf = Vec::new();
                signed_tx.rlp_encode(&mut buf);
                format!("0x{}", hex::encode(buf))
            })
            .collect())
    }
}
