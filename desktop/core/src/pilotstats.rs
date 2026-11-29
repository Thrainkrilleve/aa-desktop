//! Typed calls to the Pilot Stats desktop JSON API.
//!
//! Every request goes through [`App::module_request`]. The webview names an
//! operation; it never supplies a URL, a path, or a token. A missing read
//! scope, a 403, or a 404 comes back as a reply the panel can show inline.
//! Read views keep working when a write the user cannot do is refused.

use crate::modules::{ModuleBody, ModuleError, ModuleMethod, ModuleResponse};
use crate::App;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const MODULE_ID: &str = "pilotstats";
pub const READ_SCOPE: &str = "desktop.pilotstats.read";

/// Website pages that stay in the system browser. The panel asks for one of
/// these names; the path is fixed here and is not taken from the page.
pub fn site_page(which: &str) -> Option<&'static str> {
    match which {
        "status" => Some("/pilotstats/status/"),
        "wallet" => Some("/pilotstats/wallet/connect/"),
        "fleet" => Some("/pilotstats/fleets/track/"),
        _ => None,
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum PilotstatsCall {
    Leaderboard {
        #[serde(default)]
        range: String,
        #[serde(default)]
        activity: String,
        #[serde(default)]
        group: String,
        #[serde(default)]
        sort: String,
    },
    Dashboard,
    MyStats,
    Session {
        id: i64,
    },
    Compare {
        ids: Vec<i64>,
    },
    Events,
    Fleets,
    Fleet {
        id: i64,
    },
    Settings,
    Uploads,
    Privacy {
        hide_from_live_feed: bool,
    },
    WalletOptOut {
        wallet_opt_out: bool,
    },
    DeleteUpload {
        id: i64,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PilotstatsReply {
    pub ok: bool,
    pub status: u16,
    pub body: Value,
    pub error: Option<String>,
    pub message: Option<String>,
}

impl PilotstatsReply {
    fn failure(error: &str, message: &str) -> Self {
        Self {
            ok: false,
            status: 0,
            body: Value::Null,
            error: Some(error.to_string()),
            message: Some(message.to_string()),
        }
    }

    fn from_module(error: ModuleError) -> Self {
        match error {
            ModuleError::NeedsConsent => Self::failure(
                "needs_consent",
                "Approve Pilot Stats read access in the browser. This view stays closed until that scope is on the token.",
            ),
            ModuleError::Forbidden => Self::failure(
                "forbidden",
                "Your account cannot open that Pilot Stats view.",
            ),
            ModuleError::NotEnabled => Self::failure(
                "not_enabled",
                "Pilot Stats read access is not turned on for this server yet.",
            ),
            ModuleError::SignedOut => {
                Self::failure("signed_out", "Sign in to read Pilot Stats.")
            }
            ModuleError::Throttled { .. } => Self::failure(
                "throttled",
                "Pilot Stats asked to slow down. Try this view again in a minute.",
            ),
            ModuleError::Other(error) => Self::failure("unavailable", &error.to_string()),
        }
    }

    fn from_response(response: ModuleResponse) -> Self {
        if (200..300).contains(&response.status) {
            return Self {
                ok: true,
                status: response.status,
                body: response.body,
                error: None,
                message: None,
            };
        }
        let (error, message) = match response.status {
            404 => (
                "not_found",
                "This server does not have that Pilot Stats view yet.",
            ),
            400 => ("bad_request", "Pilot Stats did not accept that request."),
            _ => ("unavailable", "Pilot Stats did not answer that view."),
        };
        Self {
            ok: false,
            status: response.status,
            body: response.body,
            error: Some(error.to_string()),
            message: Some(message.to_string()),
        }
    }
}

struct Prepared {
    method: ModuleMethod,
    path: String,
    query: Vec<(String, String)>,
    body: ModuleBody,
}

fn choice(value: &str, allowed: &[&str], default: &str) -> String {
    let value = value.trim();
    if allowed.contains(&value) {
        value.to_string()
    } else {
        default.to_string()
    }
}

fn positive_id(id: i64) -> Option<i64> {
    (1..=1_000_000_000).contains(&id).then_some(id)
}

fn prepare(call: &PilotstatsCall) -> Result<Prepared, PilotstatsReply> {
    let get = |path: &str, query: Vec<(String, String)>| Prepared {
        method: ModuleMethod::Get,
        path: path.to_string(),
        query,
        body: ModuleBody::None,
    };
    Ok(match call {
        PilotstatsCall::Leaderboard {
            range,
            activity,
            group,
            sort,
        } => {
            let range = choice(range, &["7d", "30d", "all"], "30d");
            let activity = choice(
                activity,
                &["", "ratting", "incursion", "abyssal", "mission", "other"],
                "",
            );
            let group = choice(group, &["", "corporation", "alliance"], "");
            let sort = choice(
                sort,
                &[
                    "damage_out",
                    "damage_in",
                    "reps_received_total",
                    "reps_given_total",
                    "payout_isk",
                    "isk_per_hour",
                    "rats_killed",
                    "kills",
                    "losses",
                    "isk_destroyed",
                    "isk_lost",
                    "km_damage",
                ],
                "damage_out",
            );
            get(
                "leaderboard",
                vec![
                    ("range".to_string(), range),
                    ("activity".to_string(), activity),
                    ("group".to_string(), group),
                    ("sort".to_string(), sort),
                ],
            )
        }
        PilotstatsCall::Dashboard => get("dashboard", Vec::new()),
        PilotstatsCall::MyStats => get("my-stats", Vec::new()),
        PilotstatsCall::Session { id } => {
            let id = positive_id(*id).ok_or_else(|| {
                PilotstatsReply::failure("bad_request", "That session id is not valid.")
            })?;
            get(&format!("sessions/{id}"), Vec::new())
        }
        PilotstatsCall::Compare { ids } => {
            let mut unique = Vec::new();
            for id in ids {
                let Some(id) = positive_id(*id) else {
                    return Err(PilotstatsReply::failure(
                        "bad_request",
                        "That session id is not valid.",
                    ));
                };
                if !unique.contains(&id) {
                    unique.push(id);
                }
            }
            if !(2..=4).contains(&unique.len()) {
                return Err(PilotstatsReply::failure(
                    "bad_request",
                    "Compare needs two to four sessions.",
                ));
            }
            let joined = unique
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",");
            get("compare", vec![("ids".to_string(), joined)])
        }
        PilotstatsCall::Events => get("events", Vec::new()),
        PilotstatsCall::Fleets => get("fleets", Vec::new()),
        PilotstatsCall::Fleet { id } => {
            let id = positive_id(*id).ok_or_else(|| {
                PilotstatsReply::failure("bad_request", "That fleet id is not valid.")
            })?;
            get(&format!("fleets/{id}"), Vec::new())
        }
        PilotstatsCall::Settings => get("settings", Vec::new()),
        PilotstatsCall::Uploads => get("uploads", Vec::new()),
        PilotstatsCall::Privacy {
            hide_from_live_feed,
        } => Prepared {
            method: ModuleMethod::Put,
            path: "settings/privacy".to_string(),
            query: Vec::new(),
            body: ModuleBody::Json(json!({ "hide_from_live_feed": hide_from_live_feed })),
        },
        PilotstatsCall::WalletOptOut { wallet_opt_out } => Prepared {
            method: ModuleMethod::Put,
            path: "settings/wallet-opt-out".to_string(),
            query: Vec::new(),
            body: ModuleBody::Json(json!({ "wallet_opt_out": wallet_opt_out })),
        },
        PilotstatsCall::DeleteUpload { id } => {
            let id = positive_id(*id).ok_or_else(|| {
                PilotstatsReply::failure("bad_request", "That upload id is not valid.")
            })?;
            Prepared {
                method: ModuleMethod::Delete,
                path: format!("uploads/{id}"),
                query: Vec::new(),
                body: ModuleBody::None,
            }
        }
    })
}

pub async fn call(app: &App, request: PilotstatsCall) -> PilotstatsReply {
    let Some(profile) = app.active_server() else {
        return PilotstatsReply::failure("signed_out", "Choose a server and sign in.");
    };
    let prepared = match prepare(&request) {
        Ok(prepared) => prepared,
        Err(reply) => return reply,
    };
    let query: Vec<(&str, &str)> = prepared
        .query
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    match app
        .module_request(
            profile,
            MODULE_ID,
            prepared.method,
            &prepared.path,
            &query,
            &prepared.body,
        )
        .await
    {
        Ok(response) => PilotstatsReply::from_response(response),
        Err(error) => PilotstatsReply::from_module(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaderboard_query_is_limited_to_known_values() {
        let prepared = prepare(&PilotstatsCall::Leaderboard {
            range: "7d".to_string(),
            activity: "ratting".to_string(),
            group: "alliance".to_string(),
            sort: "isk_per_hour".to_string(),
        })
        .unwrap();
        assert_eq!(prepared.path, "leaderboard");
        assert_eq!(
            prepared.query,
            vec![
                ("range".to_string(), "7d".to_string()),
                ("activity".to_string(), "ratting".to_string()),
                ("group".to_string(), "alliance".to_string()),
                ("sort".to_string(), "isk_per_hour".to_string()),
            ]
        );
        let prepared = prepare(&PilotstatsCall::Leaderboard {
            range: "../me".to_string(),
            activity: "https://evil.example.com".to_string(),
            group: "corp".to_string(),
            sort: "name".to_string(),
        })
        .unwrap();
        assert_eq!(prepared.query[0].1, "30d");
        assert_eq!(prepared.query[1].1, "");
        assert_eq!(prepared.query[2].1, "");
        assert_eq!(prepared.query[3].1, "damage_out");
    }

    #[test]
    fn compare_needs_two_to_four_ids() {
        assert!(prepare(&PilotstatsCall::Compare { ids: vec![1] }).is_err());
        assert!(prepare(&PilotstatsCall::Compare {
            ids: vec![1, 2, 3, 4, 5]
        })
        .is_err());
        let prepared = prepare(&PilotstatsCall::Compare { ids: vec![4, 4, 2] }).unwrap();
        assert_eq!(prepared.path, "compare");
        assert_eq!(prepared.query, vec![("ids".to_string(), "4,2".to_string())]);
    }

    #[test]
    fn writes_use_put_and_delete() {
        let privacy = prepare(&PilotstatsCall::Privacy {
            hide_from_live_feed: true,
        })
        .unwrap();
        assert!(matches!(privacy.method, ModuleMethod::Put));
        assert_eq!(privacy.path, "settings/privacy");
        let delete = prepare(&PilotstatsCall::DeleteUpload { id: 9 }).unwrap();
        assert!(matches!(delete.method, ModuleMethod::Delete));
        assert_eq!(delete.path, "uploads/9");
        assert!(prepare(&PilotstatsCall::DeleteUpload { id: 0 }).is_err());
    }

    #[test]
    fn browser_pages_are_a_fixed_list() {
        assert_eq!(site_page("wallet"), Some("/pilotstats/wallet/connect/"));
        assert_eq!(site_page("fleet"), Some("/pilotstats/fleets/track/"));
        assert_eq!(site_page("status"), Some("/pilotstats/status/"));
        assert_eq!(site_page("https://evil.example.com"), None);
        assert_eq!(site_page("/admin/"), None);
    }

    #[test]
    fn a_missing_view_is_not_a_crash() {
        let reply = PilotstatsReply::from_response(ModuleResponse {
            status: 404,
            body: json!({"detail": "not_found"}),
        });
        assert!(!reply.ok);
        assert_eq!(reply.error.as_deref(), Some("not_found"));
        let denied = PilotstatsReply::from_module(ModuleError::Forbidden);
        assert_eq!(denied.error.as_deref(), Some("forbidden"));
    }
}
