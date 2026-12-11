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

1. **The compositor gives pictures of a screen** (`ext-image-copy-capture` with a screen as source), into buffers of the graphics card, when the screen changed.
2. **`sysdeck-portal`:** `org.freedesktop.impl.portal.ScreenCast`, our window to choose, and the stream over PipeWire. `pipewire` crate (MIT), no `unsafe` of ours.
3. **Recording** with a shortcut: the same pictures, encoded by `ffmpeg`, run as a program.
4. **The bar** shows that the screen is being captured.

Later, each its own step: a window as source (needs the list of windows, for the session only), the `Screenshot` portal.
