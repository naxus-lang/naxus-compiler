mod support;

use support::assert_check_ok;
use std::path::PathBuf;

#[test]
fn check_pg_example_with_transactional() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/pg/main.nx");
    assert_check_ok(&root);
}