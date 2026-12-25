use serde::de::{DeserializeOwned, Deserializer};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub fn lenient<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let v = Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

fn lenient_map<'de, D, T>(d: D) -> Result<BTreeMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let Value::Object(m) = Value::deserialize(d)? else {
        return Ok(BTreeMap::new());
    };
    Ok(m.into_iter()
        .map(|(k, v)| (k, serde_json::from_value(v).unwrap_or_default()))
        .collect())
}

fn lenient_list<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let Value::Array(a) = Value::deserialize(d)? else {
        return Ok(Vec::new());
    };
    Ok(a.into_iter()
        .map(|v| serde_json::from_value(v).unwrap_or_default())
        .collect())
}

pub fn from_value<T: DeserializeOwned + Default>(v: &Value) -> T {
    T::deserialize(v).unwrap_or_default()
}

#[derive(Deserialize, Default, Debug)]
pub struct Config {
    #[serde(default, deserialize_with = "lenient_map")]
    pub cameras: BTreeMap<String, Camera>,
    #[serde(default, deserialize_with = "lenient")]
    pub objects: Objects,
    #[serde(default, rename = "genai")]
    pub genai_one_or_named: Value,
    #[serde(default, deserialize_with = "lenient")]
    pub semantic_search: Enabled,
    #[serde(default, deserialize_with = "lenient")]
    pub face_recognition: Enabled,
    #[serde(default, deserialize_with = "lenient")]
    pub lpr: Enabled,
}

#[derive(Deserialize, Default, Debug)]
pub struct Camera {
    #[serde(default, deserialize_with = "lenient")]
    pub enabled_in_config: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub friendly_name: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub ui: CameraUi,
    #[serde(default, deserialize_with = "lenient")]
    pub objects: Objects,
    #[serde(default, deserialize_with = "lenient")]
    pub zones: BTreeMap<String, Value>,
    #[serde(default, deserialize_with = "lenient")]
    pub live: Live,
    #[serde(default, deserialize_with = "lenient")]
    pub onvif: Onvif,
    #[serde(default, deserialize_with = "lenient")]
    pub detect: Detect,
}

#[derive(Deserialize, Default, Debug)]
pub struct CameraUi {
    #[serde(default, deserialize_with = "lenient")]
    pub dashboard: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub order: i64,
}

#[derive(Deserialize, Default, Debug)]
pub struct Objects {
    #[serde(default, deserialize_with = "lenient")]
    pub track: Vec<String>,
}

#[derive(Deserialize, Default, Debug)]
pub struct Live {
    #[serde(default, deserialize_with = "lenient")]
    pub streams: Map<String, Value>,
}

#[derive(Deserialize, Default, Debug)]
pub struct Detect {
    #[serde(default, deserialize_with = "lenient")]
    pub width: u32,
    #[serde(default, deserialize_with = "lenient")]
    pub height: u32,
    #[serde(default, deserialize_with = "lenient")]
    pub fps: u32,
}

#[derive(Deserialize, Default, Debug)]
pub struct Onvif {
    #[serde(default, deserialize_with = "lenient")]
    pub host: String,
}

#[derive(Deserialize, Default, Debug)]
pub struct Enabled {
    #[serde(default, deserialize_with = "lenient")]
    pub enabled: bool,
}

#[derive(Deserialize, Default, Debug)]
pub struct GenAiProvider {
    #[serde(skip)]
    pub name: String,
    #[serde(default, deserialize_with = "lenient")]
    pub model: String,
    #[serde(default, deserialize_with = "lenient")]
    pub provider: String,
    #[serde(default, deserialize_with = "lenient")]
    pub roles: Option<Vec<String>>,
}

