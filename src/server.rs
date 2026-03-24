//! PyO3 bindings for stac-server-asgi.
//!
//! This module provides Python bindings for the ASGI adapter,
//! allowing rustac to be used as a FastAPI mount.

use pyo3::{
    exceptions::PyRuntimeError,
    prelude::*,
};
use std::collections::HashMap;

use stac_server_asgi::RustacAsgiApp;

/// A Python-compatible wrapper around `RustacAsgiApp`.
#[derive(Clone)]
#[pyclass]
pub struct Server {
    inner: RustacAsgiApp,
}

impl Server {
    fn new(config: HashMap<String, String>) -> Result<Self, PyErr> {
        let root_href = config
            .get("root_href")
            .cloned()
            .unwrap_or_else(|| "http://localhost:8000".to_string());

        // Create a memory backend and API using stac-server-asgi's helper
        let inner = RustacAsgiApp::new(&root_href)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create ASGI app: {}", e)))?;

        Ok(Self { inner })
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
        let rt = tokio::runtime::Runtime::new()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create runtime: {}", e)))?;
        
        let events = rt.block_on(self.inner.dispatch_events_json(scope_json, receive_json))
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
