# Sharing and recording the screen

Asked for by the user on 2026-12-11. **Decided by the user** that day:

- **A portal of our own in Rust** (`sysdeck-portal`), not `xdg-desktop-portal-wlr`.
- **Ask every time.** Each capture is chosen by the user in a window of ours; nothing is remembered.
- **Recording with a shortcut of our own** (area, screen or window, with sound if wanted), besides OBS through the portal.

## Who may see the screen

Seeing the screen is for the **session** level only (`compositor-protocols.md`): `ext-image-copy-capture` is announced to the programs the compositor starts for it, each with a connection of its own, and to nobody else. Other programs ask the portal, and the portal asks the user.

Any program of the user can call the portal on the session bus, with whatever name it claims. That is why **consent is the window, not the caller's identity**: nothing is captured without the user choosing it there.

**What this does not protect from:** once shared, the picture travels through PipeWire, where an unsandboxed program of the same user can also read it. The bar says that the screen is being captured. While the screen is locked no new picture is given.

## How the picture reaches the portal

Writing into a program's shared memory needs `unsafe` with `smithay`, and the project forbids it outside `sysdeck-pam`. **The user chose** (2026-12-11) no new exception: the portal reserves a **buffer of the graphics card**, the compositor draws into it and the portal reads it.

**Measured the same day, with a throwaway program, on a GeForce RTX 4060 Ti (NVIDIA's open modules), only asking `gbm` for buffers:** one asked for drawing was made but could not be read; one asked for drawing and linear was refused; one asked only linear was read. **Not tried:** whether the compositor can draw into that last one after all (through EGL), nor a copy by the graphics card from a drawable buffer to a readable one, nor other drivers. So this is a sign of trouble on NVIDIA, **not a proof that it cannot be done**. Intel and AMD are expected to work and are **not yet measured**. **Nothing of the capture is built until the user has run the check below** and decided from its result.

## The check on a real machine

Run it on the computer where the screen is to be shared, from the repository, in a session of yours (no `sudo`). It only makes buffers of its own and shows nothing.

```sh
cd ~/Projects/sysdeck    # or wherever the repository is cloned
git pull
nix build --impure --expr 'with (builtins.getFlake "nixpkgs").legacyPackages.x86_64-linux; callPackage ./nix/gpu-capture-check.nix { }'
./result/bin/sysdeck-gpu-capture-check
```

**It passes** if the last line says `APTO`: some line marked `drawable` shows `made: yes  shared: yes  read: yes`. **It fails** if it says `NO APTO`.

**Report:** the whole output, and the card (`lspci | grep -Ei 'vga|3d|display'`). Afterwards `rm result`.

**What a pass does not prove:** that the compositor's drawing into such a buffer comes out right. That is only known once phase 1 is built, and is then tried on the same machine.

**With the result:** a pass on the laptop means phase 1 is built this way (NVIDIA stays without capture until something else is decided); a fail is first looked into (see what was not tried, above), and only then means choosing again between a small `unsafe` exception and passing the pictures through files of a private channel.

## Phases, each tried before the next

1. **The compositor gives pictures of a screen** (`ext-image-copy-capture` with a screen as source), into buffers of the graphics card, when the screen changed. **Built 2026-12-12** (the check passed on the user's machine), `crates/sysdeck-wm/src/capture.rs` and `screen/capture.rs`: no shared memory is offered (`shm` is empty), only `dmabuf` formats the card can draw into; only a client with the portal role sees the globals (`SYSDECK_WM_PORTAL` names the program the compositor starts, nothing starts while it is unset); a frame waits until the screen was drawn again; nothing is given while the screen is locked. **Not yet tried with a real client**: that the drawing into such a buffer comes out right on NVIDIA is the next test (see above). The pointer is not drawn into the picture yet.
2. **`sysdeck-portal`:** `org.freedesktop.impl.portal.ScreenCast`, our window to choose, and the stream over PipeWire. `pipewire` crate (MIT), no `unsafe` of ours. Built in steps:
   - **2a, built 2026-12-12:** the crate (binary `xdg-desktop-portal-sysdeck`, the name `xdg-desktop-portal` expects of a backend) with the D-Bus side only: `CreateSession`, `SelectSources`, `Start`, the `Request` and `Session` objects, and the sessions kept bounded (16 at once, names of at most 255 bytes, paths only under the folders of the frontend). It offers **monitors only, cursor hidden, nothing remembered**; `Start` is answered by a `Sharer` trait, and until 2b-2d exist the only one is `Unavailable`, which fails. `data/portal/sysdeck.portal` and `sysdeck-portals.conf` tell the frontend to use it when `XDG_CURRENT_DESKTOP=sysdeck`. The compositor starts it with `SYSDECK_WM_PORTAL=xdg-desktop-portal-sysdeck` (not yet by default).
   - **2b, written 2026-12-12, not yet run against a compositor:** the Wayland client of the portal (`src/capture/`), over the private connection the compositor gives it. It binds `ext-image-copy-capture`, the output source and `linux-dmabuf`, reads what the session allows (formats, modifiers, the card), makes a `gbm` buffer of the liked format (`XRGB8888` first), hands it over as a `dmabuf`, asks for one frame and reads it. Everything the compositor says is bounded (16 screens, 64 formats, 256 modifiers, 64-character names, sizes up to 16384 by 16384). **To try it on the real machine** (a throwaway wrapper, because the compositor starts the program with no arguments): `printf '#!/bin/sh\nexec xdg-desktop-portal-sysdeck --try-capture "$XDG_RUNTIME_DIR/try.ppm"\n' > ~/try-portal && chmod +x ~/try-portal`, then start `sysdeck-wm` with `SYSDECK_WM_PORTAL=$HOME/try-portal` and look at the PPM (`rm` it afterwards: it is not overwritten). **The pass criterion** is a picture of the screen with the right colors; a black or garbled one is exactly the doubt left by the check (drawing into a buffer that can be read, on NVIDIA). A wrong buffer layout is reported as an error, not guessed.
   - **2c, written 2026-12-12, not yet run against a compositor:** the window to choose a screen, every time (`src/chooser/`): a `layer-shell` panel in the middle, over everything, with the keyboard to itself, in the look of the password window (`↑↓` or `j`/`k` or `1`-`9` to choose, Enter to share, Esc to cancel). It lives on a thread of its own with its own queue on the **one** connection the compositor gives the portal (`WAYLAND_SOCKET` can be taken only once, so the capture and the window share it). One question at a time; the name the program gives itself is cleaned and cut, and is only a hint: what is shared is what the user sees on the list. A program that takes its request back closes the window (looked at every 250 ms). For this the compositor lets the `Portal` role draw over windows and take the keyboard, like the password window. After a choice there is still no stream (2d), so the request ends in failure; saying no is told to the program as such. **Not yet:** screens that appear after the portal started are not listed.
   - **2d, written 2026-12-12:** the stream over PipeWire (`src/stream.rs`). **Decided here:** the buffer made for the compositor is a `gbm` buffer that can be drawn into and read (what the check proved); each picture is copied by the CPU into the memory PipeWire gave (`MemFd` or `MemPtr`, never `DmaBuf`), since handing the card's own buffer to PipeWire needs raw pointers (`unsafe`). A copy of one picture costs about 8 MB at 1080p; zero-copy waits until it is measured to matter. **How it works:** after the choice, one thread follows the screen (`capture::Feed`: the session and the buffer are made once, each picture reuses them, and the wait for the compositor is cut every 100 ms to look at whether the share was stopped) and puts each picture in a slot that holds only the newest; the thread of the loop of PipeWire is told, and the stream, which sets its own pace (`DRIVER`), asks for a buffer and copies. The only format offered is the one the pictures already are in (`XRGB8888` is `BGRx` in the names of `spa`), with a rate that is not fixed (0 up to 144), so a screen that does not change sends nothing. The node is named `sysdeck-screen`. Closing the session, or the compositor stopping the capture, ends the stream. **Tried here against a real PipeWire** (a private daemon with a minimal configuration, `src/stream/tests.rs`, skipped where `pipewire` is not on the path): the node appears as `Stream/Output/Video`, goes away when the share stops, a reader linked with `pw-link` receives pictures of the right size, row length and content, and a screen that cannot be followed or a PipeWire that is not there end the request. **Not tried:** the pictures of a compositor on a real card (only made-up ones were used), a real recorder or browser reading it, and `xdg-desktop-portal` itself. **Known limits:** a screen that changes its resolution ends the stream (the buffer is not made again); only one screen at a time; no pointer in the picture. New dependencies: `pipewire` 0.9 (MIT, with `libspa`, both `-sys` crates, `nix`, `cookie-factory`) and `gbm` 0.18 (MIT, with `drm-fourcc`); their build needs `bindgen` (BSD-3-Clause), `libclang` and `libpipewire` (in `devenv.nix`). **The NixOS package of the portal is not written yet** and will need `rustPlatform.bindgenHook` and `pipewire` as inputs.
3. **Recording** with a shortcut: the same pictures, encoded by `ffmpeg`, run as a program.
4. **The bar** shows that the screen is being captured.

Later, each its own step: a window as source (needs the list of windows, for the session only), the `Screenshot` portal.
