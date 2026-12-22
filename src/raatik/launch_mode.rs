//! RaatikDesk runs only when installed, and only the SYSTEM service process serves
//! incoming connections.

/// A launch with arguments (`--update`, `--silent-install`, `--cm`, ...) is never redirected,
/// so the updater still works while the installed exe is missing.
pub fn must_show_install_page(installed: bool, has_args: bool, debug_build: bool) -> bool {
    !installed && !has_args && !debug_build
}

pub fn may_serve_incoming(is_windows: bool, debug_build: bool, is_system: bool) -> bool {
    !is_windows || debug_build || is_system
}

pub fn format_input_context(
    system: bool,
    elevated: Option<bool>,
    session: Option<u32>,
    installed: bool,
    service_running: bool,
    portable_service: bool,
) -> String {
    let elevated = elevated.map_or_else(|| "unknown".to_owned(), |v| v.to_string());
    let session = session.map_or_else(|| "unknown".to_owned(), |v| v.to_string());
    format!(
        "raatik input-context: system={system} elevated={elevated} session={session} installed={installed} service={service_running} portable_service={portable_service}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstalled_plain_launch_goes_to_install_page() {
        assert!(must_show_install_page(false, false, false));
    }

    #[test]
    fn installed_launch_is_normal() {
        assert!(!must_show_install_page(true, false, false));
    }

    // --update, --silent-install, --cm, --install
    #[test]
    fn launches_with_args_are_never_redirected() {
        assert!(!must_show_install_page(false, true, false));
    }

    #[test]
    fn debug_builds_are_exempt() {
        assert!(!must_show_install_page(false, false, true));
    }

    #[test]
    fn windows_release_serves_only_as_system() {
        assert!(!may_serve_incoming(true, false, false));
        assert!(may_serve_incoming(true, false, true));
    }

    #[test]
    fn debug_and_other_platforms_serve_as_before() {
        assert!(may_serve_incoming(true, true, false));
        assert!(may_serve_incoming(false, false, false));
    }

    #[test]
    fn input_context_line_is_stable() {
        assert_eq!(
            format_input_context(true, Some(true), Some(1), true, true, false),
            "raatik input-context: system=true elevated=true session=1 installed=true service=true portable_service=false"
        );
        assert_eq!(
            format_input_context(false, None, None, false, false, false),
            "raatik input-context: system=false elevated=unknown session=unknown installed=false service=false portable_service=false"
        );
    }
}
