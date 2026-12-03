//! The pure domain model of `PortFriendLio`.
//!
//! Everything here is deterministic and free of I/O: no database, no network, no clock (the
//! current date is always a parameter). That keeps the money maths unit-testable with exact
//! expected values ([ADR-0008](../../../docs/adr/0008-exact-decimal-money.md)).
//!
//! - [`money`]: currencies, amounts, prices and (fractional) quantities on exact decimals.
//! - [`isin`]: ISIN parsing with checksum validation.
//! - [`weights`]: portfolio weights (cash included) that sum to exactly 100 %, trade sizes and
//!   sell fractions.
//! - [`sizing`]: suggested orders for followers (PRODUCT §9).
//! - [`display`]: rounding for display only, kept apart from the maths.
//! - [`import`]: validation of trade lines extracted by the AI reader (ADR-0021, lock 2).
//!
//! Amounts, prices and quantities are sensitive: their `Debug` output is redacted and they have
//! no `Display`, so they can't leak into logs by accident
//! ([ADR-0018](../../../docs/adr/0018-observability-opentelemetry.md)).

// Money never touches binary floating point.
#![deny(clippy::float_arithmetic)]

mod apportion;
mod decimal;

pub mod display;
pub mod import;
pub mod isin;
pub mod money;
pub mod sizing;
pub mod weights;

pub use import::{ExtractedLine, LineIssue, TradeSide, ValidatedLine, ValidationContext};
pub use isin::{Isin, IsinError};
pub use money::{Amount, Currency, MoneyError, Price, Quantity, UnknownCurrency};
pub use sizing::{
    BuySuggestion, FRACTIONAL_SHARE_SCALE, SellShares, SellSuggestion, SizingError, suggest_buy,
    suggest_sell,
};
pub use weights::{
    Holding, LineFraction, PercentageError, PortfolioWeights, PositionWeight, WEIGHT_SCALE, Weight,
    WeightError, portfolio_value, portfolio_weights, sell_fraction, trade_size,
};
