# A practical guide to accurate conversions

This guide is for people building conversion tools, people reviewing converted projects, and AI assistants helping with either job. The aim is a project that feels natural to edit and produces the expected website, with clear explanations whenever something needs attention.

The supported direction is **S5 content in an RW project → a version-2 transfer package → an S6-compatible receiver**. Reverse conversion is outside the current implementation. Existing S5 projects can be read without an S5 update; optional source hints can improve identification and display names.

Use this guide for the workflow and reasoning. Use [API.md](API.md) for exact calls and ownership rules, [FORMAT.md](FORMAT.md) for the package contract, and [README.md](README.md) for building and linking. The receiver's own documentation determines which migration and rendering features it currently supports. Guidance here is not a claim that every receiver already implements it.

## Start with the three responsibilities

| Component | Its job |
| --- | --- |
| SDK | Read packaged files, discover content and resources, preserve archive bytes, record identities and aliases, validate a transfer, and communicate with the local receiver. |
| Receiver | Understand legacy objects, create native pages/partials/images/links, map supported settings, report losses, and open or save an independent native project. |
| Host application | Help the user select a stable source, keep the interface responsive, explain progress and warnings, and provide a sensible review/recovery workflow. |

The SDK reads an archive as data. It does not load the original application or instantiate its private archived classes. The receiver performs native object migration using its own supported class definitions.

There are also three different success checks:

1. **Extraction succeeded:** the source was read and a transfer package was produced.
2. **Import succeeded:** a compatible receiver migrated that package and created the requested native project.
3. **The result was verified:** the new project was reopened, previewed and exported, and its resources and behavior were checked.

A successful `convert` or `validate` establishes the first of these. An empty SDK warning list does not establish the other two. A receiver job reaching `complete` establishes its documented import/opening result; it does not prove every page looks or behaves correctly.

## A good first conversion

Begin with a saved, closed copy of the source project. The SDK checks whether individual files change while being read, but it does not take a transactionally consistent snapshot of an entire project that another application is still editing.

These commands assume the unpacked SDK directory is your current directory. Choose a new destination each time. The example endpoint port is a placeholder: use the receiving application's documented endpoint.

```sh
./bin/ftg inspect ./Source.rw8
./bin/ftg convert ./Source.rw8 ./Converted.transfer
./bin/ftg validate ./Converted.transfer
./bin/ftg send ./Converted.transfer http://127.0.0.1:12345/agent --no-open
```

`inspect` is a useful first look: it returns an inventory and manifest without writing a transfer. Check the page, partial, image and other resource counts, and read any warnings. A low count is something to investigate, not something to hide by updating an expected value.

`convert` writes a fresh package. It refuses an existing destination and refuses to write inside the original project. `validate` checks package structure, references, checksums and bounds. Keep the package until the receiver has finished and the resulting project has been verified independently.

`send --no-open` asks the receiver to create the native project without opening windows. Review the returned result and open that project's returned URL when ready. Opening that existing result avoids submitting the same import twice. Omitting `--no-open` requests normal opening as part of the import.

Before sending, confirm that the receiver accepts `project-transfer` version **2**. A reachable port is not a compatibility check. The library's C ABI version is **1**; that is a separate version number with a different purpose.

After import, save the new project to a permanent location, close it, and reopen it. Check that it still works without the transfer directory. The imported project should own its resource bytes and should not depend on a staging folder remaining on disk.

## Understand the inventory before changing anything

| Field or concept | What it means |
| --- | --- |
| Item `id` | The identity used by the receiving project and transfer bindings. |
| `sourceID` | The original identity, retained for matching and diagnosis. |
| Display `name` or `title` | Human-readable text. It is not a reliable identity. |
| `content.archive` | An archive record ID, not a filesystem path or a page ID. |
| `content.root` | The object-table index of that page/partial's root in its archive. |
| `content.scope` | The context in which packaged filename aliases should be resolved. |
| Resource `filename` | The stable staged basename. It is not a promise about the final website URL. |
| `bindings` | Relationships between original identities and imported identities/resources. |

Use the explicit content root instead of assuming a particular `$top` key. A large archive can contain many partial roots. Preserve that shared archive once; do not copy the entire archive into a separate file for every partial.

Generated IDs are deterministic for the same input identities/content. A newly created native project still needs a fresh project identity. Repeated conversion of the same source is not permission to merge into an unrelated open project.

