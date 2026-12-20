//! The check that runs through the loader (`cratestack check`, the macros) is
//! handed the root file's source, so the message can say where the switch
//! stands: the line and, since a schema may have parts, the file.

mod multi_file_support;

use multi_file_support::{ROOT, load_all_errors};

#[test]
fn a_demand_found_through_the_loader_names_the_line_and_the_file_of_the_switch() {
    let root = "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\n\
                transport rpc packed\n\ntype Row {\n  id Int\n}\n\nprocedure rows(): Row[]\n  @allow(true)\n";
    let errors = load_all_errors(&[(ROOT, root)]);
    let message = errors
        .iter()
        .map(ToString::to_string)
        .find(|m| m.contains("must say"))
        .expect("the answer is asked for");
    assert!(message.contains("(line 6 of `"), "{message}");
    assert!(message.contains("schema.cstack"), "{message}");
}
