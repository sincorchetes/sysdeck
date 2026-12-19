# Fuzzing the decoders of the client of libvirtd

Everything that libvirtd sends is untrusted, and these six targets feed it hostile bytes. They are
not part of the workspace and nothing builds them unless somebody asks.

| Target | What it feeds |
| --- | --- |
| `packet` | a whole packet (`Packet::decode`) and a stream of them (`Packet::read`); what decodes encodes back to the same bytes |
| `xdr` | the reader of XDR, driven by the first bytes (words, booleans, opaques, strings, counts, optionals) |
| `typed_params` | the typed parameters of the bulk stats |
| `remote_error` | the error of the daemon |
| `replies` | every typed call of the client (list, lookup, XML, flags, stats, the actions, the console and the handshake) against a valid reply packet with a payload of the fuzzer's choosing; the answers are within their bounds |
| `console_stream` | the stream of a console, as raw bytes and as packets of the stream with any payload |

## Running

```sh
cd crates/sysdeck-libvirt-rpc
RUSTC_BOOTSTRAP=1 devenv shell -- cargo fuzz run replies --sanitizer none fuzz/corpus/replies fuzz/seeds/replies -- -max_total_time=60 -max_len=4096
```

- `RUSTC_BOOTSTRAP=1` is needed because `cargo fuzz` asks for nightly flags and the toolchain of the
  shell is a stable one.
- `--sanitizer none`: the Rust of the dev shell has no address-sanitizer runtime. The targets
  still catch panics, hangs, out-of-memory and the assertions that are in them (every size that
  comes out is within its bound); what an address sanitizer would add is not looked for.
- `seeds/` holds a few inputs that reach past the first checks; what the fuzzer finds on top of
  them it keeps in `corpus/`, which is not committed. A crash is written to `artifacts/`:
  turn it into a test of the crate before fixing it.
