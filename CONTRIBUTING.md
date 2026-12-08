# Contributing to Equinox 0.1.0

Thank you for your interest in Equinox. The project is under private review while core workflows and Windows packaging are being validated.

## Development setup

- Rust stable, Windows MSVC target for the primary platform.
- Visual Studio Build Tools with Desktop development with C++.
- Windows 10/11 SDK.

Build and check all targets:

```powershell
cargo check --all-targets
cargo build --release --bins
```

The default application is `equinox`; the independent MCP server is `equinox-mcp`.

## Project conventions

- Keep editor state and operations in Rust; avoid adding unnecessary heavy dependencies.
- Prefer small, testable mesh and format functions over UI-only placeholders.
- Keep file dialogs native on desktop platforms.
- Do not label a feature as complete until its underlying operation works and has been tested.
- Preserve the restricted Equinox Script security model. Do not add shell, network or arbitrary filesystem access to `.eqx` scripts.
- Keep the user-facing product version at `0.1.0` during the first-public-version review period.

## Pull request expectations

Describe the user-visible behavior, affected files, testing performed and known limitations. Include screenshots for significant viewport or UI changes. For format changes, include a small sample or a reproducible round-trip test.
