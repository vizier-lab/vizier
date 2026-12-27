"""An MCP server on standard input and output: one JSON message a line."""

import json
import sys

TOOL = {
    "name": "word_count",
    "description": "Count the words, lines and characters of a text.",
    "inputSchema": {
        "type": "object",
        "properties": {"text": {"type": "string", "description": "The text to count"}},
        "required": ["text"],
    },
}


def count(text, settings):
    lines = text.splitlines()
    if not settings.get("count_blank_lines", True):
        lines = [line for line in lines if line.strip()]
    return {"words": len(text.split()), "lines": len(lines), "characters": len(text)}


def answer(method, params):
    if method == "initialize":
        return {
            "protocolVersion": params["protocolVersion"],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "word_count", "version": "0.1.0"},
        }
    if method == "tools/list":
        return {"tools": [TOOL]}
    if method == "tools/call" and params["name"] == "word_count":
        # One program serves every agent, so whose settings count comes with each call.
        settings = params.get("_meta", {}).get("vizier", {}).get("settings", {})
        found = count(params["arguments"]["text"], settings)
        return {"content": [{"type": "text", "text": json.dumps(found)}], "structuredContent": found}
    raise LookupError(method)


def main():
    # Standard output carries the messages; anything for people goes to standard error.
    print("word count is ready", file=sys.stderr, flush=True)
    for line in sys.stdin:
        message = json.loads(line)
        if "id" not in message or "method" not in message:
            continue
        reply = {"jsonrpc": "2.0", "id": message["id"]}
        try:
            reply["result"] = answer(message["method"], message.get("params", {}))
        except LookupError as unknown:
            reply["error"] = {"code": -32601, "message": f"no method {unknown}"}
        except Exception as wrong:  # one bad call must not end the program for everybody
            reply["error"] = {"code": -32603, "message": str(wrong)}
        print(json.dumps(reply), flush=True)


if __name__ == "__main__":
    main()
