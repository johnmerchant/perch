//! JSON to and from `QVariant`, so Rust can hand QML Frigate's answers as
//! real values (objects, arrays, numbers) and take QML's back, with no JSON
//! text for QML to parse.

use cxx_qt_lib::{QList, QMap, QMapPair_QString_QVariant, QString, QStringList, QVariant};
use serde_json::{Map, Number, Value};

pub type QVariantMap = QMap<QMapPair_QString_QVariant>;

pub fn to_variant(value: &Value) -> QVariant {
    match value {
        Value::Null => QVariant::default(),
        Value::Bool(b) => QVariant::from(b),
        Value::Number(n) => match n.as_i64().and_then(|i| i32::try_from(i).ok()) {
            Some(i) => QVariant::from(&i),
            None => QVariant::from(&n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => QVariant::from(&QString::from(s.as_str())),
        Value::Array(items) => {
            let mut list = QList::<QVariant>::default();
            for item in items {
                list.append(to_variant(item));
            }
            QVariant::from(&list)
        }
        Value::Object(fields) => {
            let mut map = QVariantMap::default();
            for (key, item) in fields {
                map.insert(QString::from(key.as_str()), to_variant(item));
            }
            QVariant::from(&map)
        }
    }
}

pub fn from_variant(variant: &QVariant) -> Value {
    if variant.is_null() || !variant.is_valid() {
        return Value::Null;
    }
    match variant.type_name() {
        "bool" => Value::Bool(variant.value_or_default::<bool>()),
        "int" | "short" | "qlonglong" | "long" => {
            Value::Number(variant.value_or_default::<i64>().into())
        }
        "uint" | "ushort" | "qulonglong" | "ulong" => {
            Value::Number(variant.value_or_default::<u64>().into())
        }
        "double" | "float" => number(variant.value_or_default::<f64>()),
        "QString" => Value::String(variant.value_or_default::<QString>().to_string()),
        "QStringList" => Value::Array(
            variant
                .value_or_default::<QStringList>()
                .iter()
                .map(|s| Value::String(s.to_string()))
                .collect(),
        ),
        _ => {
            // QVariantMap, QVariantList, and what QML passes for its own
            // objects and arrays (QJSValue), which converts to them.
            if let Some(map) = variant.value::<QVariantMap>() {
                if !map.is_empty() || variant.type_name() == "QVariantMap" {
                    return Value::Object(
                        map.iter()
                            .map(|(k, v)| (k.to_string(), from_variant(v)))
                            .collect::<Map<_, _>>(),
                    );
                }
            }
            if let Some(list) = variant.value::<QList<QVariant>>() {
                return Value::Array(list.iter().map(from_variant).collect());
            }
            match variant.value::<QString>() {
                Some(s) => Value::String(s.to_string()),
                None => Value::Null,
            }
        }
    }
}

fn number(f: f64) -> Value {
    Number::from_f64(f).map_or(Value::Null, Value::Number)
}

pub fn string_list<S: AsRef<str>>(items: impl IntoIterator<Item = S>) -> QStringList {
    let mut list = QList::<QString>::default();
    for s in items {
        list.append(QString::from(s.as_ref()));
    }
    QStringList::from(&list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn round_trip(v: &Value) -> Value {
        from_variant(&to_variant(v))
    }

    #[test]
    fn json_survives_the_trip_to_qml_and_back() {
        let v = json!({
            "id": "1718000000.1-abc", "count": 3, "big": 9_000_000_000_i64,
            "time": 1.718e9, "half": 0.5, "on": true, "off": false, "none": null,
            "name": "Front Door 🐦", "empty": "", "list": [1, "two", [3], {"four": 4}],
            "nested": {"a": {"b": []}},
        });
        let back = round_trip(&v);
        // Numbers come back as numbers, whole ones whole (i32 or f64 on the
        // way through), and nothing else changes.
        assert_eq!(back["count"], json!(3));
        assert_eq!(back["big"].as_f64(), Some(9e9));
        assert_eq!(back["time"].as_f64(), Some(1.718e9));
        for k in [
            "id", "half", "on", "off", "none", "name", "empty", "list", "nested",
        ] {
            assert_eq!(back[k], v[k], "{k}");
        }
        assert_eq!(round_trip(&json!({})), json!({}));
        assert_eq!(round_trip(&json!([])), json!([]));
    }

    #[test]
    fn string_lists_become_arrays() {
        let list = string_list(["a", "b"]);
        assert_eq!(from_variant(&QVariant::from(&list)), json!(["a", "b"]));
    }

    #[test]
    fn non_finite_numbers_are_null() {
        assert_eq!(number(f64::NAN), Value::Null);
        assert_eq!(number(f64::INFINITY), Value::Null);
    }
}
