<div align="center">
  <img src="assets/equinox-readme-banner.svg" alt="Equinox — polygon 3D modeling workspace" width="100%" />
  <h1>Equinox 0.1.0</h1>
  <p><strong>A focused polygon 3D modeling workspace, built with Rust.</strong></p>
  <p>
    <img alt="Version" src="https://img.shields.io/badge/version-0.1.0-477f78" />
    <img alt="Language" src="https://img.shields.io/badge/language-Rust%202021-orange?logo=rust&logoColor=white" />
    <img alt="UI" src="https://img.shields.io/badge/UI-egui%200.29-477f78" />
    <img alt="Renderer" src="https://img.shields.io/badge/renderer-OpenGL-477f78" />
    <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%20x64-2878c8?logo=windows&logoColor=white" />
  </p>
  <p><a href="README.ru.md">Русская версия README</a> · <a href="docs/CODING.md">Coding guide</a> · <a href="docs/ADDONS.md">Add-ons</a> · <a href="docs/MCP.md">MCP server</a></p>
</div>

**Equinox 0.1.0 is the project's first public-facing product version.** This repository is currently being reviewed privately. Do not treat the presence of a source archive or CI workflow as a published release or as evidence that every advanced feature is production-complete.

## What is Equinox?

Equinox is a desktop polygon-modeling application for creating, inspecting and editing 3D mesh objects. It brings a compact, Blender-inspired workspace layout to a native Rust application, with an emphasis on direct mesh editing, approachable controls, a responsive real-time viewport and straightforward interchange with other 3D tools.

The editor is implemented in Rust rather than being a web application or a wrapper around another DCC program. Mesh data, selection, modeling operators, modifier evaluation, UV projection, application state and interchange code are maintained in this repository.

## Screenshots

### Object Mode

![Equinox Object Mode](docs/images/viewport-object-mode.png)

### Edit Mode

![Equinox Edit Mode](docs/images/viewport-edit-mode.png)

## Main capabilities

### Modeling and editing

- Object Mode and Edit Mode.
- Vertex, edge and face selection.
- Primitive creation: cube, plane, UV sphere, cylinder, cone and torus.
- Move, rotate and scale gizmos with axis handles and center controls.
- Mesh operators: extrude, inset, loop cut, knife, fill, merge, delete, triangulate and recalculate normals.
- Undo and redo.
- Object context actions, object rename and transform controls.
- Modifier stack: Mirror, Subdivision Surface, Decimate, Smooth, Bevel and Fill Holes.

### Viewport and shading

- Wireframe, solid and textured display modes.
- Studio, Matcap-like, Toon, Normals, Unlit and Cinematic viewport shaders.
- Grid, X-Ray, overlays, back-face culling and low-end settings.
- A lightweight real-time lighting preview with a directional sun and up to four point-style light contributions.
- A Blender-inspired Scene Outliner with selectable Point, Sun, Spot and Area lights plus a separate scene Camera.
- Lights and Camera can be selected, transformed with G / R / S and the XYZ gizmo, and configured in the right Properties inspector.
- Independent resizable left workspace shelves and right Properties panels in Viewport, Shading, Texture, Rendering, Baking and Coding.

**Rendering scope:** Cinematic is a custom real-time raster shader. Spot and Area lights are editable scene objects but currently follow the point-light shader path. Ground shadows are a fast projection onto the world Z=0 plane from one enabled shadow-casting source; they are not shadow maps and do not provide self-shadowing, mesh-to-mesh shadows or soft shadows. The editable scene Camera supports transform, lens and projection controls, but there is no locked live camera view or final camera render pipeline yet. Cinematic is not a path tracer and does not calculate global illumination or ray-traced reflections.

### UV and textures

- Dedicated Texture workspace with a 2D image/UV view and a 3D material preview.
- PNG and JPEG image loading through the native file picker.
- Projection modes: Box, Planar XY/XZ/YZ, Spherical, Cylindrical, Front, Top, Side and Triplanar preview.
- Smart UV projection helper that selects a starting projection based on mesh proportions.
- Editable per-face-corner UV offsets in Edit Mode. Vertex, edge and face selection is reflected in the 2D UV view.
- `U` opens UV projection options.

**UV scope:** Smart UV is currently a projection heuristic. It does not yet provide a full seam-marking, island-unwrapping and island-packing workflow. Texture painting and multi-material editing are not included.

### Rendering and texture baking

- Separate Rendering and Baking workspaces.
- Directional sun settings and point-light controls.
- A simple CPU texture bake to PNG using the active mesh's current UV projection, object base color and optional direct diffuse contribution from the sun and point lights.

**Baking scope:** the current bake is a basic diffuse/base-color pass. It does not calculate cast shadows, ambient occlusion, indirect bounce lighting, lightmaps with visibility, or physically based material channels. Treat it as an early utility rather than a complete game-engine lightmap baker.

### Import and export

Use **File → Import Model** or **File → Export Model**. Native file dialogs provide format filters; users do not need to type an extension manually.