impl Config {
    pub fn genai_providers(&self) -> Vec<GenAiProvider> {
        match &self.genai_one_or_named {
            g if g.get("provider").is_some() => vec![from_value(g)],
            Value::Object(m) => m
                .iter()
                .map(|(name, p)| GenAiProvider {
                    name: name.clone(),
                    ..from_value(p)
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Deserialize, Default, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Alert,
    Detection,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Default, Debug, Clone)]
pub struct Review {
    #[serde(default, deserialize_with = "lenient")]
    pub id: String,
    #[serde(default, deserialize_with = "lenient")]
    pub camera: String,
    #[serde(default, deserialize_with = "lenient")]
    pub start_time: f64,
    #[serde(default, deserialize_with = "lenient")]
    pub end_time: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub severity: Severity,
    #[serde(default, deserialize_with = "lenient")]
    pub has_been_reviewed: bool,
    #[serde(default, deserialize_with = "lenient")]
    pub data: ReviewData,
}

#[derive(Deserialize, Default, Debug, Clone)]
pub struct ReviewData {
    #[serde(default, deserialize_with = "lenient")]
    pub objects: Vec<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub audio: Vec<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub zones: Vec<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub metadata: Option<ReviewMetadata>,
}

#[derive(Deserialize, Default, Debug, Clone)]
pub struct ReviewMetadata {
    #[serde(default, deserialize_with = "lenient")]
    pub title: String,
    #[serde(default, rename = "shortSummary", deserialize_with = "lenient")]
    pub short_summary: String,
    #[serde(default, deserialize_with = "lenient")]
    pub potential_threat_level: f64,
}

#[derive(Deserialize, Default, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum UpdateKind {
    New,
    Update,
    End,
    Genai,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Default, Debug, Clone)]
pub struct ReviewUpdate {
    #[serde(default, rename = "type", deserialize_with = "lenient")]
    pub kind: UpdateKind,
    #[serde(default, deserialize_with = "lenient")]
    pub before: Option<Review>,
    #[serde(default, deserialize_with = "lenient")]
    pub after: Review,
}

pub fn reviews(v: &Value) -> Vec<Review> {
    list(v)
}

#[derive(Deserialize, Default, Debug)]
pub struct ReviewSummary {
    #[serde(default, rename = "last24Hours", deserialize_with = "lenient")]
    pub last_24_hours: Option<DayCounts>,
}

#[derive(Deserialize, Default, Debug)]
pub struct DayCounts {
    #[serde(default, deserialize_with = "lenient")]
    pub total_alert: i64,
    #[serde(default, deserialize_with = "lenient")]
    pub reviewed_alert: i64,
    #[serde(default, deserialize_with = "lenient")]
    pub total_detection: i64,
    #[serde(default, deserialize_with = "lenient")]
    pub reviewed_detection: i64,
}

#[derive(Deserialize, Default, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Default, Debug, Clone)]
pub struct ChatMessage {
    #[serde(default, deserialize_with = "lenient")]
    pub role: Role,
    #[serde(default)]
    pub content: Value,
    #[serde(default, deserialize_with = "lenient_list")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, deserialize_with = "lenient")]
    pub tool_call_id: Option<String>,
}

impl ChatMessage {
    pub fn text(&self) -> &str {
        self.content.as_str().unwrap_or("")
    }
}

#[derive(Deserialize, Default, Debug, Clone)]
pub struct ToolCall {
    #[serde(default, deserialize_with = "lenient")]
    pub id: String,
    #[serde(default, deserialize_with = "lenient")]
    pub function: ToolFunction,
    #[serde(default, rename = "name", deserialize_with = "lenient")]
    pub name_in_older_answers: String,
}

#[derive(Deserialize, Default, Debug, Clone)]
pub struct ToolFunction {
    #[serde(default, deserialize_with = "lenient")]
    pub name: String,
}

impl ToolCall {
    pub fn tool(&self) -> &str {
        if self.function.name.is_empty() {
            &self.name_in_older_answers
        } else {
            &self.function.name
        }
    }
}

#[derive(Deserialize, Default, Debug, Clone)]
pub struct FoundObject {
    #[serde(default, deserialize_with = "lenient")]
    pub id: String,
}

#[derive(Deserialize, Default, Debug)]
pub struct SimilarObjects {
    #[serde(default, deserialize_with = "lenient_list")]
    pub results: Vec<FoundObject>,
}

pub fn list<T: DeserializeOwned + Default>(v: &Value) -> Vec<T> {
    lenient_list(v.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn odd_fields_fall_back_alone() {
        let c: Config = from_value(&json!({
            "cameras": {
                "good": {"friendly_name": "Good", "ui": {"order": 2}, "zones": {"z": {}}},
                "odd": {"friendly_name": 7, "ui": "nonsense", "live": {"streams": ["x"]}},
                "broken": "not a camera"
            },
            "semantic_search": {"enabled": "yes"}
        }));
        assert_eq!(c.cameras["good"].friendly_name.as_deref(), Some("Good"));
        assert_eq!(c.cameras["good"].ui.order, 2);
        assert_eq!(c.cameras["odd"].friendly_name, None);
        assert_eq!(c.cameras["odd"].ui.order, 0);
        assert!(c.cameras["odd"].live.streams.is_empty());
        assert!(c.cameras.contains_key("broken"));
        assert!(!c.semantic_search.enabled);
    }

    #[test]
    fn streams_keep_the_configs_order_main_first() {
        let c: Config = from_value(&json!({"cameras": {"a": {"live": {"streams":
            {"Zulu main": "a_main", "Alpha sub": "a_sub"}}}}}));
        let order: Vec<&str> = c.cameras["a"]
            .live
            .streams
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(order, ["Zulu main", "Alpha sub"]);
    }

    #[test]
    fn a_review_still_going_has_no_end_time() {
        let going: Review = from_value(&json!({"id": "a", "end_time": null}));
        assert_eq!(going.end_time, None);
        let over: Review = from_value(&json!({"id": "a", "end_time": 12.5}));
        assert_eq!(over.end_time, Some(12.5));
    }

    #[test]
    fn reviews_and_updates() {
        let u: ReviewUpdate = from_value(&json!({"type": "update",
            "before": {"severity": "detection"},
            "after": {"id": "1", "severity": "alert", "start_time": "soon",
                      "data": {"objects": ["person"], "metadata": {"shortSummary": "A visitor"}}}}));
        assert_eq!(u.kind, UpdateKind::Update);
        assert_eq!(u.before.map(|b| b.severity), Some(Severity::Detection));
        assert_eq!(u.after.severity, Severity::Alert);
        assert_eq!(u.after.start_time, 0.0);
        assert_eq!(
            u.after.data.metadata.map(|m| m.short_summary).as_deref(),
            Some("A visitor")
        );
        let list = reviews(&json!([{"id": "a", "severity": "weird"}, 5, {"id": "b"}]));
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].severity, Severity::Other);
        assert_eq!(list[1].id, "");
        assert_eq!(reviews(&json!({"not": "a list"})).len(), 0);
    }
}
