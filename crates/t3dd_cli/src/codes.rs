//! The error codes of the tool (docs/design/commandes.md §3.5.3): the domain `host`, what the
//! tool answers when it cannot reach a host. Each one exits with the status of the link (4,
//! §3.12.1).

t3dd_base::error_codes! {
    /// No host is reachable: none announced, or none answers; the call names how to launch one
    /// (`t3dd launch`) or to see the hosts announced (`t3dd hosts`).
    pub HOST_NONE = "host.none";
    /// The host asked is not reached: its announcement is unreadable, its process is gone, or it
    /// refused the greeting.
    pub HOST_UNREACHABLE = "host.unreachable";
    /// Several hosts answer and the call names none: `--attach` names the one to reach.
    pub HOST_AMBIGUOUS = "host.ambiguous";
}
