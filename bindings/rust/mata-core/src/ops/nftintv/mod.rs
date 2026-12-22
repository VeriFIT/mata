//! Operations on interval NFTs. Symbol-aware algorithms run on the explicit NFT implementation after numbering
//! the elementary alphabet classes; jumps are split into singleton classes whenever an operation can unwind them.

pub mod builder;
pub mod composition;
mod identity_composition;
pub mod inclusion;
pub mod partition;
pub mod product;
pub mod projection;
pub mod reduce;
pub mod structural;
pub mod word;
