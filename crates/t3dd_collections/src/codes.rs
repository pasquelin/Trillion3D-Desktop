//! The error codes of the domain `name`, owned by this crate.

t3dd_base::error_codes! {
    /// A text longer than `name.max_bytes` was offered as a name: refused, never cut.
    pub NAME_TOO_LONG = "name.too_long";
    /// Every 32-bit name number already names a text.
    pub NAME_TABLE_FULL = "name.table_full";
}

#[cfg(test)]
mod tests {
    use super::ALL;

    #[test]
    fn name_codes_are_distinct_and_in_their_domain() {
        for (at, code) in ALL.iter().enumerate() {
            assert_eq!(code.domain(), "name", "{code}");
            assert!(
                ALL[..at].iter().all(|earlier| earlier != code),
                "{code} declared twice"
            );
        }
    }
}
