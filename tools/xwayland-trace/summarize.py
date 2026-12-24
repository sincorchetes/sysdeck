#!/usr/bin/env python3
"""What xwayland-satellite and Xwayland touched, from the files of `tracer.sh`.

Only the standard library. Reads every `trace.<pid>` of the folder and says, apart:
  - the programs that were run,
  - what was written, made, removed or renamed (and what was opened to write),
  - the sockets that were connected to or bound,
  - what was read outside the store of Nix, and how many files of the store,
  - what was looked for and was not there (what a profile must not need).
The paths are made alike (`/proc/<pid>`, `/run/user/<uid>`) so a list is short. A path that is
relative to a descriptor (`openat(3, "x")`) cannot be told by this and is only counted.
"""
import collections
import os
import re
import sys

LINE = re.compile(r'^(?P<call>\w+)\((?P<args>.*)\)\s+=\s+(?P<ret>-?\d+|\?)(?P<rest>.*)$')
QUOTED = re.compile(r'"((?:[^"\\]|\\.)*)"')
SOCKET = re.compile(r'sun_path=(@?)"((?:[^"\\]|\\.)*)"')
WRITES = {"mkdir", "mkdirat", "unlink", "unlinkat", "rename", "renameat", "renameat2",
          "rmdir", "chmod", "fchmodat", "fchmodat2", "symlink", "symlinkat", "link", "linkat",
          "truncate", "chown", "fchownat", "lchown"}
OPENS = {"open", "openat", "openat2", "creat"}
WRITE_FLAGS = ("O_WRONLY", "O_RDWR", "O_CREAT", "O_TRUNC")
STORE = re.compile(r'^/nix/store/[0-9a-z]{32}-([^/]+)')


def alike(path: str) -> str:
    path = re.sub(r'^/proc/\d+', '/proc/<pid>', path)
    path = re.sub(r'^/run/user/\d+', '/run/user/<uid>', path)
    path = re.sub(r'^/home/[^/]+', '/home/<user>', path)
    return re.sub(r'(\.[A-Za-z0-9_-]{6,})$', '.<random>', path)


def sections(folder: str):
    ran, wrote, sockets = collections.Counter(), collections.Counter(), collections.Counter()
    read, missing = collections.Counter(), collections.Counter()
    store, relative = set(), 0
    for name in sorted(os.listdir(folder)):
        if not name.startswith("trace"):
            continue
        with open(os.path.join(folder, name), errors="replace") as file:
            for text in file:
                found = LINE.match(text.strip())
                if not found:
                    continue
                call, args, ret = found["call"], found["args"], found["ret"]
                failed = ret.startswith("-1")
                if call in ("connect", "bind"):
                    socket = SOCKET.search(args)
                    if socket and not failed:
                        sockets[f"{call} {'@' if socket[1] else ''}{alike(socket[2])}"] += 1
                    continue
                quoted = QUOTED.search(args)
                if not quoted:
                    continue
                path = quoted[1]
                if not path.startswith("/"):
                    relative += 1
                    continue
                if failed:
                    if not path.startswith("/nix/store"):
                        missing[alike(path)] += 1
                    continue
                if call == "execve":
                    ran[path] += 1
                elif call in WRITES or (call in OPENS and any(f in args for f in WRITE_FLAGS)):
                    wrote[f"{call} {alike(path)}"] += 1
                else:
                    in_store = STORE.match(path)
                    if in_store:
                        store.add(in_store[1])
                    else:
                        read[alike(path)] += 1
    return ran, wrote, sockets, read, missing, store, relative


def show(title: str, counter, limit: int = 400):
    print(f"\n== {title} ({len(counter)})")
    for path, count in sorted(counter.items())[:limit]:
        print(f"  {path}" + (f"  x{count}" if count > 1 else ""))


def main() -> int:
    if len(sys.argv) != 2 or not os.path.isdir(sys.argv[1]):
        print(__doc__)
        return 2
    ran, wrote, sockets, read, missing, store, relative = sections(sys.argv[1])
    show("programs run", ran)
    show("written, made, removed or renamed", wrote)
    show("sockets connected to or bound", sockets)
    show("read outside the store of Nix", read)
    print(f"\n== packages of the store that were read: {len(store)}")
    for name in sorted(store)[:60]:
        print(f"  {name}")
    show("looked for and not there (outside the store)", missing, 150)
    print(f"\n(relative to a descriptor, not told: {relative})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
