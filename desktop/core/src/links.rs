//! Tier-0 launcher links returned by the bridge.
//!
//! Package descriptors are ignored. This phase does not install them.

use crate::url_policy::resolve_app_path;
use crate::CoreError;
use serde::Serialize;
use serde_json::Value;
use url::Url;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LauncherLinkView {
    pub id: String,
    pub label: String,
    pub path: String,
    pub order: i64,
    pub count: Option<i64>,
}

pub fn parse_modules(base: &Url, bytes: &[u8]) -> Result<(Vec<LauncherLinkView>, bool), CoreError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| CoreError::msg("the app list was not valid JSON"))?;
    let packages_advertised = value
        .get("packages")
        .and_then(Value::as_array)
        .is_some_and(|items| !items.is_empty());
    let Some(links) = value.get("links").and_then(Value::as_array) else {
        return Err(CoreError::msg("the app list was missing"));
    };
    let mut parsed = Vec::new();
    for item in links {
        let Some(link) = one_link(base, item) else {
            continue;
        };
        parsed.push(link);
    }
    parsed.sort_by(|left, right| {
        left.order
            .cmp(&right.order)
            .then(left.label.cmp(&right.label))
    });
    Ok((parsed, packages_advertised))
}

fn one_link(base: &Url, item: &Value) -> Option<LauncherLinkView> {
    if item.get("kind").and_then(Value::as_str) != Some("link") {
        return None;
    }
    let id = item.get("id").and_then(Value::as_str)?;
    let label = item.get("label").and_then(Value::as_str)?;
    let path = item.get("path").and_then(Value::as_str)?;
    if !valid_id(id) || !valid_label(label) {
        return None;
    }
    resolve_app_path(base, path).ok()?;
    let order = item.get("order").and_then(Value::as_i64).unwrap_or(9999);
    let count = item
        .get("count")
        .and_then(Value::as_i64)
        .filter(|value| *value >= 0);
    Some(LauncherLinkView {
        id: id.to_string(),
        label: label.to_string(),
        path: path.to_string(),
        order,
        count,
    })
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':' | '-'))
}

fn valid_label(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= 150
        && !value
            .chars()
            .any(|ch| ch.is_control() || ch == '<' || ch == '>')
}

pub fn open_target(base: &Url, links: &[LauncherLinkView], id: &str) -> Result<Url, CoreError> {
    let link = links
        .iter()
        .find(|link| link.id == id)
        .ok_or_else(|| CoreError::msg("that app is not in the list for this server"))?;
    resolve_app_path(base, &link.path)
}
