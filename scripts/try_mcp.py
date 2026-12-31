"""Check that a packaged NeoLoop answers as an MCP server: initialize it through
pipes, as a client does, then close its input and expect a clean exit."""

import json
import subprocess
import sys

messages = [
    {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "ci", "version": "1"},
        },
    },
    {"jsonrpc": "2.0", "method": "notifications/initialized"},
]
result = subprocess.run(
    [sys.argv[1], "--mcp"],
    input="".join(json.dumps(message) + "\n" for message in messages),
    capture_output=True,
    text=True,
    timeout=30,
)
print(result.stdout, result.stderr, sep="\n")
answer = json.loads(result.stdout.splitlines()[0])
if result.returncode != 0 or answer["result"]["serverInfo"]["name"] != "neoloop":
    sys.exit(f"unexpected answer, exit code {result.returncode}")
