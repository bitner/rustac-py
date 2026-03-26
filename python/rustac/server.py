"""ASGI server module for rustac.

This module provides a Python interface to the stac-server-asgi crate,
allowing rustac to be mounted in FastAPI applications.

Example:
    ```python
    from fastapi import FastAPI
    from rustac.server import asgi_app

    # Create the ASGI app
    rustac_asgi = asgi_app({"root_href": "http://localhost:8000"})

    # Mount in FastAPI
    app = FastAPI()
    app.mount("/stac", rustac_asgi)
    ```
"""

from __future__ import annotations

import json
from typing import Any

import rustac


class RustacAsgiApp:
    """A Python wrapper around the rustac ASGI app.

    This class provides a Python-friendly interface to the underlying
    Rust ASGI implementation, handling JSON serialization and deserialization.
    """

    def __init__(
        self,
        config: dict[str, str] | None = None,
    ):
        """Initialize the ASGI app.

        Args:
            config: Configuration dictionary. Supported keys:
                - root_href: Base URL for the API (default: http://localhost:8000)
        """
        self.config = config or {}
        self._server = rustac.Server(self.config)

    async def __call__(
        self,
        scope: dict[str, Any],
        receive: Any,
        send: Any,
    ) -> None:
        """Handle an ASGI request.

        Collects the request body as raw bytes, passes it with the serialized
        scope to Rust via dispatch_bytes (a Python awaitable), and forwards
        the response status/headers/body directly — no list-of-ints encoding.
        The GIL is released for the duration of the Rust async work.
        """
        # Collect request body bytes directly
        body_chunks: list[bytes] = []
        while True:
            event = await receive()
            chunk = event.get("body", b"") or b""
            if isinstance(chunk, str):
                chunk = chunk.encode("utf-8")
            body_chunks.append(chunk)
            if event.get("type") == "http.request" and not event.get("more_body", False):
                break
        body = b"".join(body_chunks)

        # Serialize only the standard ASGI HTTP fields (Starlette scope contains
        # non-serializable objects like the app reference, router, etc.)
        query_string = scope.get("query_string", b"")
        if isinstance(query_string, bytes):
            query_string = query_string.decode("utf-8")
        scope_json = json.dumps({
            "method": scope.get("method", "GET"),
            "path": scope.get("path", "/"),
            "query_string": query_string,
            "headers": [
                [
                    k.decode("utf-8") if isinstance(k, bytes) else k,
                    v.decode("utf-8") if isinstance(v, bytes) else v,
                ]
                for k, v in scope.get("headers", [])
            ],
        })

        # Dispatch to Rust — returns (status: int, headers_json: str, body: bytes).
        # The GIL is released for the duration of the Rust async work.
        status, headers_json, resp_body = await self._server.dispatch_bytes(scope_json, body)

        headers = [
            (
                k.encode("utf-8") if isinstance(k, str) else k,
                v.encode("utf-8") if isinstance(v, str) else v,
            )
            for k, v in json.loads(headers_json)
        ]
        await send({"type": "http.response.start", "status": status, "headers": headers})
        await send({"type": "http.response.body", "body": resp_body, "more_body": False})

    def openapi_schema(self) -> dict[str, Any]:
        """Get the OpenAPI schema for this API.

        Returns:
            OpenAPI schema as a dictionary
        """
        return json.loads(self._server.openapi_schema_json())

    def provided_route_patterns(self) -> list[str]:
        """Get the route patterns provided by this API.

        Returns:
            List of route patterns
        """
        return json.loads(self._server.provided_route_patterns_json())

    def merge_openapi_schema(
        self,
        base_schema: dict[str, Any],
        mount_prefix: str,
    ) -> dict[str, Any]:
        """Merge this API's OpenAPI schema into a base schema.

        Args:
            base_schema: Base OpenAPI schema to merge into
            mount_prefix: Prefix to mount routes under

        Returns:
            Merged OpenAPI schema
        """
        base_json = json.dumps(base_schema)
        merged_json = self._server.merge_openapi_schema_json(base_json, mount_prefix)
        return json.loads(merged_json)


def asgi_app(config: dict[str, str] | None = None) -> RustacAsgiApp:
    """Create a new rustac ASGI app.

    Args:
        config: Configuration dictionary

    Returns:
        A RustacAsgiApp instance
    """
    return RustacAsgiApp(config)
