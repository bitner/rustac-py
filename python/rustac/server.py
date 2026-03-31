"""ASGI server module for rustac.

Wraps the native ``rustac.Server`` object (backed by stac-server via Axum) in
``axum_asgi_bridge.AxumAsgiApp``, which provides the full Python ASGI protocol
implementation (lifespan, request body collection, send events, etc.).

Example::

    from rustac.server import asgi_app

    # Standalone ASGI app — mount in FastAPI or run directly with uvicorn
    app = asgi_app({"root_href": "http://localhost:8000", "backend": "memory"})

    # Use with axum_asgi_bridge middleware helpers
    from axum_asgi_bridge import DelegatePathsMiddleware
    from fastapi import FastAPI

    fastapi_app = FastAPI()
    wrapped = DelegatePathsMiddleware(
        fastapi_app,
        delegated_app=app,
        should_delegate=lambda path: path.startswith("/"),
    )
"""

from __future__ import annotations

from typing import Any

import rustac
from axum_asgi_bridge import AxumAsgiApp


def asgi_app(config: dict[str, str] | None = None) -> AxumAsgiApp:
    """Create a rustac ASGI application.

    Args:
        config: Configuration dictionary.  Supported keys:

            ``root_href``
                Public API base URL (default: ``http://localhost:8000``).
            ``backend``
                Backend type: ``memory`` | ``duckdb`` | ``pgstac``
                (default: ``memory``).
            ``duckdb_href``
                Path or URL to a STAC GeoParquet file.
                Required when ``backend=duckdb``.
            ``pgstac_connection_string``
                PostgreSQL connection string.
                Required when ``backend=pgstac``.

    Returns:
        An :class:`axum_asgi_bridge.AxumAsgiApp` wrapping the native rustac
        server object.
    """
    server = rustac.Server(config or {})
    return AxumAsgiApp(server)


# Backward-compatible type alias.  Old code that annotated variables as
# ``rustac.server.RustacAsgiApp`` will still resolve the name at import time;
# at runtime ``AxumAsgiApp`` is the concrete class.
RustacAsgiApp = AxumAsgiApp
