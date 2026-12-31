//! The codes of the domain `gpu_kernels`: a closed list, and `ALL` holds it. Each error of the
//! planning of a kernel gives one (its `code`, by [`t3dd_base::HasErrorCode`]).

t3dd_base::error_codes! {
    /// A capacity of zero items: there is nothing to record.
    pub EMPTY = "gpu_kernels.empty";
    /// The items, the tiles or a table of the sort past what a word of 32 bits counts, or the
    /// tiles past the grid of two axes a dispatch takes: the error gives the capacity.
    pub TOO_LARGE = "gpu_kernels.too_large";
    /// The bits of the keys of a sort outside 1 to 32.
    pub KEY_BITS_OUT_OF_RANGE = "gpu_kernels.key_bits_out_of_range";
    /// The device runs fewer threads in a group than the kernels need: the error gives both.
    pub GROUP_TOO_SMALL = "gpu_kernels.group_too_small";
}

#[cfg(test)]
mod tests {
    /// Each code of the list is in the domain `gpu_kernels`, and none is there twice.
    #[test]
    fn codes_are_distinct_and_in_the_domain_gpu_kernels() {
        t3dd_base::test_support::codes_are_distinct_in(super::ALL, "gpu_kernels");
    }
}
