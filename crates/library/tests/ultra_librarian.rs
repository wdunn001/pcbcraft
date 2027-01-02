//! Ultra Librarian is a download-by-hand part service: search links only, no live API.
use pcbcraft_library::part_services::{PART_SERVICES, part_service};
use pcbcraft_library::source_hosts::DOCUMENTED_HOSTS;
use std::path::PathBuf;

const PART_SERVICES_HEADING: &str = "## Part services";
const ULTRA_LIBRARIAN_ROW_PREFIX: &str = "| Ultra Librarian |";
const MISSING_ROW_ERR: &str = "Ultra Librarian row missing from part services table";
const EUA_ERR: &str =
    "library-tab.md should mention the end user agreement in the Ultra Librarian row";
const ACCOUNT_ERR: &str =
    "library-tab.md should say downloads need an account in the Ultra Librarian row";
const PUBLIC_INTERFACE_ERR: &str =
    "library-tab.md should say Ultra Librarian has no public interface in the Ultra Librarian row";

fn part_services_section(text: &str) -> Result<&str, String> {
    let after = text
        .split(PART_SERVICES_HEADING)
        .nth(1)
        .ok_or_else(|| "part services section missing from library-tab.md".to_string())?;
    match after.find("\n## ") {
        Some(pos) => Ok(after[..pos].trim_end()),
        None => Ok(after.trim_end()),
    }
}

fn ultra_librarian_row(text: &str) -> Result<&str, String> {
    let section = part_services_section(text)?;
    section
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(ULTRA_LIBRARIAN_ROW_PREFIX))
        .ok_or_else(|| MISSING_ROW_ERR.to_string())
}

fn assert_ultra_librarian_terms_link_and_interface(row: &str) -> Result<(), String> {
    if !row.contains("app.ultralibrarian.com") {
        return Err(
            "library-tab.md should link to the Ultra Librarian site in the Ultra Librarian row"
                .to_string(),
        );
    }
    let lower = row.to_lowercase();
    if !lower.contains("end user agreement") {
        return Err(EUA_ERR.to_string());
    }
    if !lower.contains("need an account") {
        return Err(ACCOUNT_ERR.to_string());
    }
    if !row.contains("No public interface") {
        return Err(PUBLIC_INTERFACE_ERR.to_string());
    }
    Ok(())
}

#[test]
fn each_of_the_four_error_messages_is_defined_only_once_in_ultra_librarian_rs() -> Result<(), String>
{
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/ultra_librarian.rs");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    for msg in [MISSING_ROW_ERR, EUA_ERR, ACCOUNT_ERR, PUBLIC_INTERFACE_ERR] {
        let count = text.matches(msg).count();
        if count != 1 {
            return Err(format!(
                "expected {msg:?} exactly once in ultra_librarian.rs, found {count}"
            ));
        }
    }
    Ok(())
}

#[test]
fn helpers_return_shared_constants_for_all_four_ultra_librarian_errors() -> Result<(), String> {
    let missing = ultra_librarian_row("## Part services\n| Other | x | y |\n")
        .err()
        .ok_or("expected missing row")?;
    assert_eq!(missing, MISSING_ROW_ERR);

    let bad_eua = "\
## Part services
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) downloads need an account. No public interface is documented. \
";
    let row = ultra_librarian_row(bad_eua)?;
    assert_eq!(
        assert_ultra_librarian_terms_link_and_interface(row).err(),
        Some(EUA_ERR.to_string())
    );

    let bad_account = "\
## Part services
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) shows the end user agreement. No public interface is documented. \
";
    let row = ultra_librarian_row(bad_account)?;
    assert_eq!(
        assert_ultra_librarian_terms_link_and_interface(row).err(),
        Some(ACCOUNT_ERR.to_string())
    );

    let bad_iface = "\
## Part services
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) shows the end user agreement; downloads need an account. \
";
    let row = ultra_librarian_row(bad_iface)?;
    assert_eq!(
        assert_ultra_librarian_terms_link_and_interface(row).err(),
        Some(PUBLIC_INTERFACE_ERR.to_string())
    );
    Ok(())
}

#[test]
fn subsection_heading_does_not_end_part_services_section() -> Result<(), String> {
    let text = "\
## Part services
### Subsection
| A | b |
## Next
| C | d |
";
    let section = part_services_section(text)?;
    assert!(section.contains("### Subsection"));
    assert!(section.contains("| A | b |"));
    assert!(!section.contains("## Next"));
    assert!(!section.contains("| C | d |"));
    Ok(())
}

#[test]
fn ultra_librarian_row_found_with_subsection_before_table() -> Result<(), String> {
    let text = "\
## Part services
### Notes
| Other | x | unrelated |
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) shows the end user agreement; downloads need an account. No public interface is documented. \
## Next
| C | d |
";
    let row = ultra_librarian_row(text)?;
    assert_ultra_librarian_terms_link_and_interface(row)
}

#[test]
fn part_services_section_stops_at_next_heading() -> Result<(), String> {
    let text = "\
## Part services
| A | b |
## Next
| C | d |
";
    let section = part_services_section(text)?;
    assert!(section.contains("| A | b |"));
    assert!(!section.contains("## Next"));
    assert!(!section.contains("| C | d |"));
    Ok(())
}

