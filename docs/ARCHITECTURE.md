# Equinox 0.1.0 architecture

## Overview

Equinox is a native Rust desktop application. The default executable is the editor; `equinox-mcp` is a separate stdio tool server.

- `src/main.rs` owns application state, settings, mesh objects, first-class scene lights and the scene Camera, recovery snapshots, restricted Equinox Script execution and import/export dispatch.
- `src/mesh.rs` contains polygon mesh data, selection, primitive creation, UV projection and GPU buffer generation.
- `src/ops.rs` implements mesh editing operations.
- `src/modifiers.rs` evaluates the modifier stack.
- `src/camera.rs` contains camera controls, projection and viewport math.
- `src/viewport.rs` handles viewport input, transform gizmos, mesh/light/camera picking, the UV workspace, scene-item handles, ground-shadow preview and Coding workspace UI.
- `src/panels.rs` builds menus, the shared Scene Outliner, independent left workspace shelves and right Properties inspector, preferences, native file dialogs and in-app documentation.
- `src/render.rs` owns OpenGL shader programs, cached GPU buffers, texture upload and draw passes.
- `src/formats.rs` implements STL, PLY and glTF/GLB interchange helpers.
- `src/bin/equinox_mcp.rs` is an independent MCP stdio server. It writes validated OBJ files only within its own workspace.

## Rendering path

Mesh edits update CPU-side geometry and revision counters. `GpuShared` uploads changed interleaved vertex buffers to OpenGL and caches GPU mesh data by object ID. The viewport draws the grid, material pass, wire overlay and Edit Mode selection overlays.

The Cinematic shader is a fast raster preview. It combines directional lighting, ambient fill and up to four point-style light contributions. Scene lights and the scene Camera are independent scene items with their own transforms and inspector settings. Spot and Area light types are represented in the scene and editable, but are currently sent through the point-light shader path.

The viewport can project one enabled shadow-casting light onto the world Z=0 plane as a low-cost preview. This is not a shadow-map implementation: it does not calculate self-shadowing, mesh-to-mesh occlusion, soft shadows or simultaneous shadows from every source. The scene Camera has editable lens, projection and clipping settings; aligning the viewport is approximate and does not provide a locked camera view or final render pipeline.

## UV representation

Automatic UV coordinates are calculated from mesh positions, normals and bounds. Editable UV changes are stored as per-face-corner offsets layered on top of the selected projection. This lets adjoining faces use different UV values at a seam without duplicating mesh vertices.

When a topology-changing modifier changes face/corner layout, invalid offsets are discarded rather than mapped onto unrelated corners.

## Baking

The current PNG bake rasterizes UV triangles and writes base color with optional simple diffuse contribution. It does not calculate shadows, ambient occlusion or indirect lighting.

## Equinox Script and add-ons

`.eqx` scripts use a small command parser in `src/main.rs`. The complete source is parsed before scene operations are applied. The language does not provide shell, network, arbitrary file I/O or operating-system access.

## MCP process

`equinox-mcp` uses JSON-RPC over stdio. It provides a small tool set for creating and validating OBJ files and listing its dedicated workspace. It does not connect to the live editor state. File writes are restricted to `%LOCALAPPDATA%\Equinox\MCPWorkspace`; path traversal and overwriting existing files are rejected.

## Persistence

Preferences use eframe persistence. Scene recovery snapshots are stored under `%LOCALAPPDATA%\Equinox\autosave`. Add-on scripts are stored under `%APPDATA%\Equinox\addons`.
