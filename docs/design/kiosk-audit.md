# Audit of the Wayland server under the kiosk (2026-12-29)

What `sysdeck-kiosk` stands on, read before anything is built on it (`kiosk.md`, "the audit of the
`unsafe` it stands on"). This first part covers the **pure-Rust server side**: `wayland-backend`
0.3.17, `wayland-server` 0.31.14, `wayland-scanner` 0.31.11 and `wayland-protocols` 0.32.13, the
versions of `crates/sysdeck-wm/Cargo.lock`. The fork's modules, the bindings (`drm`, `gbm`, `input`,
`libseat`, `xkbcommon`, `calloop`) and the dependencies below them are **not** read yet: see "Not
covered".

**Status: written by the assistant, not reviewed by anyone else.** The rule of `kiosk.md` is that
the reviewer is not the author, and `cage` is not let go before that review. Nothing here is a
sign-off.

## Method

- The sources are the ones in the cargo registry for the locked versions. `unsafe` was counted with
  `grep -w`, and every site in the part that compiles was read with its context.
- What a client can send was followed from the socket to the generated code: `rs/socket.rs`,
  `rs/wire.rs`, `rs/map.rs`, `rs/server_impl/{client,registry}.rs`, the generated parser.
- A claim of "a client can do this" was **run**, not only read: two probes (a server and a client
  in one process, over a socket pair) outside the repository. What was only read says so.

## What compiles in the kiosk

`wayland-backend` has two implementations. `rs/` is Rust. `sys/` sits on the C `libwayland` and is
compiled only with the features `server_system` or `client_system` (`lib.rs`, `sys/mod.rs`).

**The kiosk must not enable `server_system`, `client_system`, `dlopen` or `log`.** `log` also makes
`build.rs` compile two C shims. `wayland-server` has no `log` feature of its own and `system` there
turns on `server_system`, so it is left off too. The list is checked with `cargo tree -e features`
when the crate exists.

| Crate | `unsafe` | Where | In the kiosk |
| --- | --- | --- | --- |
| `wayland-backend` | 212 | 200 in `sys/` (C); 10 in `rs/` (3 BSD only, 2 in tests); 2 in `lib.rs` (`log` only) | `rs/` only |
| `wayland-server` | 2 | `global.rs`: `unsafe impl Send/Sync` | yes |
| `wayland-scanner` | 3 | in the code it **generates**, see below | yes |
| `wayland-protocols` | 0 | generated at build time | yes |
| `wayland-sys` | 37 | `common.rs` (always), `client`, `server`, `egl`, `cursor` (features) | `common.rs` only |
| `smallvec` | 83 | `lib.rs`, `union` feature on | yes, **not read** |
| `scoped-tls`, `dlib` | 2, 15 | `sys` path only | no |

## The `unsafe` that compiles, site by site

All sound as written. Nothing here is a finding.

1. **`rs/wire.rs:126`**, `BorrowedFd::borrow_raw(fd)` and then `try_clone_to_owned`: the descriptor of
   an outgoing message is a `RawFd` that the caller must keep open during the call. The generated
   code takes a `BorrowedFd<'a>` (`common.rs:206`), so the typed API has it alive for the call. A caller of the
   raw `Message` API that passes a closed descriptor gets `EBADF`, or a descriptor that was reused: a
   wrong file sent to the client. **The kiosk never builds a raw message.**
2. **`rs/socket.rs:56`**, `&[OwnedFd]` as `&[BorrowedFd]`: same layout (`repr(transparent)` over the
   raw descriptor), the lifetime stays the one of the slice.
3. **`rs/server_impl/common_poll.rs:66`** and **`rs/client_impl/mod.rs:204,229`**, `borrow_raw` to
   give out the poll descriptor with the lifetime of `&self` and not of the lock guard. The
   descriptor lives as long as the state, which is not replaced. The client ones are compiled in
   but the kiosk does not call them.
4. **`kevent` (3 sites)**: BSD and macOS only (`cfg`), not compiled on Linux.
5. **`lib.rs:111,119`**: `CStr::from_ptr` of two `extern "C"` log hooks, only with `log` (off).
6. **`wayland-server/src/global.rs:15`**: `unsafe impl Send/Sync` for `GlobalData<I, U, D>`. The type
   holds only `U` (bounded `Send + Sync`) and a `PhantomData` of `I` and `D`: the marker is why the
   impl is needed and it owns nothing.
