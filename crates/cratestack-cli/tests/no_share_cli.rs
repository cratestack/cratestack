//! `@no_share` through the real binary: `cratestack contract shape` shows it as an
//! `apart` node, and `cratestack check` says nothing new about it (the same
//! verdict, the same text, in human and JSON form, whether or not it is written).

use std::process::{Command, Output};

fn schema(no_share: &str) -> (tempfile::TempDir, String) {
    let source = format!(
        "transport rpc\n\ntype Row {{\n  id Int\n  mail String {no_share}\n}}\n\n\
         procedure rows(): Row[]\n  @allow(true)\n"
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.cstack");
    std::fs::write(&path, source).unwrap();
    let path = path.to_string_lossy().into_owned();
    (dir, path)
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cratestack"))
        .env("RUST_BACKTRACE", "0")
        .args(args)
        .output()
        .expect("the cratestack binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn contract_shape_shows_the_field_as_apart_and_only_with_the_attribute() {
    let (_a, with) = schema("@no_share");
    let (_b, without) = schema("");
    let args = |path: &str| {
        run(&[
            "contract",
            "shape",
            "--schema",
            path,
            "--op",
            "procedure.rows",
        ])
    };
    let (shared, apart) = (args(&without), args(&with));
    assert!(apart.status.success(), "{}", text(&apart.stderr));
    assert!(
        text(&apart.stdout).contains("[\"apart\","),
        "{}",
        text(&apart.stdout)
    );
    assert!(
        !text(&shared.stdout).contains("apart"),
        "{}",
        text(&shared.stdout)
    );
    // The digest listing moves too: the attribute is part of the shape.
    let list = |path: &str| text(&run(&["contract", "shape", "--schema", path]).stdout);
    assert_ne!(list(&with), list(&without));
}

#[test]
fn check_says_nothing_new() {
    let (_a, with) = schema("@no_share");
    let (_b, without) = schema("");
    for extra in [&[][..], &["--format", "json"][..]] {
        // The two files live in different folders, and `check` names its file.
        let args = |path: &str| {
            let mut a = vec!["check", "--schema", path];
            a.extend_from_slice(extra);
            let out = run(&a);
            let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
            (
                out.status.code(),
                stdout.replace(path, "<schema>"),
                stderr.replace(path, "<schema>"),
            )
        };
        let (a, b) = (args(&with), args(&without));
        assert_eq!(a.0, Some(0), "{}", a.2);
        assert_eq!(a, b, "{extra:?}");
        assert!(a.1.contains("<schema>") || extra.len() == 2, "{}", a.1);
    }
}
