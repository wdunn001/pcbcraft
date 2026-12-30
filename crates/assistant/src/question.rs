//! One question to a model and its answer as text, with no conversation and no tools.
//!
//! Context: filling in a form from a datasheet (issue #1774) needs an answer, not a chat. This
//! uses the same connections, keys and transports as the chat.
//!
//! # Rules
//! - No tools are ever offered, so text inside the question cannot make the model act.
//! - An answer that was cut off or held back is an error, not half a result.
//!
//! # Dependencies
//! - crates/assistant/src/provider.rs (ModelProvider)
//! - crates/assistant/src/api.rs (message shapes, reply parsing)
//!
//! # Do not
//! - Add the reply to a chat transcript.
use crate::api::{reply, stop_note, user_message};
use crate::backend::PromptPart;
use crate::provider::{ChatRequest, Done, ModelProvider};

/// Ask `provider` one question; the answer's text goes to `done`, once.
///
/// # Rules
/// - Never blocks. `done` may run on another thread.
///
/// # Dependencies
/// - crates/assistant/src/provider.rs
pub fn ask(provider: &dyn ModelProvider, system: &str, parts: &[PromptPart], done: Done<String>) {
    let wire = provider.wire();
    let request = ChatRequest {
        system: system.to_owned(),
        messages: vec![user_message(wire, parts)],
        tools: Vec::new(),
    };
    provider.send(
        request,
        Box::new(move |result| {
            done(result.and_then(|body| {
                let answer = reply(wire, &body);
                if let Some(note) = answer.stop.as_deref().and_then(stop_note) {
                    return Err(note.to_owned());
                }
                let text: String = answer
                    .text
                    .into_iter()
                    .filter(|(thinking, _)| !thinking)
                    .map(|(_, text)| text)
                    .collect();
                if text.trim().is_empty() {
                    return Err("The model sent no text.".to_owned());
                }
                Ok(text)
            }));
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Protocol;
    use crate::provider::MemProvider;
    use serde_json::json;
    use std::sync::mpsc::channel;

    fn answer(body: serde_json::Value) -> Option<Result<String, String>> {
        let provider = MemProvider::new(Protocol::OpenAi, vec![Ok(body)]);
        let (tx, rx) = channel();
        ask(
            &provider,
            "Fill in the form.",
            &[PromptPart::Text("page".into())],
            Box::new(move |r| {
                let _ = tx.send(r);
            }),
        );
        rx.try_recv().ok()
    }

    #[test]
    fn a_whole_answer_comes_back_as_text() {
        assert_eq!(
            answer(MemProvider::text_reply("{}")),
            Some(Ok("{}".to_owned()))
        );
    }

    #[test]
    fn a_cut_off_or_empty_answer_is_an_error() {
        let cut = json!({"choices": [{"message": {"content": "{\"pins\": ["}, "finish_reason": "length"}]});
        assert!(matches!(answer(cut), Some(Err(_))));
        assert!(matches!(answer(MemProvider::text_reply(" ")), Some(Err(_))));
    }
}
