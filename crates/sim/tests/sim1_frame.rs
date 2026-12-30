//! SIM-1 frame tests. They are ignored until the fill-in issues wire the code.

const NOT_BUILT_SIM_19: &str = "not built yet: SIM-1-19";
const NOT_BUILT_SIM_20: &str = "not built yet: SIM-1-20";
const NOT_BUILT_SIM_21: &str = "not built yet: SIM-1-21";

#[test]
#[ignore = "built in SIM-1-19, #487"]
fn plot_log_axis_labels_per_decade() -> Result<(), String> {
    assert!(NOT_BUILT_SIM_19.contains("SIM-1-19"));
    Err(NOT_BUILT_SIM_19.to_string())
}

#[test]
#[ignore = "built in SIM-1-19, #487"]
fn plot_trace_limit_sixteen() -> Result<(), String> {
    assert!(NOT_BUILT_SIM_19.contains("SIM-1-19"));
    Err(NOT_BUILT_SIM_19.to_string())
}

#[test]
#[ignore = "built in SIM-1-19, #487"]
fn plot_axis_mapping_hand_values() -> Result<(), String> {
    assert!(NOT_BUILT_SIM_19.contains("SIM-1-19"));
    Err(NOT_BUILT_SIM_19.to_string())
}

#[test]
#[ignore = "built in SIM-1-20, #487"]
fn run_list_shows_states_as_text() -> Result<(), String> {
    assert!(NOT_BUILT_SIM_20.contains("SIM-1-20"));
    Err(NOT_BUILT_SIM_20.to_string())
}

#[test]
#[ignore = "built in SIM-1-21, #487"]
fn rail_properties_edit_keeps_override() -> Result<(), String> {
    assert!(NOT_BUILT_SIM_21.contains("SIM-1-21"));
    Err(NOT_BUILT_SIM_21.to_string())
}
