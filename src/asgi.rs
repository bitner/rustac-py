//! STAC server backend configuration and bridge construction.
//!
//! This module wraps stac-server routes in an [`axum_asgi_bridge::AxumAsgiBridge`],
//! delegating all HTTP dispatch to the bridge library.  The module is intentionally
//! small: its only job is to build the right backend, create the axum Router, and
//! hand it off to AxumAsgiBridge.

use axum_asgi_bridge::AxumAsgiBridge;
use serde_json::json;
use thiserror::Error;

/// Error type for STAC backend construction.
#[derive(Debug, Error)]
pub enum AsgiError {
    #[error("backend error ({context}): {message}")]
    Backend {
        context: &'static str,
        message: String,
    },
}

/// Configuration for the STAC backend.
#[derive(Clone, Debug, Default)]
pub enum BackendConfig {
    #[default]
    Memory,
    Duckdb {
        href: String,
    },
    Pgstac {
        connection_string: String,
    },
}

/// Route patterns registered by the embedded STAC server.
pub fn stac_route_patterns() -> Vec<String> {
    vec![
        "/".to_string(),
        "/api".to_string(),
        "/api.html".to_string(),
        "/conformance".to_string(),
        "/queryables".to_string(),
        "/collections".to_string(),
        "/collections/{collection_id}".to_string(),
        "/collections/{collection_id}/items".to_string(),
        "/collections/{collection_id}/items/{item_id}".to_string(),
        "/search".to_string(),
    ]
}

/// Minimal STAC OpenAPI stub used for schema merging.
pub fn stac_openapi_schema() -> serde_json::Value {
    json!({
        "openapi": "3.0.3",
        "info": {"title": "STAC API", "version": "1.0.0"},
        "paths": {
            "/": {},
            "/api": {},
            "/api.html": {},
            "/conformance": {},
            "/queryables": {},
            "/collections": {},
            "/collections/{collection_id}": {},
            "/collections/{collection_id}/items": {},
            "/collections/{collection_id}/items/{item_id}": {},
            "/search": {}
        },
        "components": {
            "schemas": {}
        }
    })
}

/// Build an [`AxumAsgiBridge`] wrapping the routes from a [`stac_server::Api`].
pub fn bridge_from_api<B: stac_server::Backend>(api: stac_server::Api<B>) -> AxumAsgiBridge {
    let router = stac_server::routes::from_api(api);
    AxumAsgiBridge::new(router)
        .with_route_patterns(stac_route_patterns())
        .with_openapi_schema(stac_openapi_schema())
}

/// Build an [`AxumAsgiBridge`] for the requested backend configuration.
pub async fn build_bridge(
    root_href: &str,
    backend: BackendConfig,
) -> Result<AxumAsgiBridge, AsgiError> {
    match backend {
        BackendConfig::Memory => {
            let b = stac_server::MemoryBackend::new();
            let api = stac_server::Api::new(b, root_href).map_err(|e| AsgiError::Backend {
                context: "Api::new (memory)",
                message: e.to_string(),
            })?;
            Ok(bridge_from_api(api))
        }
        BackendConfig::Duckdb { ref href } => {
            let b = stac_server::DuckdbBackend::new(href)
                .await
                .map_err(|e: stac_server::Error| AsgiError::Backend {
                    context: "DuckdbBackend::new",
                    message: e.to_string(),
                })?;
            let api = stac_server::Api::new(b, root_href).map_err(|e| AsgiError::Backend {
                context: "Api::new (duckdb)",
                message: e.to_string(),
            })?;
            Ok(bridge_from_api(api))
        }
        BackendConfig::Pgstac { ref connection_string } => {
            let b = stac_server::PgstacBackend::new_from_stringlike(connection_string)
                .await
                .map_err(|e: stac_server::Error| AsgiError::Backend {
                    context: "PgstacBackend::new_from_stringlike",
                    message: e.to_string(),
                })?;
            let api = stac_server::Api::new(b, root_href).map_err(|e| AsgiError::Backend {
                context: "Api::new (pgstac)",
                message: e.to_string(),
            })?;
            Ok(bridge_from_api(api))
        }
    }
}
