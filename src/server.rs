//! PyO3 bindings for ASGI server module.
//!
//! This module provides Python bindings for the ASGI adapter,
//! allowing rustac to be used as a FastAPI mount.
//!
//! Uses `pyo3-async-runtimes` to dispatch requests as Python awaitables,
//! releasing the GIL during all Rust async work.

use pyo3::{
    exceptions::PyRuntimeError,
    prelude::*,
};
use std::collections::HashMap;

use crate::asgi::{BackendConfig, RustacAsgiApp};

/// A Python-compatible wrapper around `RustacAsgiApp`.
///
/// Dispatch calls return Python awaitables via `pyo3_async_runtimes::tokio::future_into_py`,
/// so the GIL is released for the duration of each Rust async operation.
/// Initialization uses the same managed Tokio runtime to keep async primitives
/// (e.g. the bb8 DuckDB connection pool) on a stable runtime.
#[pyclass]
#[derive(Clone)]
pub struct Server {
    inner: RustacAsgiApp,
}

impl Server {
    fn build(py: Python<'_>, config: HashMap<String, String>) -> PyResult<Self> {
        let root_href = config
            .get("root_href")
            .cloned()
            .unwrap_or_else(|| "http://localhost:8000".to_string());

        let backend = config
            .get("backend")
            .cloned()
            .unwrap_or_else(|| "memory".to_string());

        // Release the GIL during async backend initialization so other threads
        // can proceed. Uses the same Tokio runtime that future_into_py dispatches
        // on, keeping all async state on one runtime.
        let inner = py.detach(|| {
            pyo3_async_runtimes::tokio::get_runtime().block_on(async {
                match backend.as_str() {
                    "duckdb" => {
                        let href = config
                            .get("duckdb_href")
                            .ok_or_else(|| PyRuntimeError::new_err("backend=duckdb requires duckdb_href"))?;
                        RustacAsgiApp::with_backend(
                            &root_href,
                            BackendConfig::Duckdb { href: href.clone() },
                        )
                        .await
                        .map_err(|e| PyRuntimeError::new_err(format!("Failed to create ASGI app: {}", e)))
                    }
                    "pgstac" => {
                        let connection_string = config
                            .get("pgstac_connection_string")
                            .ok_or_else(|| PyRuntimeError::new_err("backend=pgstac requires pgstac_connection_string"))?;
                        RustacAsgiApp::with_backend(
                            &root_href,
                            BackendConfig::Pgstac {
                                connection_string: connection_string.clone(),
                            },
                        )
                        .await
                        .map_err(|e| PyRuntimeError::new_err(format!("Failed to create ASGI app: {}", e)))
                    }
                    _ => {
                        RustacAsgiApp::with_backend(&root_href, BackendConfig::Memory)
                            .await
                            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create ASGI app: {}", e)))
                    }
                }
            })
        })?;

        Ok(Self { inner })
    }
}

#[pymethods]
impl Server {
    #[new]
    #[pyo3(signature = (config = None))]
    fn py_new(py: Python<'_>, config: Option<HashMap<String, String>>) -> PyResult<Self> {
        Self::build(py, config.unwrap_or_default())
    }

    /// Dispatch an ASGI request and return a Python awaitable.
    ///
    /// The awaitable resolves to `(status: int, headers_json: str, body: bytes)`.
    /// The GIL is released for the full duration of the Rust async work.
    fn dispatch_bytes<'py>(
        &self,
        py: Python<'py>,
        scope_json: String,
        body: Vec<u8>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let inner = self.inner.clone();
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            inner
                .dispatch_raw(&scope_json, body)
                .await
                .map_err(|e| PyRuntimeError::new_err(e.to_string()))
        })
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
pub fn asgi_app(py: Python<'_>, config: Option<HashMap<String, String>>) -> PyResult<Server> {
    Server::build(py, config.unwrap_or_default())
}

/// Returns the version of the stac-server-asgi crate.
#[pyfunction]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
