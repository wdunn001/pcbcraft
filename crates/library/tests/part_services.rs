//! Part services offer search links only; tests stay offline.
use pcbcraft_library::part_services::{PART_SERVICES, part_service};

#[test]
fn library_tests_use_fixtures_and_never_reach_samacsys() -> Result<(), String> {
    let service = part_service("component-search-engine").ok_or("missing SamacSys row")?;
    assert!(service.archive);
    assert_eq!(
        service.search_url("ESP32-WROOM-32E").as_deref(),
        Some("https://componentsearchengine.com/search?term=ESP32-WROOM-32E")
    );
    for each in &PART_SERVICES {
        let Some(url_ab) = each.search_url("ab") else {
            return Err(format!("{} must build a search link", each.id));
        };
        assert!(url_ab.starts_with("https://"), "{} must use https", each.id);
        let Some(prefix) = url_ab.strip_suffix("ab") else {
            return Err(format!(
                "{} search link must end with the query text",
                each.id
            ));
        };
        let expected_cd = format!("{prefix}cd");
        assert_eq!(
            each.search_url("cd").as_deref(),
            Some(expected_cd.as_str()),
            "{} search stays a static address",
            each.id
        );
    }
    Ok(())
}
