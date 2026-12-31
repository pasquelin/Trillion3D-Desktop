//! A sample for `dev.hardcoded.check`, never compiled: the root of a library whose modules of
//! tests lie in files of their own, which the check leaves out. Each line that holds a refused
//! literal ends with a comment that names its reason.

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "elsewhere.rs"]
mod moved;

mod kept;

fn root() -> u32 {
    3 // refused: literal-in-expression
}
