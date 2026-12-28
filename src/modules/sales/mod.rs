//! Selling at the counter: prices, held carts, checkout, receipts and returns.
//!
//! The server prices every cart. A client only says what and how many.
pub mod cart;
pub mod checkout;
pub mod handlers;
pub mod holds;
pub mod returns;
pub mod wholesale;
