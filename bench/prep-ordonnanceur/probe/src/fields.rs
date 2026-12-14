//! The fields of the probe's parts that the rules of the command read (`#[path]`): written once.

/// Queues: the allocations per thousand items pushed.
pub const ALLOCATIONS_PER_1000_ITEMS: &str = "allocations_per_1000_items";
/// Queues: the cost of a push and a pop, per item, in ns.
pub const PUSH_PLUS_POP_NS_PER_ITEM: &str = "push_plus_pop_ns_per_item";
/// Placement: the changes of class of the threads, per second.
pub const CLASS_SWITCHES_PER_SECOND: &str = "class_switches_per_second";
/// Placement: the iterations per second of the pooled threads.
pub const POOLED_ITERATIONS_PER_SECOND: &str = "pooled_iterations_per_second";
/// Placement: whether the median pooled thread ran on a performance core.
pub const POOLED_MEDIAN_IS_PERFORMANCE: &str = "pooled_median_is_performance";
/// Placement: the class of the main thread of the process.
pub const PROCESS_CLASS_OF_MAIN_THREAD: &str = "process_class_of_main_thread";
/// Placement: the iterations per second of each thread over the measure.
pub const THREAD_ITERATIONS_PER_SECOND: &str = "thread_iterations_per_second_of_the_measure";
/// Placement: the 10th percentile of those iterations per second.
pub const THREAD_P10_ITERATIONS_PER_SECOND: &str = "thread_p10_iterations_per_second";
/// Placement: their median.
pub const THREAD_P50_ITERATIONS_PER_SECOND: &str = "thread_p50_iterations_per_second";
/// Stealing: the mean per frame, less the clock, in ns.
pub const PER_FRAME_MEAN_LESS_THE_CLOCK: &str = "per_frame_mean_less_the_clock_ns";
/// Pools: the threads of a pool found in another class.
pub const POOL_THREADS_IN_ANOTHER_CLASS: &str = "pool_threads_in_another_class";
/// Topology: the cost of reading the logical cores of the fastest level.
pub const SYSCTL_PERFLEVEL0_LOGICALCPU: &str = "sysctl_perflevel0_logicalcpu";
