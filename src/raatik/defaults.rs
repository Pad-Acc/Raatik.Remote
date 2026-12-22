//! Display settings a peer starts with on slow links. The user's own choice and a
//! signed `custom.txt` both take precedence over these.

pub const FORK_DEFAULT_DISPLAY_SETTINGS: &[(&str, &str)] =
    &[("image_quality", "low"), ("disable_audio", "Y")];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_defaults_are_exactly_these() {
        assert_eq!(
            FORK_DEFAULT_DISPLAY_SETTINGS,
            &[("image_quality", "low"), ("disable_audio", "Y")]
        );
    }
}
