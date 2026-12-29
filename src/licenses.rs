//! The licenses of this program and of the Rust crates in it.
use std::io::{self, Write};

const MINE: &str = include_str!("../LICENSE");
/// Written by the test in licenses/tests.rs.
const OTHERS: &str = include_str!("../THIRD_PARTY.md");

pub fn print() {
    // Whoever reads this may stop halfway.
    let _ = write!(io::stdout(), "{MINE}\n{OTHERS}");
}

#[cfg(test)]
mod tests;