| Format | Import | Export | Current scope |
|---|:---:|:---:|---|
| OBJ | Yes | Yes | Mesh geometry; export also writes material and base-color image sidecars where applicable. |
| STL | Yes | Yes | Binary and ASCII STL import; binary STL export. |
| PLY | Yes | Yes | ASCII PLY only. |
| glTF 2.0 (`.gltf`) | Yes | Yes | Mesh geometry with supported attributes; export writes `.gltf`, `.bin` and a PNG texture. |
| GLB (`.glb`) | Yes | Yes | Binary glTF import/export for the supported geometry subset. |

The glTF importer currently focuses on standard mesh geometry. It does not promise support for node hierarchies, skins, animation, morph targets, sparse accessors, compressed extensions or every material feature. Verify exported assets in the target engine or viewer before shipping them.

### Workspaces and interface

- Viewport, Shading, Texture, Rendering, Baking and Coding workspaces.
- Workspace-specific left tool shelves with a Scene Outliner in every workspace.
- A separate right Properties dock in every workspace, showing the selected scene item as well as workspace-specific settings.
- Resizable side shelves, visibility controls and restore-default-layout action.
- Standard and Classic interface styles, light/dark modes and custom accent color in Standard mode.
- First-run setup and Preferences include English, Russian, Spanish and German language choices. Some advanced labels and workflows may remain English while localization is being completed.
- In-app Documentation is available from the prominent top-bar Documentation button, first-run setup and `F1`. Preferences can also be opened with `Ctrl+Shift+P`. Window launch requests are deferred until the next UI frame so the launcher click cannot immediately dismiss the newly opened window.

**Panel scope:** left and right side panels can be resized and shown/hidden independently. Full free docking, detaching and arbitrary drag-and-drop rearrangement of panels are not implemented yet.

### Coding and add-ons

Equinox includes a deliberately restricted scene-command language named **Equinox Script**. The editor and `.eqx` add-ons use the same parser. Scripts support primitive creation, selection, transforms, color changes and deletion of selected objects.

```text
# A small scene setup
cube Base
plane Ground
sphere Accent
select all
move 0 0 1
color 0.22 0.58 0.78
```

Scripts are validated before operations are applied. Equinox Script is not Python or Lua and has no shell, network, arbitrary filesystem or operating-system access. Add-ons are `.eqx` text scripts, not native DLLs or unrestricted Rust plugins.

- [Human guide to Coding](docs/CODING.md)
- [Add-on creation and format](docs/ADDONS.md)

### Equinox MCP server

The repository includes a separate stdio MCP server executable, `equinox-mcp`. Its current tools can create basic OBJ primitives, validate OBJ files, create validated OBJ files and list the MCP workspace. The server writes only inside `%LOCALAPPDATA%\Equinox\MCPWorkspace` and refuses path traversal and overwrites.

The current MCP server does **not** control the live editor scene or expose arbitrary file, shell, process or network access. Created models can be imported into Equinox using File → Import Model.

See [MCP server documentation](docs/MCP.md).

## Technology stack

| Layer | Technology |
|---|---|
| Language | Rust 2021 |
| Desktop framework | eframe 0.29 |
| Immediate-mode UI | egui 0.29 |
| OpenGL integration | egui_glow / glow |
| Math | glam 0.29 |
| Serialization | serde and serde_json |
| Image I/O | image 0.25 (PNG/JPEG) |
| Native file dialogs | rfd 0.15 |
| Renderer | Custom OpenGL shaders, vertex buffers and cached mesh uploads |
| MCP transport | JSON-RPC over stdio |
| Main target | Windows 10/11 x64 (MSVC) |

## Build on Windows

### Requirements

- Windows 10 or Windows 11, x64.
- Stable Rust toolchain with the `x86_64-pc-windows-msvc` target.
- Visual Studio Build Tools with **Desktop development with C++**.
- MSVC x64/x86 tools and a Windows 10/11 SDK.

### Build both executables

From the repository root:

```powershell
cargo check --all-targets
cargo build --release --bins
```

The outputs are:

```text
target\release\equinox.exe
target\release\equinox-mcp.exe
```

You can also run `EQUINOX-BUILD.cmd` to initialize the MSVC environment, check the project and build the binaries. The script writes a diagnostic log to your Downloads folder.

## User data and recovery

- Scene recovery: `%LOCALAPPDATA%\Equinox\autosave\equinox_autosave.json`
- MCP workspace: `%LOCALAPPDATA%\Equinox\MCPWorkspace`
- Add-ons: `%APPDATA%\Equinox\addons`

Preferences are stored through eframe persistence. The autosave interval can be changed in Preferences. Keep a separate backup of important project data; Equinox 0.1.0 is still under private review.

## Project documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Coding guide](docs/CODING.md)
- [Add-on guide](docs/ADDONS.md)
- [MCP server](docs/MCP.md)
- [Rendering and baking scope](docs/RENDERING_BAKING.md)
- [File format support](docs/FORMATS.md)
- [Feature status](FEATURE_STATUS.md)
- [Contributing](CONTRIBUTING.md)
- [Security](SECURITY.md)
- [Private release review checklist](RELEASE-CHECKLIST.md)

## License

A project license has not yet been selected. Until a `LICENSE` file is added, do not assume the source is licensed for redistribution, modification or reuse.
