# Equinox 0.1.0 feature status

This document describes the current implementation accurately. A workspace or menu entry does not imply that every advanced workflow associated with that name is complete.

## Implemented in the current review source

- Object Mode and Edit Mode with vertex, edge and face selection.
- Mesh primitives: cube, plane, UV sphere, cylinder, cone and torus.
- Transform operations and gizmos for move, rotate and scale.
- Mesh operators: extrude, inset, loop cut, knife, fill, merge, delete, triangulate and normal recalculation.
- Undo/redo and object context actions.
- Mirror, Subdivision Surface, Decimate, Smooth, Bevel and Fill Holes modifiers.
- Wireframe, solid and textured display; Studio, Matcap-like, Toon, Normals, Unlit and Cinematic viewport shaders.
- Blender-inspired Scene Outliner with selectable mesh objects, Point / Sun / Spot / Area lights and a scene Camera.
- New scenes start with a Cube, a scene Sun and a transformable scene Camera.
- Scene lights and the scene Camera have independent transforms, can be selected from the viewport or Outliner, and support G / R / S plus the XYZ transform gizmo.
- Light inspector controls include transform, color, power, range, type-specific size / spot angle and a ground-shadow toggle. Camera inspector controls include transform, lens, perspective / orthographic projection and clipping planes.
- Independent resizable left workspace shelf and right Properties dock in Viewport, Shading, Texture, Rendering, Baking and Coding workspaces. The Outliner is present in the left shelf of each workspace.
- PNG/JPEG texture loading and a 2D UV/image view with projection modes and editable per-face-corner offsets.
- Smart UV projection helper (projection heuristic, not full seam-aware unwrap and packing).
- Basic simple diffuse/base-color PNG baking (no cast shadows, AO or indirect bounce).
- Real-time raster lighting from a directional sun and up to four point-style light contributions. Spot and Area items are editable scene objects but currently use the point-light shader path.
- OBJ, STL, ASCII PLY and supported glTF/GLB mesh import/export.
- Native file dialogs for model import/export, image loading, baking output and add-on creation.
- Restricted Equinox Script editor and `.eqx` scripted add-ons.
- Separate stdio MCP server for generating and validating OBJ files in a dedicated workspace.
- English, Russian, Spanish and German language choices, first-run setup, and in-app documentation. Some secondary UI labels may remain English.
- Autosave/recovery, low-end settings and resizable show/hide side shelves.

## Known limitations

- Cinematic is a fast raster shader, not an offline path tracer or full PBR renderer.
- Ground shadow preview is a fast screen-space projection from one enabled shadow-casting light onto the world Z=0 plane. It is not a shadow map and does not provide self-shadowing, mesh-to-mesh shadows, soft shadows or shadows for every light at once.
- No ray-traced shadows, global illumination, ambient occlusion bake or indirect-light bake.
- Baking is a simple UV-rasterized base-color/diffuse pass; it is not a complete game-engine lightmap baker.
- No full seam-aware UV unwrap, seam editing or UV island packing.
- No texture painting or full multi-material slot workflow.
- glTF import/export supports a mesh-focused subset; see [FORMATS.md](docs/FORMATS.md).
- Side panels can be resized and toggled independently, but free docking, arbitrary reordering and detachable panels are not implemented.
- Scene Camera is a transformable scene item with editable lens and projection settings. Align viewport copies its view approximately; a locked live camera-view mode and final camera render pipeline are not implemented.
- `.eqx` add-ons are restricted scene scripts, not native plugins or a general extension SDK.
- The MCP server does not control the live editor scene; it creates and validates OBJ files in its dedicated workspace.
- The application does not include rigging, animation, skeletal deformation or sculpting tools.

## Verification still required on Windows

Before considering the first public package, run `cargo check --all-targets` and `cargo build --release --bins` with the Windows MSVC toolchain. Then test each listed operator, workspace, file dialog, round-trip format and recovery workflow on an actual Windows machine. Validate glTF/GLB output in an external viewer or target engine.
