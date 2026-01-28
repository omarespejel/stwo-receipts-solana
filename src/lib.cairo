use core::hash::HashStateTrait;
use core::poseidon::PoseidonTrait;

#[executable]
fn main(
    balance: u64,
    salt: u64,
    threshold: u64,
    sibling_0: u64,
    sibling_1: u64,
    path_bit_0: u8,
    path_bit_1: u8,
) -> (felt252, felt252, felt252) {
    assert!(balance >= threshold);
    assert!(path_bit_0 <= 1);
    assert!(path_bit_1 <= 1);

    let balance_felt: felt252 = balance.into();
    let salt_felt: felt252 = salt.into();
    let sibling_0_felt: felt252 = sibling_0.into();
    let sibling_1_felt: felt252 = sibling_1.into();

    let commitment = poseidon2(balance_felt, salt_felt);
    let merkle_root = compute_root(commitment, sibling_0_felt, sibling_1_felt, path_bit_0, path_bit_1);
    let nullifier = poseidon2(balance_felt, (salt + 1).into());

    (commitment, nullifier, merkle_root)
}

fn poseidon2(left: felt252, right: felt252) -> felt252 {
    PoseidonTrait::new().update(left).update(right).finalize()
}

fn compute_root(
    leaf: felt252,
    sibling_0: felt252,
    sibling_1: felt252,
    path_bit_0: u8,
    path_bit_1: u8,
) -> felt252 {
    let h1 = if path_bit_0 == 0 {
        poseidon2(leaf, sibling_0)
    } else {
        poseidon2(sibling_0, leaf)
    };

    if path_bit_1 == 0 {
        poseidon2(h1, sibling_1)
    } else {
        poseidon2(sibling_1, h1)
    }
}
