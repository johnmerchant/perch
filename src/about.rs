use serde_json::{json, Value};

const CONTRIBUTORS_FROM_GIT: &str = include_str!("../data/contributors.json");

fn is_bot_or_ai_tool(text: &str) -> bool {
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

fn kirigami_about_person(entry: &Value, task: &str) -> Option<Value> {
    let name = entry["name"].as_str()?.trim();
    let github = entry["github"].as_str().unwrap_or("").trim();
    if name.is_empty() || is_bot_or_ai_tool(name) || is_bot_or_ai_tool(github) {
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

fn people_from(text: &str, author_task: &str, contributor_task: &str) -> Value {
    let file: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let author = kirigami_about_person(&file["author"], author_task);
    let others = file["contributors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| kirigami_about_person(p, contributor_task));
    Value::Array(author.into_iter().chain(others).collect())
}

pub fn people(author_task: &str, contributor_task: &str) -> Value {
    people_from(CONTRIBUTORS_FROM_GIT, author_task, contributor_task)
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
    fn built_in_file_has_no_bots_ai_tools_or_addresses() {
        for p in people("Author", "Contributor").as_array().unwrap() {
            let text = p.to_string();
            assert!(!is_bot_or_ai_tool(&text), "{text}");
            assert!(!p["name"].as_str().unwrap().contains('@'), "{text}");
            assert_eq!(p["emailAddress"], "");
        }
    }

    #[test]
    fn an_edited_file_still_credits_no_bots_or_ai_tools() {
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
