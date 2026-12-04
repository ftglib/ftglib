# Working with this library

Read [CONVERSION_GUIDE.md](CONVERSION_GUIDE.md) before using or modifying the conversion workflow. It explains responsibilities, identity/resource matching, recovery, and meaningful verification. [API.md](API.md), [FORMAT.md](FORMAT.md), and the public C header define the current contracts.

- Distinguish extraction, receiver migration, and preview/export verification. Do not claim later stages were verified by an earlier stage or a mock receiver.
- Preserve source documents and unrelated work. Use new output directories and keep shared identities, scoped aliases, and original bytes intact.
- Call blocking C operations on a worker thread, respect borrowed callback data, and release owned results exactly once. Do not unwind across the ABI.
- Keep ABI and transfer-format versions distinct. Do not silently change an existing public contract or claim unsupported cancellation/receiver behavior.
- Keep SDK distribution metadata neutral. Do not embed author/organization names, personal paths, locale settings, or developer signing identities. Preserve required dependency notices and keep private project data out of commits.
- Run focused checks appropriate to a behavior change. A skipped fixture or unexecuted scenario is not a passing check. Documentation-only changes need link/example/package checks rather than a full application test run.
- Follow the caller and receiver projects' own instructions when working there. Do not change their build/signing settings, permissions, or CI as a side effect of library integration.