7. **Generated code** (`wayland-scanner`): for every interface, `static` tables of raw pointers to
   other statics, `unsafe impl Sync for SyncWrapper`, and `unsafe { &x_interface }` (a `static`
   that is not `mut`, so the block is not needed). They are emitted always, `with_c = true`, also
   when no C library is used. Data only, no call.
8. **`wayland-sys/src/common.rs:33,34`**, `unsafe impl Send/Sync for wl_interface`: the C struct of
   the tables above, which hold pointers to immutable statics. `wayland-backend` depends on this
   module even with no feature on; the rest of `wayland-sys` is not compiled.

So in the pure path **no `unsafe` runs on anything a client controls**. What is left is what safe
code does with it, and there the audit found two problems.

## Findings

| # | What | Severity for the kiosk | Verified |
| --- | --- | --- | --- |
| F1 | A string of length 0 where null is not allowed panics the server | medium: any client ends the compositor | run, two ways |
| F2 | The descriptors a client attaches are held with no limit | low: the client is the greeter | run |
| F3 | No limit on the objects of a client | low | read |
| F4 | The compositor survives a panic only by luck of the mutex | note | read |
| F5 | `next_multiple_of` overflows on 32 bits | none on 64 bits | read |
| F6 | `done` sent on an object in the request that made it panics the library | **medium if our handler does it; fixed in the kiosk** | run (found by a test) |

### F1. A null string panics the server

The parser turns a string of length 0 into `Argument::Str(None)` (`rs/wire.rs:210`) whatever the
protocol says. The backend never compares that with `AllowNull::No`, for strings (it does for
objects, `client.rs:639`). Two places then assume `Some`:

- **`client.rs:555`**, `wl_registry.bind`: the pattern `[Uint, Str(Some(..)), Uint, NewId]` does not
  match and the arm is `unreachable!()`.
- **Every generated parser**: for a string that is not nullable, `wayland-scanner`
  (`common.rs:390`) writes `.as_ref().unwrap()`. That reaches `wl_data_source.offer`,
  `xdg_toplevel.set_title`, `set_app_id` and any other.

Run on 0.3.17, a socket pair and no hardware:

- 24 bytes: `wl_display.get_registry(2)`, then `wl_registry(2).bind(1, "", 1, 3)` with the string
  length at 0: `panicked at client.rs:555:21: internal error: entered unreachable code`.
- `wl_data_device_manager` bound, a data source made, `wl_data_source.offer` with length 0:
  `panicked at wayland-server/src/lib.rs:123:5: called Option::unwrap() on a None value`.

A real client sends length 1 (the NUL) for an empty string, so only a hostile or broken client
does this. The upstream `master` of `wayland-rs` (checked 2026-12-29) still has the same pattern
(`unreachable!()` at `client.rs:534` and the `Str(Some(..))` match at 496); it was not run there.
0.3.17 is the last release (2026-08-14).

**Fix, tried.** Two edits in `server_impl/client.rs`: the arm of `wl_registry.bind` posts a display
error and returns `None`, and `process_request` refuses `Str(None)` where the signature is not
`Str(AllowNull::Yes)`. With them both probes end with the client disconnected by a protocol error and the
server running (`dispatched 0`). It covers the generated parsers too, as the check comes before them.

```diff
-                    unreachable!()
+                    self.post_display_error(
+                        DisplayError::InvalidMethod,
+                        CString::new("Invalid null string in wl_registry.bind.").unwrap(),
+                    );
+                    None
 ...
-                Argument::Str(s) => Argument::Str(s),
+                Argument::Str(s) => {
+                    if s.is_none()
+                        && !matches!(message_desc.signature[i], ArgumentType::Str(AllowNull::Yes))
+                    {
+                        self.post_display_error(DisplayError::InvalidMethod, /* "Invalid null
+                            string in request {}.{}." */);
+                        return None;
+                    }
+                    Argument::Str(s)
+                }
```

