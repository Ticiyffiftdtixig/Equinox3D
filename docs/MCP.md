# Equinox MCP server 0.1.0

Equinox ships a separate executable, `equinox-mcp.exe`, implementing a small Model Context Protocol (MCP) server over standard input/output (stdio). It allows an MCP-compatible client to generate and inspect simple OBJ mesh files in a dedicated workspace.

## Build

Build all binaries from the repository root:

```powershell
cargo build --release --bins
```

The MCP executable is:

```text
target\release\equinox-mcp.exe
```

## Configure an MCP client

MCP clients generally need a server name, executable path and optional arguments. For a client that accepts a `mcpServers` JSON object, use an absolute path to the executable, for example:

```json
{
  "mcpServers": {
    "equinox": {
      "command": "C:\\Users\\YOUR_USER\\source\\Equinox\\target\\release\\equinox-mcp.exe",
      "args": []
    }
  }
}
```

Replace the example path with the real path on your computer. The server uses stdio; do not start it in a terminal that writes banners or status text to stdout. Protocol messages are JSON-RPC lines, and stdout is reserved for protocol responses.

## Available tools

### `create_primitive_obj`

Creates a simple cube, plane or pyramid OBJ file.

Arguments:

- `name`: filename only, without directory components.
- `shape`: `cube`, `plane` or `pyramid`.

### `create_obj_file`

Validates and writes supplied OBJ text.

Arguments:

- `name`: filename only.
- `obj_text`: OBJ text, maximum 2 MiB.

### `validate_obj`

Reads an OBJ from the MCP workspace and checks supported vertex, texture-coordinate, normal and face records.

Arguments:

- `name`: filename only.

### `list_workspace_models`

Lists OBJ files in the MCP workspace. It takes no arguments.

## Workspace and safety

The MCP server uses:

```text
%LOCALAPPDATA%\Equinox\MCPWorkspace
```

The server:

- Accepts filenames rather than arbitrary paths.
- Rejects path separators and drive prefixes.
- Creates new files only and refuses to overwrite an existing file.
- Limits OBJ text input to 2 MiB.
- Validates vertex coordinates and face indices before writing.
- Does not expose shell commands, process launching, network requests or arbitrary filesystem browsing.

## Import a generated model into Equinox

1. Ask the MCP client to create an OBJ file.
2. In Equinox, choose **File → Import Model**.
3. Navigate to `%LOCALAPPDATA%\Equinox\MCPWorkspace`.
4. Select the generated `.obj` file.

## Current limitations

This is an initial MCP tool set. It does not operate on the currently open Equinox scene, change the selection, edit an existing object, configure materials or invoke the viewport. It generates OBJ assets in a dedicated folder for later import. The tool set is intentionally small until the application has a stable external scene API.
