use super::*;

/// Every listed method reads back from its spelling in any case; any other
/// spelling is kept as a custom method.
#[test]
fn http_methods_read_back_from_their_spelling() {
    for method in HttpMethod::all() {
        let spelled = method.as_str().to_lowercase();
        assert_eq!(HttpMethod::from_str(&spelled).as_ref(), Some(method));
    }
    assert_eq!(
        HttpMethod::from_str("purge"),
        Some(HttpMethod::Custom("PURGE".to_string()))
    );
    assert_eq!(HttpMethod::from_str(""), None);
}
