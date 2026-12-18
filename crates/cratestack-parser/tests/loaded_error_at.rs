//! `LoadedSchema::error_at`: a check that runs on the loaded schema reports at
//! an attribute's span, attributed to the file that holds it.

use std::path::Path;

use cratestack_parser::{LoadOptions, load_schema};

#[test]
fn error_at_names_the_part_file_and_line_of_the_span() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/multi_file/split/schema.cstack");
    let loaded = load_schema(&root, &LoadOptions::default()).unwrap();
    let post = loaded
        .schema
        .models
        .iter()
        .find(|model| model.name == "Post")
        .expect("the fixture declares Post");
    let attribute = post
        .attributes
        .iter()
        .find(|attribute| attribute.raw.starts_with("@@allow"))
        .expect("Post has an @@allow");
    let error = loaded.error_at("refused here", &attribute.span);
    assert_eq!(error.message(), "refused here");
    assert!(error.file().ends_with("post.cstack"), "{}", error.file());
    assert_eq!(error.line(), 20);
    assert!(error.render().contains("refused here"));
}
