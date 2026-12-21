//! Helpers for tests that read the process-wide product name (`config::APP_NAME`).
//!
//! Upstream's trusted-device tests rename it for the whole test process, to keep their
//! files out of the real configuration folder. A test about the shipped name would then
//! read that test name, depending on the order of the tests.

use std::process::Command;

const CHILD_ENV: &str = "RAATIK_TEST_OWN_PROCESS";

/// Runs the named test again, alone, in a new process where nothing renamed the app.
/// Returns `true` in the outer process, whose test must then return at once, and `false`
/// in the new process, where the test body has to run.
///
/// `name` is the full test path, e.g. `concat!(module_path!(), "::test_x")`.
pub(crate) fn ran_in_own_process(name: &str) -> bool {
    if std::env::var_os(CHILD_ENV).is_some() {
        return false;
    }
    // libtest leaves out the crate name that `module_path!()` starts with.
    let name = name.split_once("::").map_or(name, |(_, path)| path);
    let output = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env(CHILD_ENV, "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    // A name that matches no test also exits with zero, so check that one really ran.
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{name} failed in its own process:\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    true
}
