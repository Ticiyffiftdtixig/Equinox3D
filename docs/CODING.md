# Coding in Equinox 0.1.0

Equinox includes a small built-in scene automation language called **Equinox Script**. It is designed for repeatable modeling actions inside the editor. It is deliberately limited: it is not Python, Lua, JavaScript, a terminal or a general-purpose programming language.

## Open the Coding workspace

1. Start Equinox and finish the first-run setup.
2. Select the **Coding** workspace in the workspace row.
3. Type or paste commands into the large Script Editor.
4. Press **Run**.
5. Read the result in the **Output** section below the editor.
6. Use **Documentation → Coding** for the in-app quick guide.

Each non-empty line contains one command. Lines beginning with `#` are comments and are ignored.

## Supported commands

| Command | Purpose | Example |
|---|---|---|
| `cube NAME` | Create a cube | `cube Crate` |
| `plane NAME` | Create a plane | `plane Ground` |
| `sphere NAME` | Create a UV sphere | `sphere Orb` |
| `cylinder NAME` | Create a cylinder | `cylinder Pillar` |
| `select all` | Select all scene objects | `select all` |
| `select none` | Clear object selection | `select none` |
| `move X Y Z` | Move selected objects by an offset | `move 0 0 1.5` |
| `scale X Y Z` | Scale selected objects on each axis | `scale 1.2 1.2 1.2` |
| `rotate X Y Z` | Rotate selected objects in degrees around X, Y and Z | `rotate 0 0 45` |
| `color R G B` | Set selected objects' base color; values are clamped to 0–1 | `color 0.2 0.6 0.8` |
| `delete_selected` | Delete selected objects | `delete_selected` |

Names are a single token. Use underscores instead of spaces, for example `Main_Camera_Prop`.

## Example: create a simple scene

```text
# Create a few objects
cube Base
plane Ground
sphere Accent
cylinder Column

# Select everything and move it upward
select all
move 0 0 1

# Scale all selected objects
scale 1.1 1.1 1.1

# Give the selection a blue material color
color 0.22 0.48 0.82
```

## Example: create an object and leave only it selected

```text
select none
cube Small_Prop
select all
move 1 0 0.5
color 0.82 0.42 0.2
```

Because `select all` selects every object in the scene, this second example is best used in an empty scene or after saving a copy of the scene.

## Execution and safety model

- Equinox parses the complete script before applying scene operations. A syntax error stops the script before the planned operations are applied.
- The editor creates an undo snapshot before running a valid script. Use Undo if the result is not what you expected.
- Script commands act on scene objects; they do not edit mesh topology at vertex level.
- There are no loops, variables, functions, imports, plugins from package registries or arbitrary code execution.
- Scripts cannot read or write arbitrary files, access the network, invoke a shell, launch processes or call operating-system APIs.
- Scripts are not sandboxed Rust or native code; the parser only accepts the explicit command list above.

## Save a reusable script as an add-on

Select **Create Add-on…** from Coding or **Extensions → Create Add-on…**. The save dialog creates a `.eqx` file under the user add-ons directory. See [ADDONS.md](ADDONS.md) for how add-ons are discovered and run.

## Troubleshooting

**The script says “unknown command”.** Check spelling and use only the commands in the table. Each command must be on its own line.

**Transform commands do nothing.** Select the intended objects first. `move`, `scale`, `rotate` and `color` operate on the current object selection.

**A name with spaces is rejected or split.** Use underscores: `cube Wooden_Crate`.

**The result is not what you expected.** Press Undo, simplify the script to a few lines, run it again and inspect Output. Save a scene copy before running a destructive `delete_selected` command.

## Global shortcuts

- `F1` opens Documentation.
- `Ctrl+Shift+P` opens Preferences.

These shortcuts are ignored while a text editor is actively requesting keyboard input.