## Match resources carefully

Most subtle conversion errors involve selecting the wrong resource or building a URL too early. A resource can be referenced through an original filename, a filename stem, a resource token, a resource URL, or a separate site-image identity.

A useful resolution sequence is:

1. Keep the original reference and the owning content scope.
2. Resolve a matching alias in that content's scope.
3. For a site-image reference, follow the applicable `bindings.siteImages` entry to its resource alias.
4. Resolve site-wide aliases where appropriate.
5. Use an unscoped fallback only if there is exactly one possible resource. Treat multiple candidates as ambiguous.
6. Give the receiver a stable native resource identity and let it resolve the eventual export URL.

Do not assume a matching basename is enough. Two pages can each contain a different `logo.png`. A global dictionary that keeps whichever filename was seen last can produce an apparently successful import with the wrong picture.

The SDK can reuse a resource when its bytes and original packaged name match, while retaining aliases from different scopes. Equal titles or filenames alone are insufficient. Different logical resources can also have identical bytes, so do not extend deduplication rules casually without testing references and edit behavior.

A friendly display name can be changed independently of the stable identity. Renaming an imported image later should not break every stack that refers to it.

### Extensionless files and actual image content

Some older projects store image bytes under an opaque filename with no extension. Inspect file signatures as well as names. A JPEG stored as an identifier should appear as an image, not as an unexplained generic download.

The SDK's image classification is an inventory aid, not a complete image-decoding or rendering test. The receiver must handle unsupported or damaged image data honestly. Preserve the original source bytes so an image can be recovered or reprocessed.

### Staged names and published names

The receiver's image exporter may normalize an extension or create a different rendition. For example, a staged `.jpeg` might publish as `.jpg`; vector or animated content may need special handling.

Use native resource identities, owned image URLs and supported symbolic-link mechanisms. Do not replace every source reference with a guessed `/images/filename` string. Check that each final exported URL points to the actual output, including on nested pages.

If animation, vector behavior, orientation, transparency or color appearance changes, compare the intended result and report the change. Byte equality is appropriate for preserved originals; it is not automatically appropriate for intentionally re-encoded renditions.

### Missing and external resources

Only files packaged inside the selected project are read. An old absolute path referring to another computer is not an instruction to read outside that package, even if a similarly named local file happens to exist.

Help the user package the resource in the source editor, choose a replacement in the receiving editor, or continue with a clearly identified placeholder. An unrelated image with a similar name is not a repair.

## Preserve shared partials as shared objects

A page archive may embed a copy of a partial that also exists in the project's shared data. The inventory's shared partial record and `bindings.partials` provide the authoritative identity. Page-embedded copies are fallback source data, not instructions to create additional independent partials.

For the receiver, the intended result is one imported partial per identity, with every reference pointing to it. Replace embedded legacy partial objects with native partial references before unrestricted native decoding could create duplicate objects.

Check these distinctions:

- Same partial ID used on several pages: one shared imported partial.
- Same title with different IDs: distinct partials.
- Nested partials: references still resolve through all levels.
- Shared styles or global-content partials: their effects still reach the pages using them.
- Cyclic or missing references: a bounded, actionable error or warning rather than endless traversal.

Judge a page together with its referenced partials. A page archive can have no unresolved image tokens of its own while a shared header or style partial still contains missing references.

## Keep page structure and navigation useful

Preserve page order, hierarchy, title, hidden/navigation state, output folder, filename and the home-page relationship. Short original IDs can be replaced with valid receiving IDs while `bindings.pages` preserves internal links.

Folder paths have meaning: a leading `/` is relative to the site's root; otherwise a folder is relative to its parent page. Changing one form into the other can accidentally create duplicated segments or move pages. Test nested pages, not only a home page at the root.

When an unsupported parent page is skipped, the reader attaches supported descendants to the nearest imported ancestor. Show the skipped parent in the conversion report so the user understands the changed hierarchy.

Preserve link attributes, titles, targets, query strings and fragments. An internal page link, an image URL, a resource download and an external website link need appropriate native representations. Avoid double `#` fragments, unwanted URL escaping, and accidental conversion of a genuine external link into a local path.

Look for references in custom properties, background settings, attributed text, HTML, CSS and shared content as well as obvious link/image controls. Editing a generated HTML string alone does not repair the underlying editable model.