**Done 2026-12-30** (finding S-08 of the audit of that day): `vendor/wayland-backend`, wired in the
main workspace and in the kiosk's, with `src/tests/nulls.rs` of `sysdeck-kiosk-wayland` sending both
probes; it fails without the patch. What was planned:

**For the kiosk**, until upstream has it: a `[patch.crates-io]` to a copy of 0.3.17 with this diff,
recorded in `Cargo.toml` with the reason, and a test of the kiosk that sends both messages and
expects a protocol error, so that dropping the patch without the fix upstream fails the build.
The patch is code of a third party: the user decides whether to send it upstream (an issue and a
pull request on `Smithay/wayland-rs` are outward-facing and were not made).

### F2. Descriptors with no limit

`rs/socket.rs`: what arrives with `SCM_RIGHTS` is appended to `in_fds` (a `VecDeque`) and only a
message with an `Fd` argument takes any out. Nothing else bounds it. Run: a valid `wl_display.sync`
(12 bytes) with 28 descriptors attached, sixty times, left **1688 open in the server** (28 for each
message, from 8), and **6 after the client closed**. Past `RLIMIT_NOFILE` the server cannot
accept, open the card or take an input device: the screen stays up but nothing works until the
client goes. That `libwayland` caps the queue was not checked here.

The only client is the greeter, in its own domain and as an unprivileged user, so this is a way to
stop the login screen working, not a way into the machine. Cheap to close from our side, the
kiosk owns the socket: count `/proc/self/fd` after each dispatch and disconnect the client over a
fixed margin, `LimitNOFILE=` in the unit as the backstop, and `MemoryMax=` for F3.

### F3. Objects with no limit

New ids must be the next free one (`map.rs:144`), so a client cannot ask for a huge table at
once, but nothing limits how many objects it makes (`wl_display.get_registry` is 12 bytes for a
registry of about 100, and each one is also kept in `known_registries`, `Registry::new_registry`).
Growth is paid for by the client in requests, and the buffers are bounded: the **incoming buffer is
4 KiB and never grows** (`DEFAULT_MAX_BUFFER_SIZE`), so a message bigger than that ends the client
even though the 16-bit length allows 64 KiB, and the **outgoing buffer is 4 KiB** too: a write that
does not fit after a flush kills the client (`client.rs:210,229`), which is what a client that does
not read gets. Read, not run. Memory is bounded by the unit's `MemoryMax=`, not by the library.
Server-made objects are placed with a linear scan of the map (`map.rs:126`), quadratic for a client
that holds very many; the kiosk makes few.

### F4, F5. Notes

- A panic while the state mutex is held poisons it and every later `lock().unwrap()` panics
  (`handle.rs`). In the kiosk a panic must end the process (`panic = "abort"`), and `sysdeck-entryd`
  restarts it, which is what it does when the client ends anyway.
- `next_multiple_of` (`wire.rs:243`) adds with no check: with a 32-bit `usize`, a length near 2³²
  wraps and the slice that follows panics. The kiosk is 64-bit only.

### F6. A destructor event on the object that the request made

Found 2026-12-29 by a test of the server of the kiosk (`sysdeck-kiosk-wayland`), not by reading: a client that sent 100 `wl_surface.frame` requests at once made the server panic, in `wayland-backend` 0.3.17, `rs/server_impl/common_poll.rs:284`:

```
.with(child_id.id, |obj| obj.data.user_data = child_data).unwrap();
```

After a request that makes an object (`new_id`), the backend looks the object up to give it its user data. `wl_callback.done` is a destructor event: sending it ends the object. A handler that answers a callback **in the request that made it** (the first version of the kiosk did, for the frames over its limit) leaves the object gone when the request returns, and the `unwrap` panics. The mutex is poisoned (F4) and the compositor is down: **a client that makes the handler take that branch ends the compositor**.

It is a rule for the handlers more than a defect of the library (the library cannot tell that a handler ended the object): **no event that ends an object is sent on an object in the request that made it.** The kiosk answers a frame at the next `commit`, never in `frame`, and a client that has more than 64 frames waiting is ended with a protocol error. `sysdeck-kiosk-wayland` has a test (`as_many_frames_as_may_wait_are_answered_at_the_commit_and_one_more_ends_the_client`) that sends 65 and that panicked before.

