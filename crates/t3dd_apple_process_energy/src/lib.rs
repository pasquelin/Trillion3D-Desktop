//! The boundary between the engine and the energy the Apple systems (macOS, iOS and iPadOS, tvOS,
//! visionOS) count for a process: the one place where the calling process reads its own energy,
//! in nanojoules, without administrator rights.
//!
//! Work package P1. Asked by spec 380 (`docs/specs/P1-coeur-du-moteur/380-boucle-d-image-mesure-du-reveil/`,
//! the choice of the maintainer of 2026-12-21: the energy per frame of `002-boucle-d-image` A22.7,
//! B8, read without administrator rights). Its one user is the bench `prep-frame-attente`.
//!
//! A boundary crate wraps a library that is not Rust and offers a safe interface over it; no
//! logic of the engine lives here, and the crate uses no crate of the engine.
//!
//! What it does: [`process_energy_nj`] asks the system for the resource usage of the calling
//! process in its version 6 (`proc_pid_rusage` with the flavour `RUSAGE_INFO_V6`, the library of
//! the system, `libproc.h`) and gives its field `ri_energy_nj`: the energy the process has used
//! since it began, counted by the system. The system refuses the version 6 (a system older than
//! the one that has it): none.
//!
//! # The dossier of the `unsafe` (DEC-083, DEC-086)
//!
//! **What was searched, 2026-12-21.** A crate that gives, through a safe function, the energy of
//! one process without administrator rights; the crates.io index searched for `rusage_info_v6`
//! and `proc_pid_rusage`; the sources of each candidate read in its published version.
//!
//! - `libproc` 0.15.0 (MIT, <https://crates.io/crates/libproc>,
//!   <https://github.com/andrewdavidmackenzie/libproc-rs>): its safe `pidrusage` covers the
//!   versions 0 to 4 only (`src/libproc/pid_rusage.rs`, `RUsageInfoV0` to `RUsageInfoV4`); the
//!   version 4 has `ri_billed_energy`, the energy billed to the process for the work it asked of
//!   others, not the energy of the process itself. Its raw bindings have the version 6, but
//!   unsafe to call.
//! - `darwin-libproc` 0.2.0 (Apache-2.0 or MIT, <https://crates.io/crates/darwin-libproc>):
//!   not updated since 2020-06-17, and stops before the version 6 too.
//! - `macpow` 0.3.0 (MIT, <https://crates.io/crates/macpow>, <https://github.com/k06a/macpow>):
//!   reads `ri_energy_nj` in a private function (`src/process_power.rs`); its public function
//!   (`read_all_process_energy`) walks every process of the system for a monitor in a terminal,
//!   with no function for one process.
//! - `mxmon` 0.2.0 (MIT, <https://crates.io/crates/mxmon>): a monitor in a terminal, with no
//!   library.
//! - `tricord` 0.2.0 and `prock` 0.2.8: the processor time, memory and input-output of a tree of
//!   processes; no energy.
//! - Another way: the tool `powermetrics` of the system asks for administrator rights, which the
//!   maintainer ruled out (spec 380).
//!
//! **Why nothing fits.** No crate gives the version 6 through a safe function for one process;
//! the one function that does (`macpow`) is private. The `libc` crate (0.2.191, the version of the
//! workspace) declares `proc_pid_rusage` and the versions 0 to 4 of the structure, not the version
//! 6: the crate writes that structure itself.
//!
//! **What the `unsafe` wraps.** One call, `libc::proc_pid_rusage`, in [`process_energy_nj`]; its
//! `// SAFETY:` says what holds each of its conditions: a buffer of the whole size of the version
//! 6, aligned as the system writes it, owned by the frame for the time of the call, and the
//! version asked being the one of the buffer.
//!
//! **The structure.** `rusage_info_v6` follows, field by field, the header of the system's
//! development kit installed on the measuring machine (`MacOSX27.2.sdk`,
//! `usr/include/sys/resource.h`): 16 bytes of identifier, 50 counters of 64 bits and 6 reserved
//! ones, 464 bytes aligned on 8, `ri_energy_nj` at byte 336 (read on that kit by a C program,
//! `sizeof`, `offsetof` and `_Alignof`). The kits 13.1 and 26.5 name fewer counters and reserve
//! more, for the same 464 bytes and the same place of `ri_energy_nj`: the version 6 grows inside
//! its reserve. A test holds the size, the alignment and that place.
//!
//! The code exists only on the Apple systems above; on every other system the crate is empty.

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod energy;

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use energy::process_energy_nj;
