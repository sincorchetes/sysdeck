# AGENTS.md — sysdeck

## Proyecto

- Basado en **Rust + systemd + D-Bus**, con interfaz **TUI** y paleta de colores.
- Idea: un pequeño panel de control desde el que gestionar nuestro escritorio.

## Diseño

Layout tipo **tablero**:

- **Izquierda**: panel con los iconos de
  - Bluetooth
  - WiFi
  - Ethernet
  - VPN
  - Audio (WirePlumber y PipeWire)
  - Firewall
- **Derecha**: al seleccionar una opción, se muestra un **área de trabajo extensa**.

**Regla de integración:** todo se lleva a cabo mediante **D-Bus y systemd**. Nada de APIs externas ni forks de procesos.

## Renderizado

- Se usará la **GPU** para renderizar, así que se tienen en cuenta terminales como **Ghostty, Kitty, Alacritty**…

## Hoja de ruta

- Ahora: diseñar y construir la **consola** (TUI).
- Futuro: un **desktop terminal** (sesión Wayland, wlroots…). Más adelante; no es alcance actual.

## Flujo de trabajo

- Todos los cambios se hacen mediante **PR** al repositorio.
- Hay sistema de **versionado**.

## Tests

Son obligatorios:

- Unitarios
- Integración
- Mutación
- Tipos

## Entorno de desarrollo

- **devenv** (NixOS).