## Retain authored settings without promising theme equivalence

The inventory retains supported site-wide custom-code strings and selected page metadata. The receiver must map those fields deliberately. If a supported field cannot be placed correctly, report it rather than silently dropping it.

Placement matters. A PHP prefix may need to precede the document output; moving it into the HTML head is not an equivalent conversion. Header/body additions, CSS and JavaScript also have different contexts. Preserve content through the correct native fields rather than wrapping it into an arbitrary extra stack.

Themes and add-on dependencies need separate attention. Copying page nodes does not recreate an unsupported theme, install missing add-ons, or prove that an old add-on behaves identically in a new application. Explain any substitute theme or missing dependency and retain useful editable content where possible.

Colors and fonts deserve more than a quick visual glance. A receiver handling color archives must support or safely convert their actual representations; a color is not always directly usable as RGB. Include grayscale, alpha, system and unusual color cases. Use a clear fallback/warning when conversion is impossible instead of allowing an exception or inventing a value.

## Optional source hints improve the experience

Older projects remain valid inputs without an index. When an index is present, verify its declared archive digests before trusting its roots, aliases or names. See [FORMAT.md](FORMAT.md) for the exact index contract.

Useful hints include explicit roots for otherwise empty pages, original image aliases, site-image bindings and friendly resource display names. A stale or unsupported index normally produces a warning and ordinary discovery continues. Unsafe paths or oversized data still need to respect the normal rejection rules; do not turn every failure into an unchecked fallback.

A checksum proves that the hint describes those bytes. It does not make an arbitrary archived class safe to instantiate. Native class validation remains the receiver's responsibility.

The index is conversion metadata. It must not become a website asset. Supporting optional hints is separate from changing an older project's ordinary rendering or publication behavior.

## Make the host application's workflow calm and clear

Keep blocking SDK calls on a worker thread. Progress callbacks run on that calling thread; copy their borrowed JSON before dispatching information elsewhere, and marshal UI updates to the main thread.

When the total is unknown, use an indeterminate progress bar and useful phase text. Resource discovery counts are not a percentage of the whole import. The current `send` callback reports sending/completion; it does not provide every receiver-side migration step or a download percentage.

A practical review screen answers four questions:

- What was brought across?
- What was skipped or changed?
- What needs a replacement or user decision?
- How can the user find that item in the new project?

Translate warning owners into useful names. An owner may be a scope ID or source resource token; join it to the manifest's page/partial scopes and resource aliases rather than showing only an opaque hash. The receiver can add more precise node-level information as it migrates objects.

For example: “The shared header's background image was not packaged. Choose a replacement image in the imported Header partial.” That gives the user a location and an action. “Archive decode failed” does not.

Keep extracted warnings and receiver migration warnings visible together, with their stages identified. Report imported/skipped counts honestly. Fewer imported objects is not automatically a successful repair.

## Handle waiting, retries and cleanup deliberately

The receiver accepts a job before it finishes creating the native project. Keep polling until its documented terminal state. A client timeout or closed progress window does not prove the import stopped.

The current SDK reports a still-running job using the `still_importing` error and includes the job identifier in its explanation. Preserve that explanation and use the documented `status` operation before resubmitting. Human-readable messages are not a substitute for a future structured job field; do not build a supposedly stable machine interface by assuming their wording can never change.

The current public SDK has no cancellation operation. Stop queueing further conversions if the user asks, but do not claim that an active call was cancelled merely because its UI was dismissed. Do not terminate a worker inside an FFI call or throw through its progress callback. Real cancellation needs a documented SDK/receiver contract.

Give each attempt its own staging destination. Clean up only directories the host created and only after active operations no longer need them. Keep a valid transfer for retry after a receiver failure. Once import succeeds, verify that the native project owns its bytes before removing the transfer.

Multiple calls keep independent SDK state, but that is not a recommendation to run many large projects concurrently. Bound concurrency and serialize work for the same source/destination when appropriate.

## Common problems and sensible next steps

