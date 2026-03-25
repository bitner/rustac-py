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
from typing import Any, AsyncIterable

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

        Args:
            scope: ASGI scope dictionary
            receive: ASGI receive callable
            send: ASGI send callable
        """
        # Collect receive events
        receive_events = []
        while True:
            event = await receive()
            receive_events.append(event)
            if event.get("type") == "http.request" and not event.get("more_body", False):
                break

        # Convert scope to JSON — only pass standard ASGI HTTP fields
        # (Starlette scope contains non-serializable objects like app, router, etc.)
        query_string = scope.get("query_string", b"")
        if isinstance(query_string, bytes):
            query_string = query_string.decode("utf-8")
        scope_serializable = {
            "type": scope.get("type", "http"),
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
        }
        scope_json = json.dumps(scope_serializable)

        # Convert receive events to the format expected by Rust
        rust_receive = self._convert_receive_events(receive_events)
        receive_json = json.dumps(rust_receive)

        # Call the Rust dispatch (synchronous)
        response_json = self._server.dispatch(scope_json, receive_json)

        # Parse response events
        response_events = json.loads(response_json)

        # Send events to the ASGI client (converting from Rust format)
        for event in self._convert_send_events(response_events):
            await send(event)

    def _convert_receive_events(self, events: list[dict[str, Any]]) -> list[dict[str, Any]]:
        """Convert Python ASGI receive events to Rust format."""
        converted = []
        for event in events:
            if event.get("type") == "http.request":
                body = event.get("body", b"")
                if isinstance(body, str):
                    body = body.encode("utf-8")
                converted.append({
                    "RequestBody": {
                        "body": list(body),
                        "more_body": event.get("more_body", False),
                    }
                })
            else:
                # Pass through other event types
                converted.append(event)
        return converted

    def _convert_send_events(self, events: list[dict[str, Any]]) -> list[dict[str, Any]]:
        """Convert Rust-format send events to standard ASGI format."""
        converted = []
        for event in events:
            if "ResponseStart" in event:
                data = event["ResponseStart"]
                headers = [
                    (k.encode("utf-8") if isinstance(k, str) else k,
                     v.encode("utf-8") if isinstance(v, str) else v)
                    for k, v in data.get("headers", [])
                ]
                converted.append({
                    "type": "http.response.start",
                    "status": data["status"],
                    "headers": headers,
                })
            elif "ResponseBody" in event:
                data = event["ResponseBody"]
                body = data.get("body", [])
                converted.append({
                    "type": "http.response.body",
                    "body": bytes(body) if isinstance(body, list) else body,
                    "more_body": data.get("more_body", False),
                })
            else:
                converted.append(event)
        return converted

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
