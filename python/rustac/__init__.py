from __future__ import annotations

from .duckdb import DuckdbClient
from .geoparquet import geoparquet_writer
from .rustac import *
from .server import RustacAsgiApp, asgi_app

__doc__ = rustac.__doc__
__all__ = rustac.__all__ + ["geoparquet_writer", "DuckdbClient", "RustacAsgiApp", "asgi_app"]  # pyright: ignore[reportUnsupportedDunderAll, reportAttributeAccessIssue]
