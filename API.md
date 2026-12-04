# C and JSON API

Fast Translation Grammar is distributed as `ftglib.a`, with header `ftg.h` and Clang module `FTG`. The command-line tool is `ftg`.

ABI version: 1. Transfer format version: 2. The existing `pc_*` C names are retained so the product rename does not break binary callers or alter the receiver contract.

```c
uint32_t pc_api_version(void);
uint32_t pc_transfer_version(void);
char *pc_call(const char *request_json, pc_progress_callback progress, void *context);
void pc_free(char *result_json);
```

Inputs are borrowed, NUL-terminated UTF-8. Results are owned by the library and released exactly once with `pc_free`; releasing null is allowed. Callback strings are borrowed for the callback duration. Do not throw or unwind across the C boundary. Calls are synchronous and belong on a worker thread. There is no shared mutable conversion state.

## Requests

```json
{"operation":"inspect","source":"./Input.package"}
{"operation":"convert","source":"./Input.package","destination":"./Output.transfer"}
{"operation":"validate","package":"./Output.transfer"}
{"operation":"send","package":"./Output.transfer","endpoint":"http://127.0.0.1:12345/agent","open":false,"timeout":300}
{"operation":"status","endpoint":"http://127.0.0.1:12345/agent","job":"JOB_ID"}
```

Unknown operations or fields are rejected. `inspect` returns inventory and a manifest without writing a package. `convert` returns a report and destination. `validate` verifies identities, content roots, hierarchy, member paths, member checksums and size limits. `send` validates first and then returns the completed receiver status. `open` defaults to true and `timeout` defaults to 300 seconds, bounded to 1–3600 seconds. A `still_importing` error includes the existing job identifier; use `status` before resubmitting.

Success envelope: `{"ok":true,"result":{...}}`.

Failure envelope: `{"ok":false,"error":{"code":"stable_code","message":"Actionable explanation"}}`.

Reports contain `pages`, `partials`, `resources`, `images`, `archives`, and structured `warnings` (`code`, `owner`, `detail`). Empty warning lists describe extraction only; final object migration and rendering warnings belong to the receiver.

Progress events contain `phase`, `completed` and nullable `total`. Phases include `reading`, `resources`, `pages`, `sending` and `complete`. A null total means the final count is not known yet. The host chooses its progress UI.

## Receiver transport

HTTP `POST /agent`, JSON body:

```json
{"command":"importProjectTransfer","arguments":{"transferURL":"file:///absolute/path/Output.transfer","open":false}}
```

The receiver returns `{"ok":true,"result":{"jobID":"...","state":"importing"}}` promptly, then accepts:

```json
{"command":"getProjectTransferStatus","arguments":{"jobID":"..."}}
```

Supported active states are `queued` and `importing`. `complete` is terminal success, with receiver-specific report and project URL. `failed` is terminal failure, with a string `error`. Requests return a boolean `ok` and an object `result` on success. Rejections may use a string error or `{ "message": "..." }`.

Responses use HTTP 200, UTF-8 JSON and one `Content-Length` header, with no transfer encoding, redirect or authentication handshake. The client accepts up to 8 MiB per response and uses bounded connection/read/write waits. Only numeric loopback endpoints are allowed. The receiver controls filesystem access and must independently validate the package.
