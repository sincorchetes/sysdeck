# Clipboard manager

**Decided 2026-12-18 with the user; nothing of the history is built yet.** What exists: `sysdeck-clipboard` keeps what a program copied until another program copies (`screenshots.md`), and puts a secret on the clipboard with the hint that histories honor (`keyring.md`, "The search box"). This is the history. Read `bar-indicators.md`, `keyring.md` ("Who may ask") and `compositor-protocols.md` (data control) first; the rules in `AGENTS.md` still apply.

## The decision about what is kept and who may see it

- **The history lives in memory only** (decided by the user). It is never written to a disk, a file, a swap file that we can avoid (no `mlock`, which is `unsafe` territory) or the journal, and it is gone when the session ends or the service stops. There is no setting that saves it.
- **It is isolated: nothing reads it unless the user uses it.** The service has one interface on the session bus, `org.sysdeck.Clipboard1`, and **every method that gives what was copied is for owners only**, told as the keyring tells them (`keyring.md`, "Who may ask": the file of the program is named like one of ours and belongs to root, and nobody else can write it or its folder). The owners are the three places where **the user acts**: the **menu of the bar** (`sysdeck-bar`), the **search box** (`sysdeck-clipboard-search`, a modal over the screen like the keyring's) and the **module of the panel** (`sysdeck` and `sysdeck-window`). A program that only speaks D-Bus gets `NotOwner` and nothing else.
- **What is open to every program:** nothing about the content. At most that the service is there. The count of entries is not told either.
- **What is not defended, written so that nobody believes more:** any program of the user can read the clipboard of Wayland **the moment something is copied** (that is how the clipboard is, and the compositor lets every program do it, `compositor-protocols.md`), and a program that drives the panel or the box with synthetic keys sees what they show. The history only stops being a second place to read it from.
- **Secrets are not kept:** what comes with the hint `x-kde-passwordManagerHint` (the keyring's search box, KeePassXC, Bitwarden...) is **never put in the history**, and the entry that was on the clipboard is not either if the hint comes with it.
- **The service is hardened as the keyring is:** no capability, only `AF_UNIX` and the Wayland socket, a filter of system calls, `RestrictSUIDSGID`, no core dump, not traceable, and **Landlock with no place to write at all** (it has no folder: there is nothing to save). It is the same recipe as `keyring.md`.

## What it keeps

- **Text and images** only. Everything else (files, rich text, what an application offers as its own type) is left out. Text is taken as `text/plain;charset=utf-8` (or `text/plain`), an image as `image/png` (else `image/jpeg`, read as it is).
- **Bounded before anything is allocated** (the data of a clipboard comes from outside): at most **1 MiB of text** and **16 MiB of an image** for one entry, **64 MiB** of all the history, and a reading that is slower than five seconds is dropped. A bigger entry is not kept and is not an error. A copy of the same content as the last one is not kept twice (it only moves to the top).
- **How many:** `entries` (kept) is **50** by default, from 10 to 200; **shown** in the menu is **10** by default and **never fewer than 10** (the user asked for at least ten), up to 30. When the history is over its limits the oldest go first.
- **Images are shown as `IMAGE`** with their size (`IMAGE 1920×1080`), never drawn in the menu. Text is cut at 48 characters with the line breaks and control characters turned into a space.
- **An entry can be put back on the clipboard** (it becomes the first), **deleted**, or all of them **cleared**. Putting an image back offers it with the type it came with.

## How it watches

`sysdeck-clipboardd` binds `ext-data-control` (else `wlr-data-control`) and follows the selection of the seat with no window, as `compositor-protocols.md` lets it. Each new selection is read with a pipe, bounded as above, on a thread of its own, so a program that does not answer cannot stop the service. The **primary selection** (the one of the middle click) is **not kept**: it changes with every selection of text and would flood the history.

## The configuration

`[clipboard]` in `config.toml`, read as the rest (`config.md`: a value that is not valid is dropped), and with rows in **Settings**:

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | The service runs and the icon is shown. Off, nothing is watched and nothing is loaded. |
| `entries` | `50` | How many are kept (10 to 200). |
| `shown` | `10` | How many the menu lists (10 to 30). |
| `images` | `true` | Whether images are kept. Off, they are not read at all. |
| `pause` | `false` | Not keeping while it is on (the menu has *Pause* too, for this session). |
| `text_limit_kib`, `image_limit_mib` | `1024`, `16` | The limits of one entry, up to 4096 KiB and 64 MiB. |

The module of the panel has the same rows and the list of the history (open it, choose, `Enter` copies, `d` deletes, `C` clears).

## The menu of the bar

A **right click** on the icon opens the menu (a left click opens the search box): the last `shown` entries, newest first, the first one marked; choosing one puts it on the clipboard and closes the menu. Below: *Pause* / *Resume*, *Clear the history* and *Settings…* (the module of the panel). The icon is a clipboard; muted while paused or empty, the color of the text otherwise.

## Steps

1. The service `sysdeck-clipboardd`: the history (pure: limits, order, dedupe, sensitive), the watcher of the selection, the interface of the bus with the owners, the hardening. Tests against a fake selection and a private bus.
2. The icon in the bar with its menu, and the glyph of the clipboard in the font.
3. The search box (`sysdeck-clipboard-search`).
4. `[clipboard]` and its rows in Settings, and the module of the panel.

## State

- **Built 2026-12-18, step 1: the service `sysdeck-clipboardd`.** The history (`history`: newest first, ids that stay, the same content moves to the top, limits of entries, of one text, of one image and of all together, images on or off, paused), what is kept of an offer (`choose`: a text before an image, **never what carries the hint of a secret**, at most 64 types of at most 100 characters; `capture`: a text must be UTF-8 and an image must start like its type), the bounded read (`read`: through a pipe, at most the limit and five seconds, so a program that does not answer or never stops cannot stop the service or fill its memory), the labels (`label`: a text cut at 48 characters with its breaks turned into spaces, an image as `IMAGE 1920×1080` when its PNG header says it, else `IMAGE`), and the watcher of the selection (`watch`: `wlr-data-control`, the primary selection is not kept, at most four reads at once). **The service** (`org.sysdeck.Clipboard1`: `List`, `Select`, `Delete`, `Clear`, `SetPaused`, `Paused`) is **for owners only on every method** (`sysdeck`, `sysdeck-window` and `sysdeck-bar`; the search box joins the list when it is built), at most 100 entries a call, and it notes who did what, never a content. It confines itself with Landlock to **no place to write at all** (`sysdeck-confine`, which the keyring shares), has no capability and a filter of system calls (`packaging/user/sysdeck-clipboardd.service.in`), and the session of `sysdeck-wm` starts it. The limits are the defaults until the configuration (step 4) sets them. **Tried against a private bus and with pipes; not tried against a compositor, nor on the virtual machine** (the watcher needs one). Nothing of the bar, the box or the module yet.
- **Mutation:** everything that can be tried without a compositor is caught. What is left needs one: `main`, the watcher (`watch`: `follow`, the events of the device and of the offers), `OnClipboard::put` and `keep_text`. They are for the virtual machine.
- **Built 2026-12-18, step 2: the icon in the bar.** `[bar_indicators] clipboard` (on by default, with its row in Settings), drawn after the keyring's. The icon is the **clipboard glyph** (new in the font, `U+F328`; 52 icons): the color of the text while the history keeps what is copied and muted while it is paused; **there is none when the service is not running**. It reads `Paused` from `sysdeck-clipboardd` and follows the coming and going of the service and the new signal **`Changed`**, which the service emits when the history is cleared, an entry is deleted or it is paused or resumed. **A new copy is not told on purpose**: a signal for it would say when the user copies to whoever listens. The contract (names, proxy) is in `sysdeck_core::clipboard`. **The menu, with the right click:** the last **10** entries, newest first (the number has a floor of ten in the code and the setting comes in step 4), each by its label (images as `IMAGE 1920×1080`), then *Pause* / *Resume* and *Clear the history* (not offered while it is empty), and *The history is empty* when it is. **An entry is pinned by its id**: the menu is built with the ids it saw and a choice asks the service for that id, never for a place in the list that may have changed (the id may be gone: then nothing is put back). The left click will open the search box (step 3); until it is built it opens the menu too. Tried against the real service on a private bus; not on a real screen.
- **Mutation:** what the menu and the indicator do on a bus is caught (`read_on`, `click_on`, `read_on` of the indicator, the signals). What is left opens the session bus by itself or needs a screen: `read` and `click` of the menu and the indicator, the arm of the menu in `menus.rs`, `press_indicator` and `follow`.
- **Built 2026-12-18, step 3: the search box `sysdeck-clipboard-search`.** A modal box over the screen of `sysdeck-wm`, on `sysdeck-overlay` like the keyring's (`keyring.md`, "The search box"), and the **left click** of the clipboard icon opens it (the right click keeps the menu). It asks `List` for at most 100 rows and shows their labels (images as `IMAGE 1920×1080`, never drawn; a label is cut at 200 characters and its control characters turned into spaces, since a reply is not trusted); the typed words (at most 64 characters) narrow the list when **every word is in the label**, whatever the case, and the order stays the history's, newest first. `Up` and `Down` choose, `Enter` calls `Select` with the **id** it saw and the process exits (the service holds what was put back, so there is no hold as the keyring's box has), `Escape` closes; there is no `Delete` key, the overlay does not give it. If the service is not running, or does not let the box in, the box says *The clipboard history is not running.* until `Escape`. `sysdeck-clipboard-search` is the fourth of the owners (`owners.rs`) and ships in the package of the keyring's window and box (`nix/keyring-prompt-package.nix`). Tried against the real service on a private bus with a fake `Put`; **not tried on a real screen**. **Mutation:** what is left needs a screen or the real session bus: `main`, `listen` and `serve`, the arm of `press_indicator` in the bar and `open_clipboard_search`, which start the box (they would start a real program).
