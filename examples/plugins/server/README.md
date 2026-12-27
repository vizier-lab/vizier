# Word count

An example of a plugin that is a program: an MCP server on standard input and output, written with
nothing but Python's standard library.

- `vizier-plugin.yaml` says what it is, what it needs and how it is started.
- `install.sh` is run once, after somebody approved it.
- `server.py` answers `tools/list` and `tools/call`. The settings of the agent that calls come with
  each call, in `_meta.vizier.settings`.
