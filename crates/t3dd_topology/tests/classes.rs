//! The classes of threads, posed on the thread itself and read back (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md
//! §3.4): each class read back as asked where the system reads it (macOS,
//! measured); the class of the sound refused everywhere with its reason, and its fallback
//! posed and read back (§3.23 point 7). Each case runs on a thread of its own: a class is a
//! property of the thread that poses it.

use t3dd_base::HasErrorCode;
use t3dd_topology::{
    ClassMechanism, ClassRefusal, ReadBack, ThreadClass, TopologyError,
    apply_class_to_current_thread, codes, current_thread_class,
};

/// Runs `body` on a thread of its own and gives what it returns.
fn on_own_thread<R: Send + 'static>(body: impl FnOnce() -> R + Send + 'static) -> R {
    match std::thread::spawn(body).join() {
        Ok(value) => value,
        Err(_) => panic!("the thread of the case panicked"),
    }
}

#[test]
fn each_class_is_read_back() {
    let classes = [
        ThreadClass::Critical,
        ThreadClass::Prompt,
        ThreadClass::Standard,
        ThreadClass::Economy,
        ThreadClass::Idle,
    ];
    for class in classes {
        let (report, read) =
            on_own_thread(move || (apply_class_to_current_thread(class), current_thread_class()));
        if cfg!(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "windows",
            target_os = "android"
        )) {
            let Ok(report) = report else {
                panic!("{}: {report:?}", class.name());
            };
            assert_eq!(report.requested, class);
            assert_ne!(report.read_back, ReadBack::NotReadable, "{}", class.name());
            if cfg!(target_os = "macos") {
                // Measured on the machine: each of the five classes reads back as posed.
                assert_eq!(report.read_back, ReadBack::Exact(class), "{}", class.name());
                assert_eq!(report.mechanism, ClassMechanism::QualityOfService);
                assert_eq!(read, ReadBack::Exact(class));
            }
        } else {
            assert!(report.is_err(), "{}", class.name());
        }
    }
}

#[test]
fn fixed_realtime_is_posed_by_its_own_mechanism() {
    let report = on_own_thread(|| apply_class_to_current_thread(ThreadClass::FixedRealtime));
    if cfg!(target_os = "macos") {
        let Ok(report) = report else {
            panic!("{report:?}");
        };
        assert!(
            matches!(report.mechanism, ClassMechanism::FixedPriority(_)),
            "{report:?}"
        );
        assert_eq!(
            report.read_back,
            ReadBack::Exact(ThreadClass::FixedRealtime)
        );
    }
}

#[test]
fn a_thread_out_of_the_classes_reads_its_class_back() {
    // Under macOS, a fixed priority takes the thread out of the system's classes for good;
    // posing `Critical` on it again goes through the legacy policy, and reads back as posed
    // (the system itself would report « default »).
    let report = on_own_thread(|| {
        let fixed = apply_class_to_current_thread(ThreadClass::FixedRealtime);
        (fixed, apply_class_to_current_thread(ThreadClass::Critical))
    });
    if cfg!(target_os = "macos") {
        let (Ok(_), Ok(critical)) = report else {
            panic!("{report:?}");
        };
        assert_eq!(critical.read_back, ReadBack::Exact(ThreadClass::Critical));
        assert_eq!(critical.mechanism, ClassMechanism::Other);
    }
}

#[test]
fn realtime_audio_class_refused_with_reason() {
    let (refused, fallback, read) = on_own_thread(|| {
        let refused = apply_class_to_current_thread(ThreadClass::RealtimeAudio);
        // The fallback `task.realtime_audio_fallback_class` (`critical` by default), posed
        // by the caller once the refusal is seen.
        let fallback = apply_class_to_current_thread(ThreadClass::Critical);
        (refused, fallback, current_thread_class())
    });
    let Err(error) = refused else {
        panic!("the class of the sound was posed: {refused:?}");
    };
    assert_eq!(
        error,
        TopologyError::ClassRefused {
            class: ThreadClass::RealtimeAudio,
            refusal: ClassRefusal::UnavailableOnPlatform,
        }
    );
    assert_eq!(error.code(), codes::CLASS_REFUSED);
    assert!(
        error.to_string().contains("not available on this platform"),
        "{error}"
    );
    assert_eq!(
        ClassRefusal::UnavailableOnPlatform.name(),
        "unavailable_on_platform"
    );
    if cfg!(target_os = "macos") {
        let Ok(fallback) = fallback else {
            panic!("{fallback:?}");
        };
        assert_eq!(fallback.read_back, ReadBack::Exact(ThreadClass::Critical));
        assert_eq!(read, ReadBack::Exact(ThreadClass::Critical));
    }
}
