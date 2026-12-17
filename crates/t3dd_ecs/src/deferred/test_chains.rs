//! The chains of distinct structures the tests of the references of a value walk, written once:
//! the tests of `values.rs` and those of the table of the references (`reference_table_tests.rs`).

/// A chain of distinct structures, each but the last holding the next in each of the fields
/// `[$link…]`, the last holding the fields `{ $end… }`; each derives what the attributes
/// `#[$derive]` name, the reflection always: deeper than a judgment of any build enters.
macro_rules! nested_chain {
    (#[$derive:meta] [$($link:ident),+] { $($end:tt)* } $last:ident $last_name:tt) => {
        #[$derive]
        #[derive(t3dd_reflect::Reflect)]
        #[reflect(name = $last_name)]
        struct $last {
            $($end)*
        }
    };
    (
        #[$derive:meta] [$($link:ident),+] { $($end:tt)* }
        $first:ident $first_name:tt, $next:ident $next_name:tt $(, $rest:ident $rest_name:tt)*
    ) => {
        #[$derive]
        #[derive(t3dd_reflect::Reflect)]
        #[reflect(name = $first_name)]
        struct $first {
            $($link: $next,)+
        }
        $crate::deferred::test_chains::nested_chain!(
            #[$derive] [$($link),+] { $($end)* } $next $next_name $(, $rest $rest_name)*
        );
    };
}

pub(crate) use nested_chain;