| Observation | Useful next step |
| --- | --- |
| `source_changed` | Save and close the source editor, make a stable copy, and retry into a fresh destination. |
| `output_exists` | Use a new transfer folder. Do not delete an unrelated folder to force the operation through. |
| `missing_file` or `external_file` warning | Package the original resource or identify a replacement; retain the warning with its owner. |
| `no_pages` or unexpectedly few pages | Check the source inventory, supported content roots, skipped-page warnings and any verified index. |
| `invalid_reference`, `invalid_archive`, depth/size error | Preserve the original, identify the affected member, and investigate/recover the source data. Do not disable validation to make the test green. |
| `checksum_mismatch` | Recreate the transfer from a stable source; check whether a staging member changed. |
| `unsafe_path` | Investigate the referenced path or symlink. Do not widen file access to arbitrary original-machine paths. |
| `invalid_index` or `stale_index` warning | Review fallback results; regenerate the hint with its matching source archive when possible. |
| `connection_failed` | Check that a compatible local receiver is running at the explicitly supplied endpoint. |
| `receiver_rejected` or `receiver_failed` | Keep the transfer and show the receiver's explanation; check version support and migration diagnostics. |
| `still_importing` | Poll the existing job before retrying. Avoid duplicate native projects. |
| The project imports but images are wrong/missing | Trace source reference → scoped alias/binding → native resource ID → actual preview/export URL. |

## Verify the result in ways that catch real mistakes

Use small generated fixtures for the ordinary test suite, plus an explicitly enabled representative project for a realistic check. Private projects should not become repository fixtures by accident.

| Scenario | What to verify |
| --- | --- |
| Basic pages | Order, hierarchy, home page, hidden state, filenames and navigation targets. |
| Shared/nested partials | One object per identity; edits affect every intended use; global styles still apply. |
| Duplicate names | Different image bytes remain attached to the correct owners and references. |
| Extensionless images | Image identity/classification and preserved bytes, not just an added filename suffix. |
| Background/custom-property/attributed references | The editable values and final output both refer to the correct resource. |
| Nested output folders | Correct paths without doubled segments, including links back to the home page. |
| Formats and presentation | Transparency, orientation, vector/animated behavior, colors and fonts. |
| Generic files | Download links resolve and expected bytes actually reach the exported destination. |
| Authored code | Code appears in the intended location and preserves its supported behavior. |
| Save/reopen | Content survives a permanent save and the transfer can be removed without breaking the project. |
| Failure/retry | Existing projects remain intact; incomplete outputs do not masquerade as complete imports. |

An image tag in HTML is not enough. Resolve its local URL and verify the referenced file exists. Handle query strings, fragments and URL encoding correctly during that check. Inspect actual image content or visual output when the format matters. Leave intentional external links external; local regression tests should not require contacting production websites.

Likewise, a screenshot alone cannot prove that links are editable, partials remain shared or a project survives reopening. Combine model checks, byte/path checks and a small amount of real preview/export review. Use a real receiver for the final handoff check: a mock server proves client protocol behavior, not native migration.

In the source checkout, run the focused SDK suite with a compiler satisfying the repository's requirements:

```sh
cargo test --locked
```

Record what actually executed. An absent/skipped representative fixture is not a pass. Unexpected exceptions, crashes or sustained main-thread stalls need investigation even if the operation later finishes. Clean up temporary documents, servers, file handles and windows, and restore any preferences changed by integration tests.

## A short checklist for AI assistants

1. Read this guide, the API/format documents, the public header and applicable repository instructions before editing.
2. Inspect Git status and preserve unrelated work. Reproduce the narrow issue before changing shared migration behavior.
3. State whether a finding concerns extraction, package integrity, receiver migration, native editing or exported output. Keep those boundaries clear.
4. Trace one concrete failing reference or identity from source to final output. Compare expected and actual values; avoid vague “rendering issue” summaries.
5. Preserve unsupported content where safe and report it. Do not guess a replacement, silently drop a setting or lower a guard to claim success.
6. Add focused, portable regression fixtures for new behavior. Keep private projects, account credentials, machine paths and raw project reports out of commits.
7. Follow C ownership rules: copy borrowed callback data when needed, free each result exactly once, and never unwind across the ABI.
8. Keep public interfaces versioned. Changing a native representation is not permission to change the transfer contract silently.
9. Keep SDK distribution metadata neutral. Do not add personal/publisher identifiers, hardcoded local paths, signing identities, telemetry or unrequested CI. Retain required dependency notices.
10. Explain the user-visible result, checks actually run, remaining losses and any unverified receiver behavior in plain language.

The best conversion is both accurate and understandable: it preserves the user's work, leaves a useful native project, and makes the remaining decisions easy to find.
