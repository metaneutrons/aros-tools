//! Distribution is the default. Explicit board selections exercise fixed panels.
pub fn preset() -> &'static str {
    match std::env::var("AROS_TEST_P4_BOARD").as_deref() {
        Ok("guition") | Err(std::env::VarError::NotPresent) => "esp32p4-guition",
        Ok("jc1060p470c-v1") => "esp32p4-jc1060p470c-v1",
        Ok("jc1060p470c-v2") => "esp32p4-jc1060p470c-v2",
        other => panic!("unsupported Guition board selection {other:?}"),
    }
}
