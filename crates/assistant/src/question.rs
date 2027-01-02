//! One question to a model and its answer as text, with no conversation and no tools.
//!
//! Context: filling in a form from a datasheet (issue #1774) needs an answer, not a chat. This
//! uses the same connections, keys and transports as the chat.
//!
//! # Rules
//! - No tools are ever offered, so text inside the question cannot make the model act.
//! - An answer that was cut off or held back is an error, not half a result.
//! - [`Question::cancel`] stops the in-flight request and drops a late answer.
//!
//! # Dependencies
//! - crates/assistant/src/backend.rs (PromptPart)
//! - crates/assistant/src/provider.rs (ModelProvider)
//! - crates/assistant/src/api.rs (message shapes, reply parsing)
//!
//! # Do not
//! - Add the reply to a chat transcript.
use crate::api::{reply, stop_note, user_message};
use crate::backend::{PromptPart, USER_CANCELLED};
use crate::provider::{ChatRequest, Done, ModelProvider};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Handle to one [`ask`] in flight; cancel stops the provider or transport.
#[derive(Clone, Debug)]
pub struct Question {
    stop: Arc<AtomicBool>,
}

impl Question {
    /// Stop the model request; a late answer is not reported to `done`.
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Ask `provider` one question; the answer text goes to `done` when the request ends.
///
/// # Rules
/// - Never blocks. `done` may run on another thread.
/// - Call [`Question::cancel`] to stop; the transport sees the same flag.
/// - After cancel, a late answer is dropped and `done` is not called.
/// - After cancel, `done` still runs once when the result is the user-cancelled error.
///
/// # Dependencies
/// - crates/assistant/src/provider.rs
pub fn ask(
    provider: &dyn ModelProvider,
    system: &str,
    parts: &[PromptPart],
    done: Done<String>,
) -> Question {
    let stop = Arc::new(AtomicBool::new(false));
    let wire = provider.wire();
    let request = ChatRequest {
        system: system.to_owned(),
        messages: vec![user_message(wire, parts)],
        tools: Vec::new(),
        cancel: Some(stop.clone()),
    };
    let dropped = stop.clone();
    provider.send(
        request,
        Box::new(move |result| {
            if dropped.load(Ordering::Relaxed) {
                if matches!(&result, Err(why) if why == USER_CANCELLED) {
                    done(Err(USER_CANCELLED.into()));
                }
                return;
            }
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
    Question { stop }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Protocol;
    use crate::backend::{HttpRequest, HttpResponse, USER_CANCELLED};
    use crate::provider::{CloudProvider, MemKeys, MemProvider, ModelKeyStore, Transport};
    use serde_json::json;
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex};

    const SOURCE: &str = include_str!("question.rs");

    fn ask_doc() -> Result<&'static str, String> {
        let start = SOURCE
            .find("/// Ask `provider`")
            .ok_or("the ask doc comment is missing")?;
        let rest = &SOURCE[start..];
        let end = rest
            .find("pub fn ask")
            .ok_or("the ask function is missing")?;
        Ok(&rest[..end])
    }

    #[test]
    fn ask_doc_says_when_done_runs_after_cancel() -> Result<(), String> {
        let doc = ask_doc()?;
        if !doc.contains("user-cancelled error") {
            return Err("ask should say done runs for the user-cancelled error".into());
        }
        if !doc.contains("`done` still runs") {
            return Err("ask should say when done still runs after cancel".into());
        }
        Ok(())
    }

    #[test]
    fn ask_doc_says_late_answer_dropped_matches_module_rule() -> Result<(), String> {
        let doc = ask_doc()?;
        if !doc.contains("a late answer is dropped") || !doc.contains("`done` is not called") {
            return Err("ask should say a late answer is dropped without calling done".into());
        }
        if !SOURCE.contains("drops a late answer") {
            return Err("the module rule should drop a late answer after cancel".into());
        }
        Ok(())
    }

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

    /// Keeps the request and its callback until the test answers it.
    #[derive(Default)]
    struct HeldTransport(Mutex<Option<(HttpRequest, Done<HttpResponse>)>>);

    /// Contract: crates/assistant/src/provider.rs
    impl Transport for HeldTransport {
        fn send(&self, request: HttpRequest, done: Done<HttpResponse>) {
            if let Ok(mut slot) = self.0.lock() {
                *slot = Some((request, done));
            }
        }
    }

    #[test]
    fn pressing_stop_reaches_the_transport_cancel_flag() -> Result<(), String> {
        let keys = Arc::new(MemKeys::default());
        keys.set("k", "test-key").map_err(|e| e.to_string())?;
        let transport = Arc::new(HeldTransport::default());
        let provider = CloudProvider::new(
            Protocol::OpenAi,
            "https://example.test/v1",
            "m",
            Some("k".into()),
            keys,
            transport.clone(),
        );
        let (tx, rx) = channel();
        let question = ask(
            &provider,
            "s",
            &[PromptPart::Text("page".into())],
            Box::new(move |r| {
                let _ = tx.send(r);
            }),
        );
        let held = transport.0.lock().map_err(|e| e.to_string())?.take();
        let (request, done) = held.ok_or("nothing reached the transport")?;
        assert!(request.cancel.is_some());
        assert!(!request.user_cancelled());
        question.cancel();
        assert!(request.user_cancelled());
        done(Err(USER_CANCELLED.into()));
        let got = rx.try_recv().map_err(|e| e.to_string())?;
        assert_eq!(got.err().as_deref(), Some(USER_CANCELLED));
        Ok(())
    }

    /// Keeps the callback until the test answers it.
    #[derive(Default)]
    struct HeldProvider(Mutex<Option<Done<serde_json::Value>>>);

    /// Contract: crates/assistant/src/provider.rs
    impl ModelProvider for HeldProvider {
        fn kind(&self) -> crate::provider::ProviderKind {
            crate::provider::ProviderKind::Cloud
        }
        fn wire(&self) -> Protocol {
            Protocol::OpenAi
        }
        fn label(&self) -> String {
            "held".into()
        }
        fn send(&self, _request: ChatRequest, done: Done<serde_json::Value>) {
            if let Ok(mut slot) = self.0.lock() {
                *slot = Some(done);
            }
        }
    }

    #[test]
    fn pressing_stop_sends_no_follow_on_answer_after_cancel() -> Result<(), String> {
        let provider = HeldProvider::default();
        let (tx, rx) = channel();
        let question = ask(
            &provider,
            "s",
            &[PromptPart::Text("one".into())],
            Box::new(move |r| {
                let _ = tx.send(r);
            }),
        );
        question.cancel();
        let held = provider.0.lock().map_err(|e| e.to_string())?.take();
        let done = held.ok_or("nothing reached the provider")?;
        done(Ok(MemProvider::text_reply("late")));
        assert!(rx.try_recv().is_err(), "a late answer was delivered");
        Ok(())
    }
}
