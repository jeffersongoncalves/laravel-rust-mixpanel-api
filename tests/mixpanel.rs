use laravel::Application;
use laravel::config::Env;
use laravel::http::client;
use laravel::time::civil::date;
use laravel_rust_mixpanel_api::{Mixpanel, MixpanelConfig, MixpanelError};
use serde_json::{Value, json};

fn mixpanel() -> Mixpanel {
    Mixpanel::new(mixpanel_config())
}

#[tokio::test]
async fn ingestion_and_queries() {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(async || {
            let http = client::fake()
                .with(
                    "data.mixpanel.com/*",
                    "{\"event\":\"a\"}\n{\"event\":\"b\"}\n",
                )
                .with("*", json!({ "status": 1 }));
            let mp = mixpanel();
            mp.track_event("signup", "u1", json!({ "plan": "pro" }))
                .await
                .unwrap();
            mp.query_events("all", Some(date(2026, 11, 1)), Some(date(2026, 11, 30)))
                .await
                .unwrap();
            mp.retention(date(2026, 11, 1), date(2026, 11, 30), None)
                .await
                .unwrap();
            let export = mp
                .export_events(date(2026, 11, 1), date(2026, 11, 2), Some("signup"))
                .await
                .unwrap();
            assert_eq!(export.lines().count(), 2);

            let sent = http.sent();
            assert_eq!(sent[0].url(), "https://api.mixpanel.com/track");
            let body: Value = sent[0].json().unwrap();
            assert_eq!(body[0]["properties"]["token"], "tok");
            assert_eq!(body[0]["properties"]["distinct_id"], "u1");
            assert_eq!(body[0]["properties"]["plan"], "pro");
            assert_eq!(sent[0].header("authorization"), None);

            assert_eq!(sent[1].header("authorization"), Some("Basic dXNlcjpwYXNz"));
            let body: Value = sent[1].json().unwrap();
            assert_eq!(body["project_id"], "42");
            assert_eq!(body["time_range"]["from_date"], "2026-11-01");

            assert!(sent[2].url().contains("retention_type=birth"));
            assert!(!sent[2].url().contains("born_event"));
            assert!(sent[3].url().contains("event=%5B%22signup%22%5D"));
        })
        .await;
}

#[tokio::test]
async fn errors() {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(async || {
            let _http = client::fake().with("*", client::response().status(401).body("nope"));
            assert!(matches!(
                mixpanel().funnel("7", None, None).await,
                Err(MixpanelError::Api { status: 401, .. })
            ));
            let none = Mixpanel::default();
            assert!(matches!(
                none.track_event("x", "u", Value::Null).await,
                Err(MixpanelError::Missing("token"))
            ));
            assert!(matches!(
                none.funnel("7", None, None).await,
                Err(MixpanelError::Missing(_))
            ));
            let no_project = Mixpanel::new(MixpanelConfig {
                project_id: String::new(),
                ..mixpanel_config()
            });
            assert!(matches!(
                no_project.query_events("all", None, None).await,
                Err(MixpanelError::Missing("project ID"))
            ));
        })
        .await;
}

fn mixpanel_config() -> MixpanelConfig {
    MixpanelConfig {
        token: "tok".into(),
        api_key: "user".into(),
        secret: "pass".into(),
        project_id: "42".into(),
    }
}
