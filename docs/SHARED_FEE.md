# `shared::fee` reference

`shared/fee.rs` provides the fee calculation helpers shared across Refract contracts. All amounts use **1e7 fixed-point** (the Stellar USDC convention) and calculations use checked integer math — no floating point.

> For how fees fit into the wider accounting and guardian model, see [`accounting-and-guardians.md`](./accounting-and-guardians.md).

## Public functions

### `compute_fee(amount: i128, fee_bps: u32) -> i128`

Calculates the fee owed on `amount` at `fee_bps` basis points (1 bps = 0.01%).

- `amount` — gross amount in 1e7 fixed-point units.
- `fee_bps` — fee rate in basis points (e.g. `250` = 2.5%).
- **Returns** the fee in the same 1e7 fixed-point units as `amount`.

### `net_after_fee(amount: i128, fee_bps: u32) -> i128`

Returns the amount remaining after deducting the fee computed by `compute_fee`.

- `amount` — gross amount in 1e7 fixed-point units.
- `fee_bps` — fee rate in basis points.
- **Returns** the net amount in 1e7 fixed-point units.

### `split_fee(amount: i128, fee_bps: u32) -> (i128, i128)`

Splits `amount` into the fee and the net remainder in a single call.

- `amount` — gross amount in 1e7 fixed-point units.
- `fee_bps` — fee rate in basis points.
- **Returns** a tuple `(fee, net)` in 1e7 fixed-point units.

## Units

| Quantity | Unit |
|---|---|
| `amount`, `fee`, `net` | 1e7 fixed-point (USDC convention) |
| `fee_bps` | basis points (1/100 of a percent) |
