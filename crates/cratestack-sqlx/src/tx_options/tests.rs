use super::*;

#[test]
fn timeouts_round_up_to_whole_milliseconds() {
    assert_eq!(timeout_ms(Duration::ZERO), 0);
    assert_eq!(timeout_ms(Duration::from_micros(1)), 1);
    assert_eq!(timeout_ms(Duration::from_millis(1500)), 1500);
}

#[test]
fn validate_refuses_an_oversized_timeout_and_a_contradiction() {
    let too_long = TxOptions::new().lock_timeout(Duration::from_secs(3_000_000));
    assert!(too_long.validate().is_err());
    let clash = TxOptions::new()
        .isolation(TransactionIsolation::Serializable)
        .expect_isolation(TransactionIsolation::ReadCommitted);
    assert!(clash.validate().is_err());
    assert!(TxOptions::new().read_only().validate().is_ok());
}

#[test]
fn inherit_only_allows_the_assertion_alone() {
    let expect = TxOptions::new().expect_isolation(TransactionIsolation::ReadCommitted);
    assert!(expect.require_inherit_only().is_ok());
    assert!(TxOptions::new().read_only().require_inherit_only().is_err());
}
