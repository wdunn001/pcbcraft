use pcbcraft_engine::Session;
use serde_json::json;

#[test]
fn a_newcomer_lists_glossary_terms_with_an_empty_query() -> Result<(), String> {
    let mut session = Session::default();
    let out = session
        .execute("help.glossary", json!({"query": "", "limit": 256}), None)
        .map_err(|e| e.to_string())?;
    let hits = out["result"]["hits"].as_array().ok_or("hits array")?;
    assert!(
        hits.len() > 20,
        "the browse list includes many glossary terms"
    );
    assert!(
        hits.iter().all(|h| h["kind"].as_str() == Some("term")),
        "browse returns glossary terms only"
    );
    assert_eq!(
        hits.len(),
        pcbcraft_calc::TERMS.len(),
        "browse lists every glossary term"
    );
    let narrow = session
        .execute("help.glossary", json!({"query": "via", "limit": 256}), None)
        .map_err(|e| e.to_string())?;
    let narrow_hits = narrow["result"]["hits"].as_array().ok_or("hits array")?;
    assert!(
        narrow_hits.len() < hits.len(),
        "a via search returns fewer hits than the full browse list"
    );
    Ok(())
}

#[test]
fn a_newcomer_searches_the_glossary_for_a_term() -> Result<(), String> {
    let mut session = Session::default();
    let out = session
        .execute(
            "help.glossary",
            json!({"query": "thicker track", "limit": 40}),
            None,
        )
        .map_err(|e| e.to_string())?;
    let hits = out["result"]["hits"].as_array().ok_or("hits array")?;
    let ids: Vec<&str> = hits.iter().filter_map(|h| h["id"].as_str()).collect();
    assert!(
        ids.contains(&"track_width"),
        "track_width appears in results"
    );
    assert!(
        ids.contains(&"track.set_width"),
        "the related command appears in results"
    );
    Ok(())
}

#[test]
fn a_newcomer_looks_up_one_term_by_id() -> Result<(), String> {
    let mut session = Session::default();
    let out = session
        .execute("help.term", json!({"id": "voltage"}), None)
        .map_err(|e| e.to_string())?;
    assert_eq!(
        out["result"]["id"].as_str(),
        Some("voltage"),
        "the term id is returned"
    );
    assert!(
        out["result"]["short"].as_str().is_some(),
        "the short definition is returned"
    );
    Ok(())
}

#[test]
fn a_newcomer_gets_an_error_for_an_unknown_term_id() -> Result<(), String> {
    let mut session = Session::default();
    let err = session
        .execute("help.term", json!({"id": "not_a_real_term_id"}), None)
        .map_err(|e| e.to_string());
    assert!(
        err.is_err_and(|e| e.contains("not_a_real_term_id")),
        "the error names the unknown id"
    );
    Ok(())
}

#[test]
fn a_newcomer_reads_help_after_undo_and_can_still_redo() -> Result<(), String> {
    let mut session = Session::default();
    session
        .execute("board.resize", json!({"width": 73.0, "height": 41.0}), None)
        .map_err(|e| e.to_string())?;
    session.undo().map_err(|e| e.to_string())?;
    let revision = session.revision;
    for (command, params) in [
        ("help.glossary", json!({"query": "", "limit": 256})),
        ("help.glossary", json!({"query": "via", "limit": 50})),
        ("help.term", json!({"id": "via"})),
    ] {
        session
            .execute(command, params, Some(revision))
            .map_err(|e| e.to_string())?;
        assert_eq!(
            session.revision, revision,
            "{command} is a lookup, so the design keeps its revision"
        );
        assert!(
            session.can_redo(),
            "{command} must not throw away the undone edit"
        );
        assert!(!session.can_undo(), "{command} must not add an undo step");
    }
    session.redo().map_err(|e| e.to_string())?;
    assert_eq!(
        session.project.board.width, 73.0,
        "redo brings the undone board size back"
    );
    Ok(())
}
