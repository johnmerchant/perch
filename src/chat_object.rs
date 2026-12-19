//! `FrigateChat`: a conversation with Frigate's generative AI (Ask).
//!
//! Frigate runs the conversation: it calls its own tools (search, camera
//! status, recaps, a VLM watch) and streams the answer back as
//! newline-delimited JSON. The whole conversation, its system prompt and tool
//! calls included, comes back with each turn and is sent again with the
//! next, as Frigate's web UI does. QML shows `rows`.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only.
#![allow(unsafe_code, clippy::multiple_unsafe_ops_per_block)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The conversation as rows to show: {kind: "user", text, attached}
        /// (a tracked object's id, or ""), {kind: "tools", names, found} (the
        /// tracked objects they found), {kind: "answer", text}, and while an
        /// answer comes in {kind: "thinking", text} and {kind: "waiting"}.
        #[qproperty(QVariant, rows)]
        /// An answer is coming in.
        #[qproperty(bool, busy)]
        /// Nothing has been asked yet.
        #[qproperty(bool, empty)]
        /// Why the last question got no answer, for showing.
        #[qproperty(QString, error)]
        /// A tracked object to ask about with the next question, or "".
        #[qproperty(QString, attachment)]
        type FrigateChat = super::FrigateChatRust;

        /// Ask a question, with `attachment` if there is one.
        #[qinvokable]
        fn ask(self: Pin<&mut Self>, text: &QString);

        /// Stop the answer coming in.
        #[qinvokable]
        fn stop(self: Pin<&mut Self>);

        /// Start a new conversation.
        #[qinvokable]
        fn clear(self: Pin<&mut Self>);

        /// An answer finished (or failed): scroll to it.
        #[qsignal]
        fn answered(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for FrigateChat {}
    impl cxx_qt::Initialize for FrigateChat {}
}

use crate::frigate;
use crate::model;
use crate::session;
use crate::variant::to_variant;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QVariant};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Default)]
pub struct FrigateChatRust {
    rows: QVariant,
    busy: bool,
    empty: bool,
    error: QString,
    attachment: QString,
    /// The conversation so far.
    chain: Vec<Value>,
    /// While an answer comes in: the conversation Frigate sent back so far,
    /// the answer's text and its reasoning, and whether it failed.
    streaming: Vec<Value>,
    text: String,
    reasoning: String,
    failed: bool,
    stop: Option<Arc<AtomicBool>>,
}

/// Only what Frigate's request takes from each message.
fn wire(messages: &[Value]) -> Vec<Value> {
    messages
        .iter()
        .map(|m| {
            let mut w = json!({"role": m["role"], "content": m["content"]});
            for key in ["tool_call_id", "name", "tool_calls"] {
                if frigate::truthy(&m[key]) {
                    w[key] = m[key].clone();
                }
            }
            w
        })
        .collect()
}

const ATTACHED: &str = "[attached_event:";

/// "[`attached_event:ID`]\n\ntext" as (text, ID).
pub(crate) fn split_attached(text: &str) -> (&str, &str) {
    text.strip_prefix(ATTACHED)
        .and_then(|rest| rest.split_once("]\n\n"))
        .map_or((text, ""), |(id, text)| (text, id))
}

/// A row of the conversation as QML shows it (`kind` says which).
#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Row {
    /// A question, and the tracked object attached to it (an id, or "").
    User {
        text: String,
        attached: String,
    },
    /// The tools Frigate used, and the tracked objects they found.
    Tools {
        names: Vec<String>,
        found: Vec<String>,
    },
    Answer {
        text: String,
    },
    /// Frigate's reasoning, while it has no answer yet.
    Thinking {
        text: String,
    },
    Waiting {
        text: String,
    },
}

/// The tracked objects a tool call found: `search_objects` answers with a
/// list of them, `find_similar_objects` with {anchor, results}.
fn found_objects(calls: &[model::ToolCall], responses: &BTreeMap<&str, &Value>) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for call in calls {
        let Some(response) = responses.get(call.id.as_str()) else {
            continue;
        };
        let parsed = match response {
            Value::String(s) => serde_json::from_str(s).unwrap_or(Value::Null),
            v => (*v).clone(),
        };
        let found: Vec<model::Found> = match call.tool() {
            "search_objects" => model::list(&parsed),
            "find_similar_objects" => model::from_value::<model::Similar>(&parsed).results,
            _ => Vec::new(),
        };
        for f in found {
            if !f.id.is_empty() && !ids.contains(&f.id) {
                ids.push(f.id);
            }
        }
    }
    ids
}

