//! Runs a test again under `ulimit -v`, so that an allocation past the cap
//! fails at once and does not ask the machine for gigabytes: a missing charge
//! for a count turns a test red in a moment, also with `--no-fail-fast`. No
//! allocator of our own is needed, and none can be written without `unsafe`.
#![allow(dead_code)]

const CHILD: &str = "PACKED_CAPPED_CHILD";
/// The address space of the child, in KiB. These tests themselves need well
/// under a fifth of it.
const CAP_KIB: u64 = 1536 * 1024;

/// Runs `body` as the test `exact` of this binary, in a child with a cap.
pub fn run(exact: &str, body: fn()) {
    if std::env::var_os(CHILD).is_some() {
        body();
        return;
    }
    if !cfg!(unix) {
        body();
        return;
    }
    let exe = std::env::current_exe().expect("the path of this test");
    let out = std::process::Command::new("sh")
        .args([
            "-c",
            "ulimit -v \"$1\" && exec \"$2\" --exact \"$3\" --test-threads=1",
            "sh",
        ])
        .arg(CAP_KIB.to_string())
        .arg(&exe)
        .arg(exact)
        .env(CHILD, "1")
        .output()
        .expect("a shell");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{exact} inside {CAP_KIB} KiB: {:?}\n{stdout}{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}
