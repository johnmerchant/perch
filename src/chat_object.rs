#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    reason = "cxx-qt generates unsafe FFI glue and its bridge module takes no attribute"
)]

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
        #[qproperty(QVariant, rows)]
        #[qproperty(bool, busy)]
        #[qproperty(bool, empty)]
        #[qproperty(QString, error)]
        #[qproperty(QString, attachment)]
        type FrigateChat = super::FrigateChatRust;

        #[qinvokable]
        fn ask(self: Pin<&mut Self>, text: &QString);

        #[qinvokable]
        fn stop(self: Pin<&mut Self>);

        #[qinvokable]
        fn clear(self: Pin<&mut Self>);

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
    chain: Vec<Value>,
    chain_while_answering: Vec<Value>,
    answer_so_far: String,
    reasoning_so_far: String,
    failed: bool,
    stop: Option<Arc<AtomicBool>>,
}

fn only_what_the_request_takes(messages: &[Value]) -> Vec<Value> {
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

const FRIGATE_ATTACHMENT_PREFIX: &str = "[attached_event:";

pub(crate) fn split_attached(text: &str) -> (&str, &str) {
    text.strip_prefix(FRIGATE_ATTACHMENT_PREFIX)
        .and_then(|rest| rest.split_once("]\n\n"))
        .map_or((text, ""), |(id, text)| (text, id))
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Row {
    User {
        text: String,
        attached: String,
    },
    Tools {
        names: Vec<String>,
        found: Vec<String>,
    },
    Answer {
        text: String,
    },
    Thinking {
        text: String,
    },
    Waiting {
        text: String,
    },
}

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
        let found: Vec<model::FoundObject> = match call.tool() {
            "search_objects" => model::list(&parsed),
            "find_similar_objects" => model::from_value::<model::SimilarObjects>(&parsed).results,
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

fn finished_chain(from_frigate: &[Value], streamed_answer: &str) -> Option<Vec<Value>> {
    if from_frigate
        .last()
        .is_some_and(|m| m["role"] == "assistant")
    {
        Some(from_frigate.to_vec())
    } else if !streamed_answer.is_empty() {
        let mut chain = from_frigate.to_vec();
        chain.push(json!({"role": "assistant", "content": streamed_answer}));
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
        let chain = if r.busy {
            &r.chain_while_answering
        } else {
            &r.chain
        };
        let rows = rows(chain, r.busy, &r.answer_so_far, &r.reasoning_so_far);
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
            text = format!("{FRIGATE_ATTACHMENT_PREFIX}{attachment}]\n\n{text}");
            self.as_mut().set_attachment(QString::default());
        }
        let mut messages = self.rust().chain.clone();
        messages.push(json!({"role": "user", "content": text}));
        let body =
            json!({"messages": only_what_the_request_takes(&messages), "stream": true}).to_string();
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut r = self.as_mut().rust_mut();
            r.chain_while_answering = messages;
            r.answer_so_far.clear();
            r.reasoning_so_far.clear();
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
            let wait = Some(session::GENERATIVE_AI_WAIT);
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
            Some("content") => self.as_mut().rust_mut().answer_so_far.push_str(delta),
            Some("reasoning") => self.as_mut().rust_mut().reasoning_so_far.push_str(delta),
            Some("messages") if chunk["messages"].is_array() => {
                self.as_mut().rust_mut().chain_while_answering = frigate::items(&chunk["messages"]);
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
                if let Some(chain) = finished_chain(&r.chain_while_answering, &r.answer_so_far) {
                    r.chain = chain;
                }
            }
            r.chain_while_answering.clear();
            r.answer_so_far.clear();
            r.reasoning_so_far.clear();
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
    fn rows_leave_out_system_and_tool_messages() {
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
        let as_qml_gets_them = |r: Vec<Row>| serde_json::to_value(r).unwrap();
        assert_eq!(
            as_qml_gets_them(rows(&chain, false, "", "")),
            json!([
                {"kind": "user", "text": "who is this?", "attached": "ev1"},
                {"kind": "tools", "names": ["search_objects", "find_similar_objects"],
                 "found": ["a", "b", "c"]},
                {"kind": "answer", "text": "A visitor."},
            ])
        );
        let waiting = rows(&chain[..2], true, "", "hmm");
        assert_eq!(
            as_qml_gets_them(waiting.into_iter().skip(1).collect()),
            json!([
                {"kind": "thinking", "text": "hmm"},
                {"kind": "waiting", "text": ""}
            ])
        );
    }

    #[test]
    fn reasoning_shows_only_until_the_answer_starts() {
        let answering = rows(&[], true, "A visi", "hmm");
        let text = "A visi".to_owned();
        assert_eq!(answering, [Row::Answer { text }]);
    }

    #[test]
    fn frigates_own_answer_is_kept_over_the_streamed_one() {
        let ended = [
            json!({"role": "user", "content": "hi"}),
            json!({"role": "assistant", "content": "Hello."}),
        ];
        assert_eq!(finished_chain(&ended, "Hel").unwrap(), ended);
    }

    #[test]
    fn what_is_sent_and_kept() {
        let w = only_what_the_request_takes(&[
            json!({"role": "tool", "content": "x", "tool_call_id": "c", "extra": 1}),
        ]);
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
