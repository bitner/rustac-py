//! PyO3 bindings for the STAC ASGI server module.
//!
//! Wraps [`AxumAsgiBridge`] from `axum_asgi_bridge` so that the rustac Python
//! package exposes a native object compatible with `axum_asgi_bridge.AxumAsgiApp`.
//! The GIL is released for all async dispatch work via `pyo3_async_runtimes`.

use axum_asgi_bridge::AxumAsgiBridge;
use pyo3::{exceptions::PyRuntimeError, prelude::*};
use std::collections::HashMap;

use crate::asgi::{BackendConfig, build_bridge};

/// Python-accessible STAC ASGI server.
///
/// Exposes the interface required by `axum_asgi_bridge.AxumAsgiApp`:
/// - `dispatch(method, path, query_string, headers, body)` → `(status, headers, body)`
/// - `openapi_schema_json()` → `Optional[str]`
/// - `provided_route_patterns_json()` → `str`
/// - `on_startup()` / `on_shutdown()` → awaitables
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Server {
    bridge: AxumAsgiBridge,
}

impl Server {
    fn build(py: Python<'_>, config: HashMap<String, String>) -> PyResult<Self> {
        let root_href = config
            .get("root_href")
            .cloned()
            .unwrap_or_else(|| "http://localhost:8000".to_string());

        let backend = match config.get("backend").map(String::as_str) {
            Some("duckdb") => {
                let href = config
                    .get("duckdb_href")
                    .ok_or_else(|| PyRuntimeError::new_err("backend=duckdb requires duckdb_href"))?;
                BackendConfig::Duckdb { href: href.clone() }
            }
            Some("pgstac") => {
                let connection_string = config
                    .get("pgstac_connection_string")
                    .ok_or_else(|| {
                        PyRuntimeError::new_err("backend=pgstac requires pgstac_connection_string")
                    })?;
                BackendConfig::Pgstac {
                    connection_string: connection_string.clone(),
                }
            }
            _ => BackendConfig::Memory,
        };

        // Release the GIL while the async backend initialises on the managed
        // Tokio runtime.  This avoids deadlocks if Python threads hold the GIL
        // during startup.
        let bridge = py
            .detach(|| {
                pyo3_async_runtimes::tokio::get_runtime()
                    .block_on(build_bridge(&root_href, backend))
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;

        Ok(Self { bridge })
    }
}

#[pymethods]
impl Server {
    #[new]
    #[pyo3(signature = (config = None))]
    fn py_new(py: Python<'_>, config: Option<HashMap<String, String>>) -> PyResult<Self> {
        Self::build(py, config.unwrap_or_default())
    }

    /// Dispatch an HTTP request and return `(status, headers, body)`.
    ///
    /// This is the primary path used by `axum_asgi_bridge.AxumAsgiApp`.  The
    /// GIL is released for the full duration of the Rust async work.
    fn dispatch<'py>(
        &self,
        py: Python<'py>,
        method: String,
        path: String,
        query_string: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let bridge = self.bridge.clone();
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let result = bridge
                .dispatch(method, path, query_string, headers, body)
                .await
                .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
            Ok((result.status, result.headers, result.body))
        })
    }

    /// Return the OpenAPI schema JSON string, or `None` if unavailable.
    fn openapi_schema_json(&self, py: Python<'_>) -> PyResult<Option<String>> {
        py.detach(|| self.bridge.openapi_schema_json())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Return the registered route patterns as a JSON array string.
    fn provided_route_patterns_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| self.bridge.provided_route_patterns_json())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Async no-op startup hook (satisfies lifespan protocol).
    fn on_startup<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        pyo3_async_runtimes::tokio::future_into_py(py, async move { Ok(()) })
    }

    /// Async no-op shutdown hook (satisfies lifespan protocol).
    fn on_shutdown<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        pyo3_async_runtimes::tokio::future_into_py(py, async move { Ok(()) })
    }
}

/// Create a STAC ASGI server from a configuration dictionary.
///
/// This is a convenience constructor; in Python you can also call
/// `rustac.Server(config)` directly.
#[pyfunction]
#[pyo3(signature = (config = None))]
pub fn asgi_app(py: Python<'_>, config: Option<HashMap<String, String>>) -> PyResult<Server> {
    Server::build(py, config.unwrap_or_default())
}

/// Returns the version string of the rustac-py crate.
#[pyfunction]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