/// The conversation as rows: what was asked, the tools Frigate used and
/// what they found, and the answers. System and tool messages stay out.
pub fn rows(chain: &[Value], busy: bool, text: &str, reasoning: &str) -> Vec<Row> {
    let chain: Vec<model::ChatMessage> = chain.iter().map(model::from_value).collect();
    let responses: BTreeMap<&str, &Value> = chain
        .iter()
        .filter(|m| m.role == model::Role::Tool)
        .filter_map(|m| Some((m.tool_call_id.as_deref()?, &m.content)))
        .collect();
    let mut out = Vec::new();
    for m in &chain {
        match m.role {
            model::Role::User => {
                let (text, attached) = split_attached(m.text());
                out.push(Row::User {
                    text: text.to_owned(),
                    attached: attached.to_owned(),
                });
            }
            model::Role::Assistant => {
                if !m.tool_calls.is_empty() {
                    let names = m
                        .tool_calls
                        .iter()
                        .map(model::ToolCall::tool)
                        .filter(|n| !n.is_empty())
                        .map(str::to_owned)
                        .collect();
                    let found = found_objects(&m.tool_calls, &responses);
                    out.push(Row::Tools { names, found });
                }
                if !m.text().trim().is_empty() {
                    out.push(Row::Answer {
                        text: m.text().to_owned(),
                    });
                }
            }
            _ => {}
        }
    }
    if busy {
        if !reasoning.is_empty() && text.is_empty() {
            out.push(Row::Thinking {
                text: reasoning.to_owned(),
            });
        }
        let text = text.to_owned();
        out.push(if text.is_empty() {
            Row::Waiting { text }
        } else {
            Row::Answer { text }
        });
    }
    out
}

/// The conversation to keep once an answer is done: Frigate's, if it ended
/// with the answer, else Frigate's with the streamed text as the answer.
fn finished_chain(streaming: &[Value], text: &str) -> Option<Vec<Value>> {
    if streaming.last().is_some_and(|m| m["role"] == "assistant") {
        Some(streaming.to_vec())
    } else if !text.is_empty() {
        let mut chain = streaming.to_vec();
        chain.push(json!({"role": "assistant", "content": text}));
        Some(chain)
    } else {
        None
    }
}

impl cxx_qt::Initialize for qobject::FrigateChat {
    fn initialize(self: core::pin::Pin<&mut Self>) {
        self.show();
    }
}

impl qobject::FrigateChat {
    fn show(mut self: Pin<&mut Self>) {
        let r = self.rust();
        let chain = if r.busy { &r.streaming } else { &r.chain };
        let rows = rows(chain, r.busy, &r.text, &r.reasoning);
        let empty = r.chain.is_empty() && !r.busy;
        let rows = serde_json::to_value(rows).unwrap_or_default();
        self.as_mut().set_rows(to_variant(&rows));
        self.as_mut().set_empty(empty);
    }

