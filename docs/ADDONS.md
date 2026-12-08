# Add-ons in Equinox 0.1.0

Equinox 0.1.0 add-ons are reusable **Equinox Script** files with the `.eqx` extension. They are text scripts interpreted by the same restricted command parser used by the Coding workspace.

## Create an add-on

1. Open **Coding** or the **Extensions** menu.
2. Choose **Create Add-on…**.
3. Select a filename in the native Save dialog. The suggested extension is `.eqx`.
4. Open the add-ons folder from **Coding → Open Add-ons Folder** or **Extensions → Open Add-ons Folder**.
5. Edit the `.eqx` file in a text editor or in the Equinox Coding workspace.
6. Restart the script from **Extensions** after saving the file.

The default folder on Windows is:

```text
%APPDATA%\Equinox\addons
```

Equinox discovers `.eqx` files in this folder. Each discovered file appears by filename in the Extensions menu.

## Example add-on

```text
# Small prop generator
cube Generated_Prop
select all
move 0 0 0.5
scale 0.75 0.75 0.75
color 0.78 0.48 0.23
```

The supported syntax is documented in [CODING.md](CODING.md). An add-on can only use those commands. It cannot define a new Rust tool, register a native UI panel, add a custom renderer, load arbitrary DLLs, access the network or run external programs.

## Current extension architecture

- File format: UTF-8 text, `.eqx` extension.
- Runtime: the built-in Equinox Script parser.
- Execution: the whole script is validated before scene operations are applied.
- Undo: one undo snapshot is created before the script is run.
- Permissions: no shell, network, arbitrary file I/O or operating-system API.

## What is not a supported add-on yet

Equinox 0.1.0 does not expose a general-purpose plugin SDK, Rust dynamic-library loading, user-defined C++/Rust extensions, custom property panels, custom shaders or extension installation from an online marketplace. Those capabilities would need a separate versioned API and compatibility design.
