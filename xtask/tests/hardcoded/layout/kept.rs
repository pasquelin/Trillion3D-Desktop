//! A module of the sample that is not one of tests: read, and its own module of tests left out.

#[cfg(test)]
mod checks;

pub fn kept() -> u32 {
    5 // refused: literal-in-expression
}
