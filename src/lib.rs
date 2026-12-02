//! Mixpanel API client for Laravel for Rust: ingestion (track events, set profiles) and the
//! query APIs (insights, funnels, retention, raw export).

use std::fmt;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::{self, PendingRequest};
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::{Map, Value, json};

const INGESTION_URL: &str = "https://api.mixpanel.com";
const QUERY_URL: &str = "https://mixpanel.com/api/2.0";
const EXPORT_URL: &str = "https://data.mixpanel.com/api/2.0";

/// Package config, read from `MIXPANEL_*` env vars. Empty means not set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MixpanelConfig {
    /// Project token, for ingestion. `MIXPANEL_TOKEN`.
    pub token: String,
    /// Service account user or API key, for queries. `MIXPANEL_API_KEY`.
    pub api_key: String,
    /// Service account secret, for queries. `MIXPANEL_SECRET`.
    pub secret: String,
    /// Needed by insights. `MIXPANEL_PROJECT_ID`.
    pub project_id: String,
}

/// A failed call.
#[derive(Debug)]
pub enum MixpanelError {
    /// The credential the call needs is not configured (its name).
    Missing(&'static str),
    /// Mixpanel answered with an error status.
    Api {
        status: u16,
        body: String,
    },
    Http(client::Error),
}

impl fmt::Display for MixpanelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(what) => write!(f, "Mixpanel {what} is required for this operation."),
            Self::Api { status, body } => write!(f, "Mixpanel API error ({status}): {body}"),
            Self::Http(error) => write!(f, "Mixpanel request failed: {error}"),
        }
    }
}

impl std::error::Error for MixpanelError {}

pub type Result<T> = std::result::Result<T, MixpanelError>;

/// Mixpanel API client.
#[derive(Debug, Clone, Default)]
pub struct Mixpanel {
    config: MixpanelConfig,
}

#[allow(clippy::missing_errors_doc)]
impl Mixpanel {
    #[must_use]
    pub fn new(config: MixpanelConfig) -> Self {
        Self { config }
    }

    fn token(&self) -> Result<&str> {
        Some(self.config.token.as_str())
            .filter(|t| !t.is_empty())
            .ok_or(MixpanelError::Missing("token"))
    }

    fn query(&self) -> Result<PendingRequest> {
        if self.config.api_key.is_empty() || self.config.secret.is_empty() {
            return Err(MixpanelError::Missing("API key and secret"));
        }
        Ok(PendingRequest::new()
            .accept_json()
            .basic_auth(&self.config.api_key, &self.config.secret))
    }

    async fn text(request: PendingRequest) -> Result<String> {
        let response = request.send().await.map_err(MixpanelError::Http)?;
        let body = response.text().into_owned();
        if response.failed() {
            return Err(MixpanelError::Api {
                status: response.status().as_u16(),
                body,
            });
        }
        Ok(body)
    }

    async fn send(request: PendingRequest) -> Result<Value> {
        let body = Self::text(request).await?;
        Ok(serde_json::from_str(&body).unwrap_or(Value::Null))
    }

    /// Track one event. `properties` must be a JSON object (or null).
    pub async fn track_event(
        &self,
        event: &str,
        distinct_id: &str,
        properties: Value,
    ) -> Result<Value> {
        let mut properties = match properties {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        properties.insert("token".into(), self.token()?.into());
        properties.insert("distinct_id".into(), distinct_id.into());
        let body = json!([{ "event": event, "properties": properties }]);
        Self::send(
            PendingRequest::new()
                .post(format!("{INGESTION_URL}/track"))
                .json(body),
        )
        .await
    }

    /// `$set` properties on a user profile.
    pub async fn set_profile(&self, distinct_id: &str, properties: Value) -> Result<Value> {
        let body =
            json!([{ "$token": self.token()?, "$distinct_id": distinct_id, "$set": properties }]);
        Self::send(
            PendingRequest::new()
                .post(format!("{INGESTION_URL}/engage"))
                .json(body),
        )
        .await
    }

    /// Insights for one event (`all` for every event). Defaults to the last 30 days.
    pub async fn query_events(
        &self,
        event: &str,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Value> {
        let request = self.query()?;
        if self.config.project_id.is_empty() {
            return Err(MixpanelError::Missing("project ID"));
        }
        let to = to.unwrap_or_else(laravel::time::today);
        let from = from.unwrap_or_else(|| to.saturating_sub(30.days()));
        let body = json!({
            "project_id": self.config.project_id,
            "events": [{ "event": event }],
            "time_range": { "from_date": from.to_string(), "to_date": to.to_string() },
        });
        Self::send(request.post(format!("{QUERY_URL}/insights")).json(body)).await
    }

    pub async fn funnel(
        &self,
        funnel_id: &str,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Value> {
        let mut query = vec![("funnel_id", funnel_id.to_owned())];
        query.extend(from.map(|d| ("from_date", d.to_string())));
        query.extend(to.map(|d| ("to_date", d.to_string())));
        Self::send(
            self.query()?
                .get(format!("{QUERY_URL}/funnels"))
                .query(query),
        )
        .await
    }

    /// Birth retention, optionally from a `born_event`.
    pub async fn retention(&self, from: Date, to: Date, born_event: Option<&str>) -> Result<Value> {
        let mut query = vec![
            ("from_date", from.to_string()),
            ("to_date", to.to_string()),
            ("retention_type", "birth".to_owned()),
        ];
        query.extend(born_event.map(|e| ("born_event", e.to_owned())));
        Self::send(
            self.query()?
                .get(format!("{QUERY_URL}/retention"))
                .query(query),
        )
        .await
    }

    /// Raw events as newline-delimited JSON, optionally of one event.
    pub async fn export_events(&self, from: Date, to: Date, event: Option<&str>) -> Result<String> {
        let mut query = vec![("from_date", from.to_string()), ("to_date", to.to_string())];
        query.extend(event.map(|e| ("event", json!([e]).to_string())));
        Self::text(
            self.query()?
                .get(format!("{EXPORT_URL}/export"))
                .query(query),
        )
        .await
    }
}

/// Reads `MIXPANEL_*` env vars and registers a shared [`Mixpanel`].
pub struct MixpanelServiceProvider;

impl ServiceProvider for MixpanelServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let var = |key: &str| env.get::<String>(key).unwrap_or_default();
        config.set(MixpanelConfig {
            token: var("MIXPANEL_TOKEN"),
            api_key: var("MIXPANEL_API_KEY"),
            secret: var("MIXPANEL_SECRET"),
            project_id: var("MIXPANEL_PROJECT_ID"),
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<MixpanelConfig>().clone();
        app.instance(Mixpanel::new(config));
    }
}
