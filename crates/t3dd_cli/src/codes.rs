//! The error codes of the tool (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.3): the domain `host`, what the
//! tool answers when it cannot reach a host or one did not open the project asked, each one exiting with the status of the link (4,
//! §3.12.1); the domain `http`, what its server of HTTP answers a request it refuses before any
//! call, in the body of its status of HTTP.

t3dd_base::error_codes! {
    /// No host is reachable: none announced, or none answers; the call names how to launch one
    /// (`t3dd launch`) or to see the hosts announced (`t3dd hosts`).
    pub HOST_NONE = "host.none";
    /// The host asked is not reached: its announcement is unreadable, its process is gone, or it
    /// refused the greeting.
    pub HOST_UNREACHABLE = "host.unreachable";
    /// Several hosts answer and the call names none: `--attach` names the one to reach.
    pub HOST_AMBIGUOUS = "host.ambiguous";
    /// The project asked of an editor did not open: the editor stays open, without an engine, and
    /// says why.
    pub HOST_PROJECT_NOT_OPENED = "host.project_not_opened";
    /// A request without the bearer token of the server, or with another (`401`).
    pub HTTP_UNAUTHORIZED = "http.unauthorized";
    /// A request whose `Host` is not the local loopback at the port of the server, or whose
    /// `Origin` is not admitted (`403`).
    pub HTTP_FORBIDDEN = "http.forbidden";
    /// A request past `http.max_requests_per_s` in the second of its connection (`429`).
    pub HTTP_TOO_MANY_REQUESTS = "http.too_many_requests";
    /// A request the server does not read: its body broken, or a parameter it does not know
    /// (`400`).
    pub HTTP_BAD_REQUEST = "http.bad_request";
    /// A body that does not come within `http.idle_timeout_ms` (`408`).
    pub HTTP_BODY_TIMEOUT = "http.body_timeout";
    /// A body longer than `mcp.max_message_bytes` (`413`).
    pub HTTP_BODY_TOO_LARGE = "http.body_too_large";
    /// A route the server does not serve (`404`).
    pub HTTP_ROUTE_UNKNOWN = "http.route_unknown";
}
