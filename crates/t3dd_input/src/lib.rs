//! Raw input, gamepads and late input sampling: the module `input`.
//!
//! Work package P2. Design: `docs/design/presentation.md` (§3.9, §3.20, §4, §9).
//!
//! Every input arrives here, dated, without a wait nor an allocation: each producer (the
//! window system's events, the handlers of GameController, the thread of the gamepads, the
//! thread of the raw input) writes 64-byte records (`InputRecord`) into its own ring
//! (`ProducerRing`), and the injection by command, through a door inside the crate, into a
//! bounded queue of several writers. Beside the rings, the board (`InputStateBoard`) keeps per
//! device the monotonic sums of the motions, the last values of the axes and the held buttons,
//! read without consuming and without a lock; the table of the devices (`DeviceTable`) follows
//! them as they are attached and detached. The boundary of each step is the one reader of
//! the rings (`InputRings`).
//!
//! The module (`MODULE`) makes all this a feature a project chooses: its preparation reserves
//! the rings, the board and the table off the frame, and offers the ring of the window to the
//! module `window`; switched off, nothing of it exists.

pub mod board;
pub(crate) mod commands;
#[cfg(any(test, feature = "conformance"))]
pub mod conformance;
pub mod devices;
pub(crate) mod inject;
pub mod module;
pub mod producer;
pub mod record;
pub mod ring;
pub mod settings;
#[cfg(test)]
mod test_support;

pub use board::{AxisRead, AxisSnapshot, BoardShape, InputStateBoard, MOTION_SUM_SCALE, MotionSum};
pub use devices::{
    AttachedDevice, DeviceDescription, DeviceKind, DeviceRefusal, DeviceState, DeviceTable,
    DeviceView, InputPath,
};
pub use module::{InputModule, MODULE, MODULE_NAME, WINDOW_RING};
pub use producer::{InputProducer, InputProducerMaker, ProducerKind};
pub use record::{
    AXIS_CODES, BUTTON_CODES, InputKind, InputKinds, InputRecord, NO_WINDOW, RecordFlags,
    TEXT_PIECE_BYTES, TouchPhase,
};
pub use ring::{
    DrainReport, EventTime, FocusRules, InputRings, InputShared, ProducerRing, ProducerStatus,
    Released, RingSizes, StampRules, Written,
};

/// The error codes of the domain `input` raised by the rings, the table and the injection.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// The injection queue is full, a warning: the event of the call that did not fit and
        /// those after it are not injected, and the answer says those that passed; retry
        /// after the next step.
        pub RING_FULL = "input.ring_full"
    );
    t3dd_base::error_code!(
        /// An element past what a device slot holds (`BUTTON_CODES`, `AXIS_CODES`) or past
        /// the places of the fingers (`input.touch.max_points`).
        pub UNKNOWN_CODE = "input.unknown_code"
    );
    t3dd_base::error_code!(
        /// An attach and a detach are not injected: the injected devices are opened by the
        /// module (`input.inject.devices`).
        pub KIND_NOT_INJECTABLE = "input.kind_not_injectable"
    );
    t3dd_base::error_code!(
        /// The kind `touch` needs `phase`; the kind `text` needs a non-empty `text`.
        pub MISSING_ARGUMENT = "input.missing_argument"
    );
    t3dd_base::error_code!(
        /// The text needs more pieces than `input.inject.max_events`: cut it into several
        /// calls; or a piece given alone to the door of the injection is longer than
        /// `TEXT_PIECE_BYTES` bytes.
        pub TEXT_TOO_LONG = "input.text_too_long"
    );
    t3dd_base::error_code!(
        /// The host gives more than 251 producers of the kit of a console: one byte numbers
        /// them.
        pub TOO_MANY_PLATFORM_PRODUCERS = "input.too_many_platform_producers"
    );
    t3dd_base::error_code!(
        /// Every slot of the table of the devices is taken: the device is not read. Detach a
        /// device, or raise `input.devices.max` (taken when the module starts again).
        pub DEVICE_TABLE_FULL = "input.device_table_full"
    );
    t3dd_base::error_code!(
        /// This device no longer exists, or, for an injection, is not an injected device:
        /// `input.device.list` says which exist.
        pub UNKNOWN_DEVICE = "input.unknown_device"
    );
    t3dd_base::error_code!(
        /// The time an injected event gives (`at_ns`) is farther than
        /// `input.inject.time_window_ms` from the moment the call is accepted, before or after;
        /// the message gives that moment, on the clock of the engine.
        pub TIME_OUT_OF_RANGE = "input.time_out_of_range"
    );
    t3dd_base::error_code!(
        /// The value of an injected event is past what its kind takes: an axis from −1 to 1, a
        /// motion or a wheel of at most `input.inject.max_motion`, a finite position.
        pub VALUE_OUT_OF_RANGE = "input.value_out_of_range"
    );

    /// Every code that this crate declares.
    pub static ALL: &[&ErrorCode] = &[
        &RING_FULL,
        &UNKNOWN_CODE,
        &DEVICE_TABLE_FULL,
        &UNKNOWN_DEVICE,
        &KIND_NOT_INJECTABLE,
        &MISSING_ARGUMENT,
        &TEXT_TOO_LONG,
        &TOO_MANY_PLATFORM_PRODUCERS,
        &TIME_OUT_OF_RANGE,
        &VALUE_OUT_OF_RANGE,
    ];
}
