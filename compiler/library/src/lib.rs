//! The modules of the standard library of CPython that the compiler compiles
//! from their Python, and the join that gives them the types of their stubs.

mod typed;

pub use typed::{Error, Typed, typed};
