//! The people the About page credits: `data/contributors.json`, made from
//! git by `tools/contributors.sh` and built into Perch (release tarballs,
//! Flatpak and Snap builds have no history to read).

use serde_json::{json, Value};

const CONTRIBUTORS: &str = include_str!("../data/contributors.json");

/// Never credited: bots and AI tools. `tools/contributors.sh` leaves them
/// out; this keeps them out of the page even if the file is edited.
fn excluded(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "[bot]",
        "dependabot",
        "renovate",
        "github-actions",
        "claude",
        "anthropic",
    ]
    .iter()
    .any(|word| text.contains(word))
}

/// One person as Kirigami Addons' About page takes them (`KAboutPerson`'s
/// fields): their name, `task`, and their GitHub profile when known. No
/// email address.
fn person(entry: &Value, task: &str) -> Option<Value> {
    let name = entry["name"].as_str()?.trim();
    let github = entry["github"].as_str().unwrap_or("").trim();
    if name.is_empty() || excluded(name) || excluded(github) {
        return None;
    }
    let valid = !github.is_empty()
        && github
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
    Some(json!({
        "name": name,
        "task": task,
        "emailAddress": "",
        "webAddress": if valid { format!("https://github.com/{github}") } else { String::new() },
        "ocsUsername": "",
    }))
}

/// The author, then each contributor, from `text` (the file's JSON).
fn people_from(text: &str, author_task: &str, contributor_task: &str) -> Value {
    let file: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let author = person(&file["author"], author_task);
    let others = file["contributors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| person(p, contributor_task));
    Value::Array(author.into_iter().chain(others).collect())
}

/// Everyone credited, for the About page's `authors`.
pub fn people(author_task: &str, contributor_task: &str) -> Value {
    people_from(CONTRIBUTORS, author_task, contributor_task)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credits_the_author_first_then_contributors() {
        let list = people("Author", "Contributor");
        let list = list.as_array().unwrap();
        assert_eq!(list[0]["name"], "John Merchant");
        assert_eq!(list[0]["task"], "Author");
        assert!(list.len() >= 2);
        assert!(list[1..].iter().all(|p| p["task"] == "Contributor"));
        assert!(list
            .iter()
            .any(|p| p["webAddress"] == "https://github.com/phoozle"));
    }

    #[test]
    fn never_credits_bots_or_ai_tools_or_shows_addresses() {
        // The file as built in.
        for p in people("Author", "Contributor").as_array().unwrap() {
            let text = p.to_string();
            assert!(!excluded(&text), "{text}");
            assert!(!p["name"].as_str().unwrap().contains('@'), "{text}");
            assert_eq!(p["emailAddress"], "");
        }
        // And whatever an edit puts in it.
        let edited = r#"{"author": {"name": "John Merchant", "github": "johnmerchant"},
            "contributors": [{"name": "Claude", "github": ""},
                             {"name": "dependabot[bot]", "github": "dependabot"},
                             {"name": "Someone", "github": "x\"><script"},
                             {"name": "Ann Example", "github": "ann-example"}]}"#;
        let list = people_from(edited, "Author", "Contributor");
        let names: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p["name"].as_str())
            .collect();
        assert_eq!(names, ["John Merchant", "Someone", "Ann Example"]);
        assert_eq!(list[1]["webAddress"], "");
        assert_eq!(list[2]["webAddress"], "https://github.com/ann-example");
    }

    #[test]
    fn a_broken_file_credits_nobody_rather_than_failing() {
        assert_eq!(people_from("not json", "Author", "Contributor"), json!([]));
    }
}
