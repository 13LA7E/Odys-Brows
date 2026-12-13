//! The real OS secret store (the Secret Service on Linux, Credential Manager on Windows). Ignored
//! by default because it writes to the user's own keyring; CI runs it against a throwaway one:
//!   cargo test -p vault --test secret_service -- --ignored

#[test]
#[ignore = "writes to the real OS keyring; run it on purpose"]
fn real_store_round_trip() {
    let name = format!("round-trip-test-{}", std::process::id());
    vault::secrets::set(&name, "value").expect("set");
    let got = vault::secrets::get(&name);
    vault::secrets::delete(&name).expect("delete");
    assert_eq!(got.expect("get").as_deref(), Some("value"));
    assert_eq!(vault::secrets::get(&name).expect("get after delete"), None);
}