Not yet checked: the same pattern in the other requests that make an object (`get_xdg_surface`, `get_toplevel`, `create_pool`, `create_buffer`, `get_keyboard`, `create_region`, `create_positioner`): none of them sends an event on the new object, which is read and has a test that creates each, but the rule stays here so that a handler that is added does not break it. The same is true of `sysdeck-wm`, which answers frames through Smithay: not read.

## Checked and fine

- The length of a message is 16 bits and at least 8, and is checked against the bytes present
  before anything is read (`wire.rs:167-180`); the arguments follow the signature of the
  interface, not what the client says; strings must end in one NUL and have none inside
  (`CStr::from_bytes_with_nul`); an unknown object or opcode is a protocol error, not a panic.
- Descriptors in a message are counted against the queue before they are taken (`MissingFD`).
- `wl_registry.bind` refuses name 0, version 0, a wrong interface name, a version above the
  global's, and a global that `can_view` hides from that client (`Registry::check_bind`): the closed
  list of globals of `kiosk.md` is enforced there, per client.
- New ids are checked for being the next one, a request older than the object's version is a
  protocol error, and an object argument of the wrong interface is one too.
- The other `unwrap`/`expect`/`panic!` of `wayland-server` and the backend are reached by the
  compositor's own mistakes (a `bind` that does not initialize the object, a version above the
  interface's, an event with objects of another client), not by a client.

## The seat: `libseat` 0.2.4 and `libseat-sys` 0.2.0 (read whole, 2026-12-29)

All of it: `lib.rs` (221 lines), `ffi_seat_listener.rs` (35), `log.rs` (27), the bindings (69 lines, declarations only) and the `build.rs` of `libseat-sys` (it only asks `pkg-config` for the library). `custom_logger`, the one feature with a C shim, is off (`default-features = false`): the kiosk does not take the log of libseat through the crate. License MIT, as are `errno` and `log` that it needs.

Each `unsafe`, and who can break it:

| Where | What it needs | Who can break it |
| --- | --- | --- |
| `Seat::open` → `libseat_open_seat(&FFI_SEAT_LISTENER, userdata)` | `userdata` points at a `Box<SeatListener>` that lives as long as the seat | nobody: the box is a field of `Seat`, freed after `Drop` closes the seat |
| `Drop for Seat` → `libseat_close_seat` | the pointer is the one that `open` returned, once | nobody: `Seat` is not `Clone`, `SeatRef` is `!Send` and has no `Drop` |
| `disable`, `close_device`, `switch_session`, `dispatch` | a live seat | nobody (the pointer is `NonNull` and the seat is not closed while `&mut` is held) |
| `open_device` → `libseat_open_device(seat, path, &mut fd)` and `assume_init` | `fd` is written when the id is not `-1`, and `assume_init` is only done then | nobody: checked |
| `get_fd` → `BorrowedFd::borrow_raw` | the descriptor is good for the borrow | the seat, if it closes it: the borrow is tied to `&mut self`, which the library does not let go while it uses it |
| `ffi_seat_listener::enable_seat`, `disable_seat` → `&mut *data`, `NonNull::new_unchecked(seat)` | `data` is the box above and `seat` is not null | libseat, which passes the pointers it was given; the callback runs inside `dispatch` and the closure of the kiosk does not panic (a panic out of an `extern "C"` function aborts) |
| `Device::as_fd` → `BorrowedFd::borrow_raw(self.fd)` | the descriptor of a device is open | **the program: see S1** |
| `log::set_log_level` | none | not used |

**S1 (low, fixed in the kiosk): a `Device` is not tied to the seat that opened it.** `as_fd` makes a `BorrowedFd` of a number, with no link to the seat, so a `Device` that outlives its seat (or one that is closed) names a descriptor that is closed, or another file that took the same number: an `ioctl` on the card could land on something else. The kiosk does not use that descriptor: it takes a `dup` of it at once (`Session::open_device`), which is the same open file (so the same state of the card, its master included) and is its own until it is dropped. A test drops the seat and reads the descriptor after.

