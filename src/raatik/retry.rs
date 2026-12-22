// `check_if_retry` treats any "failed" text as permanent; these are what a slow or
// unstable link produces. The last one is Windows' English text for error 10060; its
// translations carry no "failed" and need no entry.
const TRANSIENT_PREFIXES: [&str; 5] = [
    "failed to connect via rendezvous server",
    "failed to connect via relay server",
    "failed to make direct connection to remote desktop",
    "failed to connect to relay server",
    "a connection attempt failed because",
];

// "Failed to connect to <host:port>: <cause>" is retried only for an unreachable network or
// a timeout. Windows translates the cause, so it is recognised by its code.
const OUTAGE_CAUSES: [&str; 5] = [
    "deadline has elapsed",
    "(os error 10050)",
    "(os error 10051)",
    "(os error 10060)",
    "(os error 10065)",
];

// Nothing listens there: a wrong address or port, not an outage.
const REFUSED: &str = "(os error 10061)";

pub fn is_transient_connect_failure(text: &str) -> bool {
    let text = text.to_lowercase();
    !text.contains(REFUSED)
        && (TRANSIENT_PREFIXES.iter().any(|p| text.starts_with(p))
            || (text.starts_with("failed to connect to ")
                && OUTAGE_CAUSES.iter().any(|c| text.contains(c))))
}

#[cfg(test)]
mod tests {
    use super::is_transient_connect_failure;

    #[test]
    fn rendezvous_relay_and_direct_failures_are_transient() {
        assert!(is_transient_connect_failure(
            "Failed to connect via rendezvous server: Please try later"
        ));
        assert!(is_transient_connect_failure(
            "Failed to connect via relay server: deadline has elapsed: Please try later"
        ));
        assert!(is_transient_connect_failure(
            "Failed to make direct connection to remote desktop: Please try later"
        ));
    }

    #[test]
    fn outages_are_transient_in_any_windows_language() {
        for text in [
            "Failed to connect to remote.raatik.ir:21116: A socket operation was attempted to an unreachable network. (os error 10051): Please try later",
            "Failed to connect to remote.raatik.ir:21116: عملیات سوکت برای شبکه‌ای خارج از دسترس انجام شد. (os error 10051): Please try later",
            "Failed to connect to remote.raatik.ir:21116: x (os error 10050): Please try later",
            "Failed to connect to remote.raatik.ir:21116: x (os error 10060): Please try later",
            "Failed to connect to remote.raatik.ir:21116: x (os error 10065): Please try later",
            "Failed to connect to remote.raatik.ir:21116: deadline has elapsed: Please try later",
            "Failed to connect to relay server: Please try later",
            "A connection attempt failed because the connected party did not properly respond after a period of time, or established connection failed because connected host has failed to respond. (os error 10060)",
        ] {
            assert!(is_transient_connect_failure(text), "{text}");
        }
    }

    #[test]
    fn refused_connections_are_not() {
        for text in [
            "Failed to connect to remote.raatik.ir:21116: No connection could be made because the target machine actively refused it. (os error 10061): Please try later",
            "Failed to connect via relay server: x (os error 10061): Please try later",
            "Failed to connect to remote.raatik.ir:21116: Please try later",
            "Failed to secure tcp: deadline has elapsed: Please try later",
            "Failed to secure tcp: x (os error 10060): Please try later",
        ] {
            assert!(!is_transient_connect_failure(text), "{text}");
        }
    }

    #[test]
    fn key_and_other_failures_are_not() {
        assert!(!is_transient_connect_failure(
            "Failed to secure tcp: bad key: Please try later"
        ));
        assert!(!is_transient_connect_failure("WebRTC failed: x"));
        assert!(!is_transient_connect_failure("Key mismatch"));
        assert!(!is_transient_connect_failure(""));
    }
}
