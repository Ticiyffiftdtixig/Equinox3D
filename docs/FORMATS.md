# Import and export formats

Equinox 0.1.0 uses native file dialogs with format filters. The actual supported subset is listed below.

| Format | Import | Export | Notes |
|---|:---:|:---:|---|
| OBJ | Yes | Yes | Mesh geometry. OBJ export also writes MTL and a base-color PNG sidecar where applicable. |
| STL | Yes | Yes | Import accepts binary and ASCII STL; export writes binary STL. |
| PLY | Yes | Yes | ASCII PLY only. Binary PLY and PLY materials are not handled. |
| glTF 2.0 (`.gltf`) | Yes | Yes | Supported mesh geometry; export writes JSON glTF plus a binary buffer and PNG texture. |
| GLB (`.glb`) | Yes | Yes | Binary glTF for the supported geometry subset. |

## glTF subset

The importer focuses on standard mesh primitives. It does not currently promise support for node hierarchies and node transforms, skinning, animation, morph targets, sparse accessors, data-URI buffers, compressed geometry extensions or the complete material model. The exporter is mesh-focused and does not serialize animation or armatures.

Always validate an export in the target tool (for example, a game engine or a glTF viewer) before relying on it in a production project.
