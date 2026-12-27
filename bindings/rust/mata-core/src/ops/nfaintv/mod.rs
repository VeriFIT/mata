//! Operations on interval NFAs, sharing explicit NFA algorithms through [`crate::nfaintv::AlphabetPartition`].

pub mod abstraction;
pub(crate) mod antichain;
pub mod builder;
pub mod determinize;
pub(crate) mod hkc;
pub mod inclusion;
pub mod print;
pub mod product;
pub mod reduce;
pub mod structural;
pub(crate) mod universal;
pub mod word;

pub use crate::ops::product::ProductFinalStateCondition;
pub use abstraction::*;
pub use builder::*;
pub use determinize::*;
pub use inclusion::*;
pub use print::*;
pub use product::*;
pub use reduce::*;
pub use structural::*;
pub use word::*;
