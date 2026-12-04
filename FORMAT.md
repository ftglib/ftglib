# Project transfer v2

A transfer is a directory containing `manifest.json`, `archives/*.plist` and `resources/*`. This format deliberately separates a language-neutral inventory from the receiving application's internal object migration.

```json
{
  "format":"project-transfer",
  "version":2,
  "site":{"title":"Example","url":"https://example.invalid/","homePageID":"page-id","customCode":{}},
  "pages":[{"id":"page-id","sourceID":"old-page-id","parentID":"","title":"Home","folder":"/","filename":"index.html","hidden":false,"content":{"encoding":"keyed-archive","archive":"archive-id","root":1,"scope":"scope-id"},"metadata":{}}],
  "partials":[],
  "resources":[],
  "archives":[{"id":"archive-id","path":"archives/content.plist","sha256":"hex-digest","bytes":123}],
  "bindings":{"pages":{"old-page-id":"page-id"},"partials":{},"siteImages":[]},
  "warnings":[]
}
```

The illustration omits valid digest values. Real IDs have 6–128 ASCII letters/digits/underscore/hyphen/period. Generated page/resource/scope/archive IDs are deterministic hashes independent of build machine and locale. Existing usable partial IDs are preserved. Item IDs are unique across pages, partials and resources.

## Content

An archive member is the unchanged NSKeyedArchiver property-list data from the source package. `content.root` is its object-table index; do not assume its original root-key name. `content.scope` binds file-name aliases to the owner that supplied them. A source archive is stored once even when many pages/partials refer to different roots in it.

Archive class labels and fields are source document data. They are not SDK class definitions or SDK provenance. The reader discovers page roots structurally through `children`, or through verified index hints; it discovers partial records by `uid`, `title` and `topNode`. The receiver must validate and migrate reachable objects before native decoding. Do not indiscriminately instantiate every archived class in the file.

The source graph may contain copies of partial objects. Manifest partials and `bindings.partials` are authoritative; the receiver must replace embedded copies with references to those imported partial IDs. Shared records are collected before page-embedded fallback records. Equal titles do not imply equal partials.

## Resources and bindings

Each resource has `id`, `name` (display name), `filename` (stable staged basename), `kind` (`image` or `file`), `path`, `sha256`, `bytes` and `aliases`.

```json
{"id":"resource-id","name":"Logo","filename":"resource-id.png","kind":"image","path":"resources/resource-id.png","sha256":"hex-digest","bytes":123,"aliases":[{"scope":"site","value":"original-resource-token"},{"scope":"scope-id","value":"original-image-filename"}]}
```

The `site` scope includes source file tokens, resource IDs and original resource URL aliases. Content scopes include exact packaged filenames and their stems. Resolve within a matching content scope first, then site aliases; use an unscoped fallback only when it is unambiguous. Repeated names with different bytes must not silently select the wrong image.

`bindings.siteImages` contains `{ "scope": "...", "imageID": "source-image-id", "resourceAlias": "source-resource-id-or-alias" }` entries. `bindings.pages` and `bindings.partials` map source identities to imported identities. The receiver performs native image/link/partial conversion and reports unresolved references with affected owners.

## Site and page metadata

`site.customCode` retains authored `globalHeader`, `globalBody`, `globalCSS`, `globalJavascript` and `globalPrefix` strings when present. Page metadata retains the source fields `BrowserTitle`, `MetaDescription`, `PagePrefix`, `Header`, `Body`, `CSS` and `Javascript` when available. The receiver must map supported code slots and report unsupported ones; extraction is not permission to silently discard them.

The inventory does not copy publication credentials, destinations or original-machine resource paths. Only packaged files are read. Absolute or parent-traversing member paths and escaping symlinks are rejected. An unsupported parent page is skipped and its supported descendants attach to the nearest imported ancestor. The home-page ID resolves to an imported page.

## Optional source index

The preferred form is UTF-8 JSON data under `Dictionary.conversionIndex` in a plugin-owned package member. A `conversion-index.json` file listed in that member's `Files` array is also accepted:

```json
{
  "format":"conversion-index",
  "version":1,
  "archiveDigests":{"content-key":"sha256-of-exact-archive-bytes"},
  "pageRootKeys":["page-root-key"],
  "resourceAliases":{"source-image-id":"packaged-filename"},
  "resourceDisplayNames":{"source-image-id":"Logo"},
  "siteImageBindings":{"source-image-id":"source-resource-id-or-url"}
}
```

All listed archive digests must match binary data values in the same member's `Dictionary`. Mismatching, missing or unsupported indexes produce warnings and fall back to ordinary discovery. The index is metadata and is not copied as a website resource. It is optional for existing documents.

## Bounds

Manifest: 8 MiB. Request JSON: 64 KiB. Individual member: 256 MiB. Staged archives plus resources: 1 GiB. Archive object table: 1,000,000 entries. Nested containers: 512 (checked before building the property-list tree). Property-list events: 8,000,000. Page hierarchy: 128 levels. Pages, partials, resources, archives or entries in a member list: 10,000 each. Extraction warnings are capped at 1,000. These limits are shared protocol bounds; receivers should enforce at least equivalent protections and may choose tighter limits.
