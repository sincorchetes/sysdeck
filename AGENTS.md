# AGENTS.md — sysdeck

## Project

- Built on **Rust + systemd + D-Bus**, with a **TUI** and a color palette.
- Idea: a small control panel from which to manage our desktop.

## Language

- **Official language: American English (en-US).** PRs, commit messages, code comments, docs, identifiers and issues are written in en-US.
- **Secondary language: Spanish (es-ES).** It is for the application UI only, once the app exists.
- All user-facing strings go through i18n (`rust-i18n`, catalogs in `locales/`). Never hardcode UI text. en-US is the fallback; every key must exist in every catalog (enforced by a test).

## Design

**Dashboard** layout:

- **Left**: panel with the icons of
  - Bluetooth
  - WiFi
  - Ethernet
  - VPN
  - Audio (WirePlumber and PipeWire)
  - Firewall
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
