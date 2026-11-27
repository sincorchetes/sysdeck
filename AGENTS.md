# AGENTS.md — sysdeck

## Project

- Built on **Rust + systemd + D-Bus**, with a **TUI** and a color palette.
- Idea: a small control panel from which to manage our desktop.

## Language

- **Official language: American English (en-US).** PRs, commit messages, code comments, docs, identifiers and issues are written in en-US.
- **Secondary language: Spanish (es-ES).** It is for the application UI only, once the app exists.
- All user-facing strings go through i18n (`rust-i18n`, catalogs in `locales/`). Never hardcode UI text. en-US is the fallback; every key must exist in every catalog (enforced by a test).

## Code quality

- Follow the **Clean Code** definition: intention-revealing names, small functions that do one thing, no duplication, no dead code, comments only where the code cannot say it, errors handled explicitly.
- **Single Responsibility Principle:** every module, type and function has exactly one reason to change. UI rendering, application state and D-Bus access stay in separate modules; panels depend on traits, not on concrete D-Bus clients.
- **Size limit:** a source file should not exceed **300 lines** (tests included; split test files or modules before crossing it). Functions should stay short enough to read without scrolling. Judgment applies: if a split would hurt clarity, say why in the PR.

## Design

**Dashboard** layout:

- **Left**: panel with the icons of
  - Bluetooth
  - WiFi
  - Ethernet
  - VPN
  - Audio (WirePlumber and PipeWire)
  - Firewall: the active rules, **grouped by network interface**
  - Tasks and resources: a viewer of running tasks and their resource consumption (CPU, memory, I/O). Planned as another option; data source to be decided within the integration rule below
- **Right**: selecting an option shows a large **work area**.

**Integration rule:** everything goes through **D-Bus and systemd**. No external APIs or process forks.

## Rendering

- Rendering is **GPU**-accelerated, so GPU terminals such as **Ghostty, Kitty, Alacritty**… are taken into account.

## Roadmap

- Now: design and build the **console** (TUI).
- Future: a **desktop terminal** (Wayland session, wlroots…). Later; not in current scope.

## Workflow

- All changes go through a **PR** to the repository.
- There is a **versioning** system.

## Tests

Mandatory:

- Unit
- Integration
- Mutation
- Types

## Development environment

- **devenv** (NixOS).
