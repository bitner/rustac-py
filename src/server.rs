//! PyO3 bindings for ASGI server module.
//!
//! This module provides Python bindings for the ASGI adapter,
//! allowing rustac to be used as a FastAPI mount.

use pyo3::{
    exceptions::PyRuntimeError,
    prelude::*,
};
use std::collections::HashMap;
use std::sync::Arc;

use crate::asgi::{BackendConfig, RustacAsgiApp};

/// A Python-compatible wrapper around `RustacAsgiApp`.
///
/// The Tokio runtime is stored in an `Arc` and reused for every `dispatch`
/// call so that async primitives created during initialization (e.g. the
/// bb8 DuckDB connection pool) remain on the same runtime and do not time out.
#[pyclass]
pub struct Server {
    inner: RustacAsgiApp,
    rt: Arc<tokio::runtime::Runtime>,
}

impl Clone for Server {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            rt: self.rt.clone(),
        }
    }
}

impl Server {
    fn new(config: HashMap<String, String>) -> PyResult<Self> {
        let root_href = config
            .get("root_href")
            .cloned()
            .unwrap_or_else(|| "http://localhost:8000".to_string());

        let backend = config
            .get("backend")
            .cloned()
            .unwrap_or_else(|| "memory".to_string());

        let rt = Arc::new(
            tokio::runtime::Runtime::new()
                .map_err(|e| PyRuntimeError::new_err(format!("Failed to create runtime: {}", e)))?,
        );

        let inner = rt.block_on(async {
            match backend.as_str() {
                "duckdb" => {
                    let href = config
                        .get("duckdb_href")
                        .ok_or_else(|| PyRuntimeError::new_err("backend=duckdb requires duckdb_href"))?;
                    RustacAsgiApp::with_backend(&root_href, BackendConfig::Duckdb { href: href.clone() })
                        .await
                        .map_err(|e| PyRuntimeError::new_err(format!("Failed to create ASGI app: {}", e)))
                }
                "pgstac" => {
                    let connection_string = config
                        .get("pgstac_connection_string")
                        .ok_or_else(|| PyRuntimeError::new_err("backend=pgstac requires pgstac_connection_string"))?;
                    RustacAsgiApp::with_backend(&root_href, BackendConfig::Pgstac { connection_string: connection_string.clone() })
                        .await
                        .map_err(|e| PyRuntimeError::new_err(format!("Failed to create ASGI app: {}", e)))
                }
                "memory" | _ => {
                    RustacAsgiApp::with_backend(&root_href, BackendConfig::Memory)
                        .await
                        .map_err(|e| PyRuntimeError::new_err(format!("Failed to create ASGI app: {}", e)))
                }
            }
        })?;

        Ok(Self { inner, rt })
    }
}

#[pymethods]
impl Server {
    #[new]
    #[pyo3(signature = (config = None))]
    fn py_new(config: Option<HashMap<String, String>>) -> PyResult<Self> {
        let config = config.unwrap_or_default();
        Self::new(config)
    }

    /// Dispatch an ASGI request and return the response as JSON string.
    fn dispatch(&self, scope_json: &str, receive_json: &str) -> PyResult<String> {
        let events = self.rt.block_on(self.inner.dispatch_events_json(scope_json, receive_json))
            .map_err(|e| PyRuntimeError::new_err(format!("Dispatch error: {}", e)))?;

        Ok(events)
    }

    /// Get the OpenAPI schema as a JSON string.
    fn openapi_schema_json(&self) -> PyResult<String> {
        self.inner
            .openapi_schema_json()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Get the provided route patterns as a JSON array string.
    fn provided_route_patterns_json(&self) -> PyResult<String> {
        self.inner
            .provided_route_patterns_json()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Merge this server's OpenAPI schema into a base schema.
    fn merge_openapi_schema_json(
        &self,
        base_schema_json: &str,
        mount_prefix: &str,
    ) -> PyResult<String> {
        self.inner
            .merge_openapi_schema_json(base_schema_json, mount_prefix)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }
}

/// Create an ASGI app from a configuration dictionary.
/// This is the main entrypoint for Python code.
#[pyfunction]
#[pyo3(signature = (config = None))]
pub fn asgi_app(config: Option<HashMap<String, String>>) -> PyResult<Server> {
    let config = config.unwrap_or_default();
    Server::new(config).map_err(|e| PyRuntimeError::new_err(e.to_string()))
}

/// Returns the version of the stac-server-asgi crate.
#[pyfunction]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