**S2 (note, avoided): panics in the safe API.** `open_device` does `to_str().unwrap()` and `CString::new(..).unwrap()` on the path, and `name()` does `to_str().unwrap()` on what libseat says. The kiosk checks the path before it calls (`checked`: text, no zero, absolute, in `/dev` and with something in it, no `..`) and does not call `name()`.

What is not read: `libseat` itself (C, 0.9.3), which is what talks to logind or seatd and is confined with the process; and `errno`, `log` and `pkg-config`, which are small.

## The keys: `input` 0.9.1 and `input-sys` 1.19.0 (read 2026-12-29)

Read: `lib.rs`, `context.rs`, the macros of `event.rs`, `event/keyboard.rs`, `event/device.rs`, and a count of the `unsafe` and the panics of `device.rs` and `seat.rs`. The crate has about 170 `unsafe` sites in three shapes: getters made by the macro `ffi_func!` (a C call on a pointer the wrapper owns), the `from_raw` and ref/unref pairs of the wrappers (`Device`, `Seat`, `Event`), and the trampolines of the context. Features: the kiosk turns `udev` and `log` off, so the crate never touches `libudev` and the devices are added by path.

| id | what | verdict |
| --- | --- | --- |
| I1 | `Event::into_event`, `into_keyboard_event` and `into_device_event` make a second owner of the same event pointer and then drop `self`, which calls `libinput_event_destroy`: a use after free or a double free **in the safe API** | **avoided**: the kiosk never calls them; it reads `Event::Keyboard(KeyboardEvent::Key)` by reference and the event dies once, at the end of the loop |
| I2 | the trampoline `open_restricted` builds a `&mut I` from `Rc::as_ptr(..) as *mut`, which aliases the `Rc` the context keeps; the box of the interface is leaked once per context; `close_restricted` takes the descriptor back with `OwnedFd::from_raw_fd`, which is the right ownership | **note**: the interface is ours (`Opener`) and is only used from the one thread that dispatches, with `try_borrow_mut` so a re-entry is an error and not a second `&mut`; one context lives as long as the process |
| I3 | panics in the safe API: `path_add_device` on a zero byte in the path, `key_state()` on an invalid state, `Event::from_raw`, `dispatch` on a positive return, `name` and `sysname` on text that is not UTF-8, and the getters of the configuration | **avoided**: the path goes through `session::checked` first, and the kiosk calls none of the others; unknown events are skipped by the iterator (`try_from_raw`), which is safe |

The devices come from the seat, not from `open`: `Opener::open_restricted` asks `Session::open_device`, so the kiosk needs no group `input` and loses them when the seat is disabled. The errors it hands back to libinput are `EBUSY` (the seat is borrowed) and `EIO`. `Libinput` is `AsFd` and the descriptor is polled together with the seat's.

Not read: `libinput` itself (C, 1.31.3 in the shell), which parses what the kernel gives and is confined with the process; and the rest of `input`'s configuration getters, which the kiosk does not call.


## Found writing the loop (2026-12-29)

- **S3. The copy of S1 crossed the `exec`.** The `dup` that fixed S1 was a plain `dup`, which does not set `CLOEXEC`: a client started by the kiosk would have inherited the card and every device of input. Fixed with `F_DUPFD_CLOEXEC` (a test checks the flag), and as defence in depth the kiosk reads `/proc/self/fdinfo` before it starts the client and refuses to start it if any descriptor but the console's would cross the `exec` (`child::leaks`). The descriptors of libseat's own and of libinput's are covered by the same check, which is how the C libraries are confined without reading them.
- **F2, mitigated.** The kiosk counts `/proc/self/fd` after each dispatch and ends over 256 (`fds::MOST`).
- **F4, mitigated.** `panic = "abort"` in the release profile.
- **F2 and F3, in the unit** (`nix/login-module.nix`, with the kiosk): `LimitNOFILE=1024`, `MemoryMax=1G`, `TasksMax=64`, checked in the virtual machine. The units of the other distributions have them when they start the kiosk.

## Review of the loop by its author (2026-12-29)

