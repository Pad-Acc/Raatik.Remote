// `check_if_retry` treats any "failed" text as permanent; these three are what a slow or
// unstable link produces.
const TRANSIENT_PREFIXES: [&str; 3] = [
    "failed to connect via rendezvous server",
    "failed to connect via relay server",
    "failed to make direct connection to remote desktop",
];

pub fn is_transient_connect_failure(text: &str) -> bool {
    let text = text.to_lowercase();
    TRANSIENT_PREFIXES.iter().any(|p| text.starts_with(p))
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
    fn key_and_other_failures_are_not() {
        assert!(!is_transient_connect_failure(
            "Failed to secure tcp: bad key: Please try later"
        ));
        assert!(!is_transient_connect_failure("WebRTC failed: x"));
        assert!(!is_transient_connect_failure("Key mismatch"));
        assert!(!is_transient_connect_failure(""));
    }
}
