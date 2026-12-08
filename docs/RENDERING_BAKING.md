# Rendering and baking in Equinox 0.1.0

## Rendering workspace

The Rendering workspace displays the scene using the real-time **Cinematic** viewport shader. The renderer is based on OpenGL and uses a directional sun contribution, an ambient fill term and up to four point-style light contributions in the viewport shader.

Use the left Rendering panel to select the Cinematic preview, adjust ambient fill, and configure the viewport's ground-shadow preview. When the scene contains a Sun object, select it in the Outliner and edit its power and direction in the right Inspector; the legacy sun controls are shown only for scenes without a Sun object. The right Properties panel remains independent and shows the selected scene item or workspace settings. The Scene Outliner is available on the left in every workspace.

Use **Add → Light** or **Shift+A → Light** to add Point, Sun, Spot or Area scene items. Select a light in the viewport or Outliner to edit its transform, color, power and type-specific settings in Properties. Lights can also be moved, rotated and scaled using **G / R / S** or the XYZ gizmo. The scene Camera is also a selectable, transformable scene item with lens, projection and clipping controls.

## What Cinematic means

Cinematic is a custom, inexpensive raster material shader designed for interactive modeling. It is not a path tracer, ray tracer or physically based offline renderer. It does not calculate global illumination, ray-traced reflections, physically correct area-light shadows or full material graphs. Spot and Area lights are editable scene objects but currently use the point-light shader path. Preview light sources are not exported as glTF light objects or emissive mesh emitters.

The **Ground shadow preview** is a fast projection of one enabled shadow-casting source onto the world Z=0 plane. It is not shadow mapping: it does not calculate self-shadowing, mesh-to-mesh occlusion, soft shadows or simultaneous shadows from all lights. The scene Camera has editable transform, lens, projection and clipping settings. **Align viewport to camera** approximately copies its view; a locked live camera view and final camera render pipeline are not yet implemented.

## Baking workspace

The current Baking workspace exports a PNG using the active object's current UV projection. It rasterizes the UV triangles and fills them with the object's base color, optionally multiplied by a simple diffuse lighting estimate from the directional sun and point lights.

Workflow:

1. Select the object to bake.
2. Choose a UV projection in the Texture workspace if needed.
3. Open the Baking workspace.
4. Select a texture resolution.
5. Enable or disable the simple diffuse lighting contribution.
6. Choose **Bake PNG…** and select an output path.

## Current baking limitations

The current bake is a simple color/diffuse pass and does not sample an existing image texture. It does not compute cast shadows, ambient occlusion, indirect bounce light, lightmap visibility, physically based roughness/metallic/normal channels, padding/dilation or production-grade seam handling. Preview lights are not exported as engine light objects. Do not assume the PNG is a finished engine-ready lightmap without inspecting it in the target engine.
