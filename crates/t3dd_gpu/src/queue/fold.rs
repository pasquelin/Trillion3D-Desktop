//! The folding of the logical queues: which ones a device serves natively, read from the paths
//! its capabilities took, and where the others go.
//!
//! **A folded queue keeps a counter of its own, whose values are those of the queue that
//! carries it.** Its submissions are a part of its host's, in their order: each takes the value
//! its host signals for it, so its counter only grows, a wait on one of its values is a wait on
//! that value of its host, and it is reached exactly when that submission is. The
//! correspondence between the two counters is the identity: nothing is kept per submission,
//! and a reading costs what a native queue's costs. A wait between two queues folded into the
//! same native queue no longer waits on anything, and becomes a cut (the submission's).

use crate::backend::objects::NativeQueue;
use crate::model::capability::GpuCapabilities;
use crate::model::path::{PathId, Technique};
use crate::queue::{QueueMap, QueueRole, QueueService};

impl QueueMap {
    /// The queues of a device opened with `capabilities`: the main queue is the native queue
    /// 0; the compute and the copy queues are native when their path is not the main queue;
    /// the background queue is native at low priority, folded into the main queue in bounded
    /// slices, or off. The native queues are numbered in the order of the roles.
    pub fn of(capabilities: &GpuCapabilities) -> QueueMap {
        let mut services = [QueueService::Folded(QueueRole::Main); QueueRole::COUNT];
        services[QueueRole::Main.rank()] = QueueService::Native;
        let other = |technique: Technique| capabilities.path(technique).path();
        if other(Technique::AsyncCompute).is_some_and(|path| path != PathId::MAIN_QUEUE) {
            services[QueueRole::Compute.rank()] = QueueService::Native;
        }
        if other(Technique::CopyQueue).is_some_and(|path| path != PathId::MAIN_QUEUE) {
            services[QueueRole::Copy.rank()] = QueueService::Native;
        }
        services[QueueRole::Background.rank()] = match other(Technique::BackgroundQueue) {
            None => QueueService::Off,
            Some(PathId::SLICES) => QueueService::Folded(QueueRole::Main),
            Some(_) => QueueService::Native,
        };
        let mut natives = [NativeQueue(0); QueueRole::COUNT];
        let mut native_count = 0;
        for role in QueueRole::ALL {
            if services[role.rank()] == QueueService::Native {
                natives[role.rank()] = NativeQueue(native_count);
                native_count += 1;
            }
        }
        for role in QueueRole::ALL {
            natives[role.rank()] = match services[role.rank()] {
                QueueService::Native => natives[role.rank()],
                QueueService::Folded(host) => natives[host.rank()],
                QueueService::Off => natives[QueueRole::Main.rank()],
            };
        }
        QueueMap {
            services,
            natives,
            native_count,
        }
    }
}