A cold read of `serve` (with `open` and `screens`), `child`, `wall`, `scale`, `plug` and `comeback`, after they were built and before a second reviewer or a real machine. It is not the independent review that the gate asks for: the reviewer is the author. Method: each function for what it holds, what it can leave held when it fails halfway, what happens if the seat or a screen changes in the middle of it, and every arithmetic and index.

**Found and fixed in this change**

- **K1. A key that was down when the console went stayed down for the client.** `Ctrl+Alt+F2` is typed with two modifiers that the kiosk forwards; the console goes; the release of those keys goes to the console that has the keyboard now, and the kiosk, with libinput suspended, never sees it. On return, the keyboard state that the server keeps still had `Control` and `Alt` down, so every key typed in the password field would have been `Ctrl+Alt+letter`; and `Chords` of the kiosk still counted both as held, so a lone `F1` would have been taken for a console. The virtual machine did not see it: it reads the screen after the return but does not type. Fixed: when the console goes the keyboard **leaves** the window (`wl_keyboard.leave`, after which a client lets go of what it holds and stops repeating), the state of `xkbcommon` is made again, `Chords` is cleared, and nothing of the keys reaches the window until the keyboard **enters** again on the return. Tests in the server (`tests/blur.rs`): a modifier that was down is not down after (a second press of `Control` is told as a change of modifiers only if the state forgot the first), leaving twice or entering without leaving says nothing more, keys while it is away are not heard. **It was fixed in the server only** (finding S-01 of the audit of 2026-12-30): `enter` went without the `modifiers` event that the protocol asks after it, and a client changes its modifiers only on that event, so the greeter still had Ctrl and Alt down. Now `enter` is followed at once by `modifiers` of the fresh state (nothing held), the tests check it, and `sysdeck-softwindow` also forgets its modifiers on `leave`.
- **K2. A picture that could not be shown ended the login screen.** The presenter returned its error to the server, which ends with a failure, and the kiosk ends: the user loses what they were typing. It can happen on a real machine in the second between a monitor being unplugged and the next tick (a page flip on a connector that is gone, or the timeout of the flip), or on the first frame after a resume. Now `Shared` says it and sets a flag (`lost`), and the loop **lets the card go and opens it again** as if the console had gone and come back, waiting for it as long as the limit of `comeback.rs` says (ten seconds from the first failure), and only then ends. The same for a connector that cannot be read and for a wall that cannot be made, which before were fatal or were left for ever with no screen.
- **K3. A card that opens and loses its first picture, over and over, would have been waited for for ever.** The wait ended when the card opened, so each cycle of K2 started a new ten seconds. It now ends at the first turn of the loop with the card ours and no picture lost.
- **K4. Smaller.** An `Enabled` of the seat when the console was already ours reopened the card, which logind refuses and which would have let go of a good screen: it is now nothing. The retry of the wait went before what the seat had said in the same turn, so a console that went again was tried for a card; it now goes after. A mode with no pixels would have been the smallest and so the size of the picture: it is left out.

**Read and found fine** (the reason is what makes it worth writing)

- **`child.rs`**: `leaks()` is called before `spawn` makes the socket pair, so the end that is kept across the `exec` is not among what it looks at, and nothing else is opened between the two (one thread). The child is killed with `SIGKILL`; what it started in its terminal gets a hangup when the master descriptor closes with the process. `stdin` is closed, `stdout` and `stderr` are the journal's. `WAYLAND_DISPLAY` is removed so that a client cannot find another socket. Nothing is read from the child except its status.
- **`wall.rs` and `scale.rs`**: no index or product that is not checked; `span` is in 64 bits and cut to the size of the screen; the buffer of a scaled screen is `height * stride` of a mode (at most 65,535 on a side, as the card says it), made once and kept. Scaling is only up (the picture is the smallest screen), so a pixel of the picture is never skipped. A screen that fails in the middle of a frame leaves the ones after it with the old picture for that frame, and the failure is K2, which makes all of them again. The picture of a different aspect ratio is stretched, as written.
- **`plug.rs` and `comeback.rs`**: pure, and their edge cases (the order of the outputs, none, a clock that goes back, no limit) have tests.
- **Order of let go** in `Machine`: the client first, then the server, the keys, the screens (which destroy their framebuffers with their own descriptor of the card) and the card, the seat last; the records of the seat are handed back before the card is opened again, and a failed try hands them back too.

