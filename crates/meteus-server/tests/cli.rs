//! CLI error paths report a clean error and exit non-zero instead of panicking.

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_meteus"))
        .env("METEUS_SKINS", "off")
        .args(args)
        .output()
        .expect("run meteus")
}

#[test]
fn invalid_arguments_exit_without_panicking() {
    for args in [
        &["--profile", "bogus"][..],
        &["--guard", "bogus"][..],
        &["--bind", "not-an-address"][..],
        &["--unknown"][..],
        &["--bind"][..],
        &["--data"][..],
        &["--profile"][..],
        &["--guard"][..],
        &["--drain-grace"][..],
        &["--drain-grace", "-1"][..],
        &["--metrics-interval", "soon"][..],
        &["content", "check", "--content"][..],
        &["content", "check", "--bogus"][..],
    ] {
        let output = run(args);
        assert!(!output.status.success(), "{args:?} should fail");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !stderr.contains("panicked"),
            "{args:?} panicked instead of reporting an error: {stderr}"
        );
        assert!(
            stderr.contains("ERROR:"),
            "{args:?} produced no error message: {stderr}"
        );
    }
}
