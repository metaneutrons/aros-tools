pub fn selected() -> &'static str {
    match std::env::var("AROS_TEST_P4_BOARD").as_deref() {
        Ok("jc1060p470c-v1") => "jc1060p470c-v1",
        Ok("jc1060p470c-v2") | Err(std::env::VarError::NotPresent) => "jc1060p470c-v2",
        other => panic!("unsupported Guition board selection {other:?}"),
    }
}
