![Laravel Rust Mixpanel API](banners/laravel-rust-mixpanel-api.png)

# Laravel Rust Mixpanel API

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-mixpanel-api?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-mixpanel-api/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-mixpanel-api/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-mixpanel-api/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-mixpanel-api?style=flat-square)](LICENSE.md)

Mixpanel API client for [Laravel for Rust](https://laravel.com/rust). It covers:

- ingestion: track events and set user profiles;
- queries: insights, funnels and retention;
- raw event export.

Built on the framework's HTTP client — `laravel::http::client::fake()` works in your tests.

Rust port of [jeffersongoncalves/laravel-mixpanel-api](https://github.com/jeffersongoncalves/laravel-mixpanel-api).

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-mixpanel-api = { git = "https://github.com/jeffersongoncalves/laravel-rust-mixpanel-api" }
```

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_rust_mixpanel_api::MixpanelServiceProvider);
    })
```

## Configuration

| Env | Needed by | Meaning |
|---|---|---|
| `MIXPANEL_TOKEN` | `track_event`, `set_profile` | Project token |
| `MIXPANEL_API_KEY` | queries and export | Service account user (or API key) |
| `MIXPANEL_SECRET` | queries and export | Service account secret |
| `MIXPANEL_PROJECT_ID` | `query_events` | Project id |

## Usage

```rust
use laravel::container::Inject;
use laravel::time::civil::date;
use laravel_rust_mixpanel_api::{Mixpanel, MixpanelError};
use serde_json::json;

async fn example(mixpanel: Inject<Mixpanel>) -> Result<(), MixpanelError> {
    mixpanel.track_event("signup", "user-1", json!({ "plan": "pro" })).await?;
    mixpanel.set_profile("user-1", json!({ "$email": "taylor@example.com" })).await?;

    mixpanel.query_events("signup", None, None).await?; // last 30 days
    mixpanel.funnel("7654321", Some(date(2026, 11, 1)), None).await?;
    mixpanel.retention(date(2026, 11, 1), date(2026, 11, 30), Some("signup")).await?;

    let ndjson: String = mixpanel.export_events(date(2026, 11, 1), date(2026, 11, 2), None).await?;
    Ok(())
}
```

Calls return Mixpanel's JSON as `serde_json::Value`; `export_events` returns the raw newline-delimited JSON. Query calls authenticate with HTTP Basic auth.

Errors:

- `Missing(what)`: the credential the call needs is not configured. Nothing is sent.
- `Api { status, body }`: Mixpanel answered with an error status.
- `Http`: the request itself failed.

The PHP package returned an empty array on an error status; this crate returns the error instead.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
