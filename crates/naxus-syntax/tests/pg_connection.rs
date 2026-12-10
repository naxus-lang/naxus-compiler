mod support;

use std::path::PathBuf;

use support::assert_check_ok;

#[test]
fn check_examples_pg_main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/pg/main.nx");
    assert_check_ok(&root);
}