**Noted and not changed**

- The loop looks at the connectors once a second and at the descriptors after each dispatch. A plug is seen within a second; a connector with no hotplug line is seen when the kernel polls it. A uevent over netlink would make it instant at the price of a socket and a parser of what the kernel sends.
- Every output is made again when one comes or goes: the screens flicker once.
- A full repaint of a 5K screen scaled by the nearest pixel is tens of milliseconds, on the first picture and after a plug, not per frame.
- `serve.rs` is not mutated and its retry has never run on a card that fails: K2 and K3 are the paths that no test of this crate reaches. The virtual machine does not make the card fail, and what could (unbinding the driver) is not something to do in a test of the login. They are for the first try on a machine and for the second reviewer.

## Not covered

Read first, in this order, before `cage` goes: `smallvec` (83 `unsafe`, a `union` feature), the parts
of `rustix` the server reaches (`poll`, `sendmsg`, `recvmsg`, `getsockopt` for the credentials,
about 1,670 `unsafe` in the crate), `wayland-backend` `handle.rs`, `common_poll.rs` and the rest of
`client.rs` (skimmed for panics, not read through), the rest of `wayland-server`
(`dispatch.rs`, `display.rs`) and the protocol crates' XML, then the fork's modules and the
bindings of `kiosk.md`. The build-time chain (`wayland-scanner`, `quick-xml`, `proc-macro2`,
`quote`, `cc`) runs with our permissions while compiling, not in the program, and is a matter for
the supply chain. The C libraries are not read.

The probes were run from `sysdeck-own-tmp/audit-poc` and are not in the repository; the messages
above are all there is to them (a `UnixStream` pair, `Display::insert_client`, the bytes written by
hand), and the kiosk's own test is where they belong.

## The keymap is made from the files of the system (2026-12-30, audit A-40)

The kiosk made its keymap with a context of xkbcommon with no flags, and the places it looks in by default begin with `$XDG_CONFIG_HOME/xkb`, `$HOME/.config/xkb` and `$HOME/.xkb`; the home of the kiosk is the folder of the greeter, which the user of the greeter writes, so rules or symbols put there were read by the parser of the library, which is C, in the process that holds the card and the keyboards. The context now has no default places and is given those of the defaults that are in neither home (`keymap.rs`): the files of the system, wherever the library was built to find them, the store of NixOS included. The names of the environment (`XKB_DEFAULT_LAYOUT` and the others, which the module of NixOS sets) are still read: they are names, not places.

## The limits in the unit of `install.sh` (2026-12-30, audit A-41)

F2 and F3 were said to be held by the unit (`LimitNOFILE=1024`, `MemoryMax=1G`, `TasksMax=64`), and the units of the other distributions to have them when they start the kiosk; but `install.sh` with `COMPOSITOR=kiosk`, the way the kiosk was tried on AlmaLinux 10.3, put the template unit with none of them, and only `nix/login-module.nix` set them. `install.sh` now puts `packaging/login/units/sysdeck-greeter-kiosk.conf` in place as the drop-in `20-kiosk.conf` when the compositor is the kiosk, and takes it away when it is not and when it uninstalls.

## The window and the kiosk with no policy of SELinux or AppArmor (2026-12-30, audits A-39 and A-42)

What held the window apart from the kiosk was `FD_CLOEXEC` and the two domains of `sysdeck_kiosk.te`; with no SELinux (NixOS, Debian or Arch with `install.sh`) the window and the greeter it starts run as the same user as the kiosk, in the same unit, with nothing else between them. **Now:** the kiosk is not dumpable from its start (`PR_SET_DUMPABLE`), so a process of the same user can neither trace it nor read its memory through `/proc`: only root can. And the window leaves the terminal it was started on (`setsid`), so `tty1` is not its terminal of control and `/dev/tty` does not reach the console. **Still the same:** they are one user and one cgroup, and the unit gives the devices to both (a `DevicePolicy` holds a unit, not one of its processes); a user of their own for the window would need the kiosk to change users, which it cannot. Kept, written down.
