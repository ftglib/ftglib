# Fast Translation Grammar

A Rust library and command-line utility for reading legacy project packages and producing versioned transfer packages. The library is distributed as `ftglib.a` and the command-line tool runs as `ftg`. The C interface can be called from C, C++, Objective-C or Swift. The static library has no application UI dependency.

**Start here:** [A practical guide to accurate conversions](CONVERSION_GUIDE.md), for application developers and AI assistants working on S5 → S6 conversions. It covers resource matching, shared partials, user-facing recovery, and verification beyond a successful import.

## SDK contents

- `lib/ftglib.a`: universal macOS static archive, arm64 and x86_64, minimum deployment target 14.0. This archive is unsigned.
- `include/ftg.h` and `module.modulemap`: public C interface.
- `bin/ftg`: universal command-line utility, signed ad hoc without a developer identity or timestamp.
- `examples/client.c`: minimal C client.
- `CONVERSION_GUIDE.md`: practical conversion workflow and accuracy guidance.
- `API.md` and `FORMAT.md`: interface and wire-format contracts.
- `THIRD_PARTY_NOTICES.txt`: required dependency license notices.

The static library is linked into the consuming application's executable. Its final application signing is the consuming application's responsibility. No signing account, certificate, entitlement or application identifier is supplied by this SDK.

Link `lib/ftglib.a` by its path as shown below; the archive intentionally has no `lib` filename prefix. The C function names remain `pc_*` for ABI compatibility, and the transfer format remains `project-transfer` version 2. The Clang module is `FTG`.

## Commands

```sh
./bin/ftg inspect ./Input.package
./bin/ftg convert ./Input.package ./Output.transfer
./bin/ftg validate ./Output.transfer
./bin/ftg send ./Output.transfer http://127.0.0.1:12345/agent --no-open
./bin/ftg status http://127.0.0.1:12345/agent JOB_ID
```

Commands return JSON and use a nonzero exit status on failure. Conversion never overwrites an existing destination, follows external source files or writes into the original project. Newly created output is removed if conversion fails. Images are classified using file signatures as well as filename extensions. Generic files and image bytes are preserved.

The endpoint must be supplied explicitly and must be numeric loopback HTTP. There is no default server, telemetry, updater or account integration. Sending waits for the receiver's job to complete; an accepted job is not reported as a completed import. Keep polling a timed-out job before submitting the same package again.

## Receiver compatibility

This SDK writes `project-transfer` version 2. A receiver must implement that version, including legacy object migration. Earlier version-1 experimental receivers cannot consume these packages. The SDK reads archive metadata as data and retains original content archives; it does not instantiate archived classes. A successful conversion or validation does not prove that a receiver can render every archived object.

Existing packages do not need a new export index. An optional verified conversion index can provide explicit roots, aliases and friendly resource names. Unsupported or stale indexes produce warnings and fall back to ordinary archive discovery.

## Native use

Call `pc_call` on a worker thread and release its returned UTF-8 JSON with `pc_free`. Optional progress callbacks run synchronously on the calling thread. State is local to each call. The header documents ownership and callback lifetime. Files selected through a sandboxed host's open/save panels must remain accessible for the call; the host manages any security-scoped access it needs.

Example link command:

```sh
clang -Iinclude examples/client.c lib/ftglib.a -framework Security -framework CoreFoundation -liconv -o client
./client '{"operation":"validate","package":"./Output.transfer"}'
```

## Build and verification

Build from the private source tree with the pinned Cargo lockfile and both macOS Rust targets installed. The tested compiler is Rust 1.100.1. `scripts/build.sh` builds the two architectures, remaps source/cache/toolchain paths, strips release symbols, and audits the SDK. `scripts/package.py` creates a ZIP with normalized timestamps and permissions. The build does not use a developer account or change any existing application's build settings.

Required dependency notices are retained. No source-code license or distribution terms for this library are assigned by this prototype; those terms are supplied separately by its distributor.

The SDK's own files omit author, organization, machine and locale metadata. That does not anonymize project content: converted archives and resource names retain the source document's data. Build-path remapping and artifact scans reduce accidental identifying metadata; they are not a claim of forensic untraceability.