#[test]
fn ultra_librarian_row_in_later_section_does_not_satisfy_part_services_lookup() -> Result<(), String>
{
    let text = "\
## Part services
| Other | x | unrelated |

## Later section
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) shows the end user agreement; downloads need an account. No public interface is documented. \
";
    assert!(ultra_librarian_row(text).is_err());
    Ok(())
}

#[test]
fn terms_and_interface_documented_before_implementation() -> Result<(), String> {
    let docs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/library-tab.md");
    let text = std::fs::read_to_string(&docs).map_err(|e| e.to_string())?;
    let row = ultra_librarian_row(&text)?;
    assert_ultra_librarian_terms_link_and_interface(row)
}

#[test]
fn only_ultra_librarian_row_is_used_for_terms_link_and_interface_checks() -> Result<(), String> {
    let text = "\
## Part services
| Other | x | unrelated |
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) shows the end user agreement; downloads need an account. No public interface is documented. \
";
    let row = ultra_librarian_row(text)?;
    assert_ultra_librarian_terms_link_and_interface(row)
}

#[test]
fn terms_and_interface_documented_fails_when_ultra_librarian_row_is_missing() -> Result<(), String>
{
    let text = "\
## Part services
| Other | x | No public interface is documented. app.ultralibrarian.com end user agreement Register |
";
    let err = ultra_librarian_row(text)
        .err()
        .ok_or("expected missing row error")?;
    assert_eq!(err, MISSING_ROW_ERR);
    Ok(())
}

#[test]
fn terms_and_interface_documented_fails_when_no_public_interface_removed_from_ultra_librarian_row()
-> Result<(), String> {
    let text = "\
## Part services
| Component Search Engine | x | No public interface is documented. |
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) shows the end user agreement; downloads need an account. \
";
    let row = ultra_librarian_row(text)?;
    let err = assert_ultra_librarian_terms_link_and_interface(row)
        .err()
        .ok_or("expected public interface error")?;
    assert_eq!(err, PUBLIC_INTERFACE_ERR);
    Ok(())
}

#[test]
fn terms_and_interface_documented_fails_when_end_user_agreement_removed_from_ultra_librarian_row()
-> Result<(), String> {
    let text = "\
## Part services
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) downloads need an account. No public interface is documented. \
";
    let row = ultra_librarian_row(text)?;
    let err = assert_ultra_librarian_terms_link_and_interface(row)
        .err()
        .ok_or("expected end user agreement error")?;
    assert_eq!(err, EUA_ERR);
    Ok(())
}

#[test]
fn terms_and_interface_documented_fails_when_account_wording_removed_from_ultra_librarian_row()
-> Result<(), String> {
    let text = "\
## Part services
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) shows the end user agreement. No public interface is documented. \
";
    let row = ultra_librarian_row(text)?;
    let err = assert_ultra_librarian_terms_link_and_interface(row)
        .err()
        .ok_or("expected account wording error")?;
    assert_eq!(err, ACCOUNT_ERR);
    Ok(())
}

#[test]
fn terms_and_interface_documented_fails_when_account_or_terms_wording_removed_from_ultra_librarian_row()
-> Result<(), String> {
    let text = "\
## Part services
| Ultra Librarian | Search link | [Registration](https://app.ultralibrarian.com/Account/Register) only. No public interface is documented. \
";
    let row = ultra_librarian_row(text)?;
    let err = assert_ultra_librarian_terms_link_and_interface(row)
        .err()
        .ok_or("expected end user agreement error when terms prose removed")?;
    assert_eq!(err, EUA_ERR);
    Ok(())
}

#[test]
fn ultra_librarian_search_link_encodes_the_part_number() -> Result<(), String> {
    let service = part_service("ultra-librarian").ok_or("ultra-librarian missing")?;
    assert!(service.archive);
    assert_eq!(service.name, "Ultra Librarian");
    assert_eq!(
        service.search_url("LM358").as_deref(),
        Some("https://app.ultralibrarian.com/search?queryText=LM358")
    );
    assert_eq!(
        service.search_url("a b/c").as_deref(),
        Some("https://app.ultralibrarian.com/search?queryText=a%20b%2Fc")
    );
    Ok(())
}

#[test]
fn fixtures_never_contact_ultra_librarian_service() -> Result<(), String> {
    assert!(
        !DOCUMENTED_HOSTS
            .iter()
            .any(|host| host.contains("ultralibrarian")),
        "Ultra Librarian must not be a documented fetch host"
    );
    let service = part_service("ultra-librarian").ok_or("ultra-librarian missing")?;
    let url = service.search_url("X").ok_or("search url missing")?;
    assert!(
        url.starts_with("https://app.ultralibrarian.com/search?queryText="),
        "expected a search page only, got {url}"
    );
    assert!(
        PART_SERVICES.iter().any(|s| s.id == "ultra-librarian"),
        "Ultra Librarian should stay in the part service table"
    );
    Ok(())
}
