//! `@stream(resumable)` codegen (cratestack#1019): the registry method takes
//! the resume point and has a `<name>_cursor` companion, and a bare `@stream`
//! method is untouched (pinned in `tests.rs`).

use super::generate_procedure_registry_method;

const SCHEMA: &str = r#"
type FeedArgs {
  after Int
}

type Row {
  n Int
}

procedure feed(args: FeedArgs): Row[]
  @stream(resumable)

procedure live(args: FeedArgs): Row[]
  @stream
"#;

fn method(index: usize) -> String {
    let procedure = cratestack_parser::parse_schema(SCHEMA)
        .expect("fixture parses")
        .procedures
        .remove(index);
    generate_procedure_registry_method(&procedure)
        .expect("codegen succeeds")
        .to_string()
}

#[test]
fn a_resumable_stream_takes_the_resume_point_and_has_a_cursor_method() {
    let feed = method(0);
    assert!(
        feed.contains("resume : :: core :: option :: Option < :: cratestack :: ResumeFrom >"),
        "{feed}"
    );
    assert!(
        feed.contains("fn feed_cursor (item : & feed :: Item)"),
        "{feed}"
    );
}

#[test]
fn a_plain_stream_has_neither() {
    let live = method(1);
    assert!(
        !live.contains("ResumeFrom") && !live.contains("live_cursor"),
        "{live}"
    );
}