    pub fn ask(mut self: Pin<&mut Self>, text: &QString) {
        let mut text = text.to_string().trim().to_owned();
        if text.is_empty() || self.rust().busy {
            return;
        }
        let attachment = self.attachment().to_string();
        if !attachment.is_empty() {
            // Frigate's own convention: the model fetches the object itself.
            text = format!("{ATTACHED}{attachment}]\n\n{text}");
            self.as_mut().set_attachment(QString::default());
        }
        let mut messages = self.rust().chain.clone();
        messages.push(json!({"role": "user", "content": text}));
        let body = json!({"messages": wire(&messages), "stream": true}).to_string();
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut r = self.as_mut().rust_mut();
            r.streaming = messages;
            r.text.clear();
            r.reasoning.clear();
            r.failed = false;
            r.stop = Some(stop.clone());
        }
        self.as_mut().set_error(QString::default());
        self.as_mut().set_busy(true);
        self.as_mut().show();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            use std::io::BufRead;
            let done = |error: Option<String>| {
                let _ = qt_thread.queue(move |this| this.finish(error));
            };
            let Some(s) = session::current() else {
                return done(Some("Not connected.".into()));
            };
            let wait = Some(std::time::Duration::from_secs(300));
            let mut r = match s.send_waiting(
                "POST",
                "/api/chat/completion",
                Some(body.as_bytes()),
                &[],
                wait,
            ) {
                Ok(r) => r,
                Err(e) => return done(Some(e.to_string())),
            };
            if !r.status().is_success() {
                let status = r.status().as_u16();
                let text = r.body_mut().read_to_string().unwrap_or_default();
                let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                let message = v["error"]
                    .as_str()
                    .or_else(|| v["message"].as_str())
                    .map_or_else(|| format!("Frigate answered HTTP {status}."), str::to_owned);
                return done(Some(message));
            }
            let reader =
                std::io::BufReader::new(r.body_mut().with_config().limit(u64::MAX).reader());
            for line in reader.lines() {
                if stop.load(Ordering::Relaxed) {
                    return done(Some("Stopped.".into()));
                }
                let Ok(line) = line else {
                    return done(Some("The answer was cut off.".into()));
                };
                let Ok(chunk) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let _ = qt_thread.queue(move |this| this.chunk(chunk));
            }
            done(None);
        });
    }

    fn chunk(mut self: Pin<&mut Self>, chunk: Value) {
        let delta = chunk["delta"].as_str().unwrap_or("");
        match chunk["type"].as_str() {
            Some("content") => self.as_mut().rust_mut().text.push_str(delta),
            Some("reasoning") => self.as_mut().rust_mut().reasoning.push_str(delta),
            Some("messages") if chunk["messages"].is_array() => {
                self.as_mut().rust_mut().streaming = frigate::items(&chunk["messages"]);
            }
            Some("error") => {
                let message = chunk["error"]
                    .as_str()
                    .or_else(|| chunk["message"].as_str())
                    .unwrap_or("Frigate could not answer.");
                self.as_mut().rust_mut().failed = true;
                self.as_mut().set_error(QString::from(message));
            }
            _ => return,
        }
        self.show();
    }

    fn finish(mut self: Pin<&mut Self>, error: Option<String>) {
        if let Some(e) = &error {
            self.as_mut().rust_mut().failed = true;
            self.as_mut().set_error(QString::from(e.as_str()));
        }
        {
            let mut r = self.as_mut().rust_mut();
            if !r.failed {
                if let Some(chain) = finished_chain(&r.streaming, &r.text) {
                    r.chain = chain;
                }
            }
            r.streaming.clear();
            r.text.clear();
            r.reasoning.clear();
            r.stop = None;
        }
        self.as_mut().set_busy(false);
        self.as_mut().show();
        self.answered();
    }

    pub fn stop(self: Pin<&mut Self>) {
        if let Some(stop) = &self.rust().stop {
            stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn clear(mut self: Pin<&mut Self>) {
        self.as_mut().stop();
        self.as_mut().rust_mut().chain.clear();
        self.as_mut().set_error(QString::default());
        self.show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_from_a_conversation() {
        let chain = vec![
            json!({"role": "system", "content": "be helpful"}),
            json!({"role": "user", "content": "[attached_event:ev1]\n\nwho is this?"}),
            json!({"role": "assistant", "content": "", "tool_calls": [
                {"id": "c1", "function": {"name": "search_objects"}},
                {"id": "c2", "name": "find_similar_objects"}]}),
            json!({"role": "tool", "tool_call_id": "c1", "content": "[{\"id\": \"a\"}, {\"id\": \"b\"}]"}),
            json!({"role": "tool", "tool_call_id": "c2", "content": {"results": [{"id": "b"}, {"id": "c"}]}}),
            json!({"role": "assistant", "content": "A visitor."}),
        ];
        // What QML receives.
        let shown = |r: Vec<Row>| serde_json::to_value(r).unwrap();
        assert_eq!(
            shown(rows(&chain, false, "", "")),
            json!([
                {"kind": "user", "text": "who is this?", "attached": "ev1"},
                {"kind": "tools", "names": ["search_objects", "find_similar_objects"],
                 "found": ["a", "b", "c"]},
                {"kind": "answer", "text": "A visitor."},
            ])
        );
        let waiting = rows(&chain[..2], true, "", "hmm");
        assert_eq!(
            shown(waiting.into_iter().skip(1).collect()),
            json!([
                {"kind": "thinking", "text": "hmm"},
                {"kind": "waiting", "text": ""}
            ])
        );
    }

    #[test]
    fn what_is_sent_and_kept() {
        let w = wire(&[json!({"role": "tool", "content": "x", "tool_call_id": "c", "extra": 1})]);
        assert_eq!(
            w,
            [json!({"role": "tool", "content": "x", "tool_call_id": "c"})]
        );
        let asked = [json!({"role": "user", "content": "hi"})];
        assert_eq!(finished_chain(&asked, ""), None);
        assert_eq!(finished_chain(&asked, "hello").unwrap().len(), 2);
        assert_eq!(split_attached("plain"), ("plain", ""));
    }
}
