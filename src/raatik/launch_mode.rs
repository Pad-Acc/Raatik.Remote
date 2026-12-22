//! RaatikDesk runs only when installed, and only the SYSTEM service process serves
//! incoming connections.

use std::path::Path;

/// A launch with arguments (`--update`, `--silent-install`, `--cm`, ...) is never redirected,
/// so the updater still works while the installed exe is missing.
/// `installed`: RaatikDesk is installed and this exe is the installed one.
pub fn must_show_install_page(installed: bool, has_args: bool, debug_build: bool) -> bool {
    !installed && !has_args && !debug_build
}

/// Both paths are resolved, so case, 8.3 names, `\\?\` prefixes and links do not matter.
/// An error counts as "same": the installed app must never be sent to the install page.
pub fn is_same_exe(current: &Path, installed: &Path) -> bool {
    match (current.canonicalize(), installed.canonicalize()) {
        (Ok(current), Ok(installed)) => {
            current.to_string_lossy().to_lowercase() == installed.to_string_lossy().to_lowercase()
        }
        _ => true,
    }
}

/// A server that answers but is offline can report -1 too; for the home page -1 means only
/// "no server process answers".
pub fn reachable_status_num(online_state: i64) -> i64 {
    online_state.clamp(0, 1)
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

    #[test]
    fn other_copy_on_an_installed_machine_goes_to_install_page() {
        let dir = std::env::temp_dir().join(format!("raatik_same_exe_{}", std::process::id()));
        let (install, download) = (dir.join("My Apps"), dir.join("Downloads"));
        std::fs::create_dir_all(&install).unwrap();
        std::fs::create_dir_all(&download).unwrap();
        let installed = install.join("RaatikDesk.exe");
        let copy = download.join("RaatikDesk-2027.0.1-install (1).exe");
        std::fs::write(&installed, "x").unwrap();
        std::fs::write(&copy, "x").unwrap();

        let same = [
            is_same_exe(&installed, &installed),
            is_same_exe(&install.join("..").join("My Apps").join("RaatikDesk.exe"), &installed),
            is_same_exe(&std::fs::canonicalize(&installed).unwrap(), &installed),
        ];
        let other = is_same_exe(&copy, &installed);
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(same, [true; 3]);
        assert!(!other);
        assert!(must_show_install_page(other, false, false));
    }

    #[test]
    fn a_failed_comparison_counts_as_the_installed_exe() {
        let missing = Path::new("raatik-no-such-dir/RaatikDesk.exe");
        let this = std::env::current_exe().unwrap();
        assert!(is_same_exe(missing, &this));
        assert!(is_same_exe(&this, missing));
    }

    #[cfg(windows)]
    #[test]
    fn case_and_short_names_are_the_same_exe() {
        let long = Path::new("C:\\Program Files\\Common Files");
        assert!(is_same_exe(Path::new("c:\\PROGRAM FILES\\common files"), long));
        let short = Path::new("C:\\PROGRA~1\\Common Files");
        if short.exists() {
            assert!(is_same_exe(short, long));
        }
        assert!(!is_same_exe(Path::new("C:\\Windows"), long));
    }

    #[test]
    fn an_offline_server_is_not_reported_as_unreachable() {
        assert_eq!(reachable_status_num(-1), 0);
        assert_eq!(reachable_status_num(0), 0);
        assert_eq!(reachable_status_num(35_000), 1);
    }
}
