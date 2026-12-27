//! The wire shapes in the lock of a schema that switches packed on.

use super::tests::field;
use super::tests_compat::*;
use super::{ContractLock, LockError};
use crate::schema::Schema;

fn packed(mut schema: Schema) -> Schema {
    schema.packed = true;
    schema
}

fn widened() -> Schema {
    let mut s = packed(base());
    s.models[0]
        .fields
        .push(optional(field("note", "String", &[])));
    s
}

#[test]
fn a_schema_without_the_switch_locks_no_shape() {
    let mut lock = ContractLock::new();
    lock.lock_generation(&base(), "2026-12-01", "").unwrap();
    assert!(lock.shapes.is_empty() && !lock.to_json().contains("shapes"));
    assert!(lock.served_shapes(&base()).is_empty());
    // Nothing locked yet: the current shapes alone are served.
    assert!(!lock.served_shapes(&packed(base())).is_empty());
}

#[test]
fn switching_packed_on_is_a_new_generation_of_the_same_contract() {
    let mut lock = ContractLock::new();
    lock.lock_generation(&base(), "2026-12-01", "").unwrap();
    assert!(!lock.is_locked(&packed(base())));
    let again = lock.lock_generation(&packed(base()), "2026-12-02", "");
    assert!(again.unwrap());
    let again = lock.lock_generation(&packed(base()), "2026-12-03", "");
    assert!(!again.unwrap());
    let [old, new] = &lock.generations[..] else {
        panic!("two generations");
    };
    assert_eq!(old.client_contract, new.client_contract);
    assert!(old.shapes.is_empty() && !new.shapes.is_empty());
    assert_eq!(ContractLock::parse(&lock.to_json()).unwrap(), lock);
    // One prefix names both; they go together, and their shapes with them.
    let prefix = new.client_contract[..12].to_owned();
    assert_eq!(lock.prune_generation(&prefix).unwrap().generations, 2);
    assert!(lock.shapes.is_empty() && lock.contracts.is_empty());
}

#[test]
fn an_older_shape_stays_served_until_it_is_pruned() {
    let mut lock = ContractLock::new();
    let first = packed(base());
    lock.lock_generation(&first, "2026-12-01", "").unwrap();
    let before = lock.served_shapes(&first);
    assert_eq!(before.len(), lock.shapes.len());
    let now = lock.served_shapes(&widened());
    assert!(now.len() > before.len());
    assert!(before.iter().all(|text| now.contains(text)));
    let op = lock.generations[0].shapes.keys().next().unwrap().clone();
    let held = lock.shapes.len();
    lock.prune_op(&op);
    assert_eq!(lock.shapes.len(), held - 1);
    assert!(!lock.generations[0].shapes.contains_key(&op));
}

#[test]
fn an_edited_or_missing_shape_is_refused() {
    let mut lock = ContractLock::new();
    lock.lock_generation(&packed(base()), "2026-12-01", "")
        .unwrap();
    let digest = lock.shapes.keys().next().unwrap().clone();
    let mut edited = lock.clone();
    edited.shapes.get_mut(&digest).unwrap().push(' ');
    assert!(matches!(
        ContractLock::parse(&edited.to_json()),
        Err(LockError::Integrity { .. })
    ));
    lock.shapes.remove(&digest);
    assert!(matches!(
        ContractLock::parse(&lock.to_json()),
        Err(LockError::Dangling { .. })
    ));
}
