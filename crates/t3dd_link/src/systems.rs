//! The systems the endpoint tells apart, each list of systems written once: `for_systems!`
//! writes each group of items under the condition of its group, built from these lists alone,
//! so that a group and its contrary never write a list twice.

/// Writes each group of items under the condition of its group, from the lists of systems
/// written here once, as `group { items }`:
///
/// - `linux`: Linux and Android, which give `SO_PEERCRED` and `/proc`;
/// - `apple`: the systems of Apple that serve the keys of the kernel (macOS, iOS, tvOS,
///   visionOS);
/// - `peer_by_id` and `peer_unsaid`: the systems that say the user of a peer by `getpeereid`
///   (those of Apple and the BSD), and the other systems of Unix outside Linux and Android;
/// - `ceilings_read` and `ceilings_unread`: Linux and the systems of Apple, which publish the
///   ceilings of the buffers of a socket, and every other system;
/// - `shared_temporary` and `no_shared_temporary`: the systems of Unix of a desktop or a server,
///   which share a folder of temporary files an application can write, and every other
///   (Windows, Android, the mobile systems of Apple).
macro_rules! for_systems {
    ($($group:ident { $($item:item)* })*) => {
        for_systems! {
            @lists
            (any(target_os = "linux", target_os = "android"))
            (any(
                target_os = "macos",
                target_os = "ios",
                target_os = "tvos",
                target_os = "visionos"
            ))
            (any(
                target_os = "freebsd",
                target_os = "openbsd",
                target_os = "netbsd",
                target_os = "dragonfly"
            ))
            (any(
                target_os = "android",
                target_os = "ios",
                target_os = "tvos",
                target_os = "visionos",
                target_os = "watchos"
            ))
            $($group { $($item)* })*
        }
    };
    (
        @lists ($linux:meta) ($apple:meta) ($bsd:meta) ($mobile:meta)
        $($group:ident { $($item:item)* })*
    ) => {
        $(
            for_systems! { @group $group ($linux) ($apple) ($bsd) ($mobile) $($item)* }
        )*
    };
    (@group linux ($linux:meta) ($apple:meta) ($bsd:meta) ($mobile:meta) $($item:item)*) => {
        $( #[cfg($linux)] $item )*
    };
    (@group apple ($linux:meta) ($apple:meta) ($bsd:meta) ($mobile:meta) $($item:item)*) => {
        $( #[cfg($apple)] $item )*
    };
    (@group peer_by_id ($linux:meta) ($apple:meta) ($bsd:meta) ($mobile:meta) $($item:item)*) => {
        $( #[cfg(any($apple, $bsd))] $item )*
    };
    (@group peer_unsaid ($linux:meta) ($apple:meta) ($bsd:meta) ($mobile:meta) $($item:item)*) => {
        $( #[cfg(all(unix, not(any($apple, $bsd, $linux))))] $item )*
    };
    (@group ceilings_read ($linux:meta) ($apple:meta) ($bsd:meta) ($mobile:meta) $($item:item)*) => {
        $( #[cfg(any($linux, $apple))] $item )*
    };
    (
        @group ceilings_unread ($linux:meta) ($apple:meta) ($bsd:meta) ($mobile:meta)
        $($item:item)*
    ) => {
        $( #[cfg(not(any($linux, $apple)))] $item )*
    };
    (
        @group shared_temporary ($linux:meta) ($apple:meta) ($bsd:meta) ($mobile:meta)
        $($item:item)*
    ) => {
        $( #[cfg(all(unix, not($mobile)))] $item )*
    };
    (
        @group no_shared_temporary ($linux:meta) ($apple:meta) ($bsd:meta) ($mobile:meta)
        $($item:item)*
    ) => {
        $( #[cfg(not(all(unix, not($mobile))))] $item )*
    };
}
