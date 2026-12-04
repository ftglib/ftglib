use crate::archive::{checked_plist, reference, Archive, MAX_MEMBER};
use crate::error::{Error, Result};
use crate::model::*;
use plist::{Dictionary, Value};
use serde_json::Value as Json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

const MAX_ITEMS: usize = 10_000;
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;
const MAX_PAGE_DEPTH: usize = 128;

pub fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn identifier(prefix: &str, value: &str) -> String {
    format!("{prefix}-{}", digest(value.as_bytes()))
}

fn text(dictionary: &Dictionary, key: &str) -> String {
    dictionary.get(key).and_then(Value::as_string).unwrap_or_default().to_owned()
}

fn strings(dictionary: &Dictionary, key: &str) -> Result<Vec<String>> {
    let Some(value) = dictionary.get(key) else { return Ok(Vec::new()) };
    let values = value
        .as_array()
        .ok_or_else(|| Error::new("invalid_package", "A package member list is invalid."))?;
    if values.len() > MAX_ITEMS {
        return Err(Error::new("size_limit", "A package member list exceeds its limit."));
    }
    values
        .iter()
        .map(|v| {
            v.as_string()
                .map(str::to_owned)
                .ok_or_else(|| Error::new("invalid_package", "A package member name is invalid."))
        })
        .collect()
}

pub fn member_path(root: &Path, base: &Path, relative: &str) -> Result<PathBuf> {
    let path = Path::new(relative);
    if relative.is_empty() || path.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(Error::new(
            "unsafe_path",
            "A member path must be a relative path without parent components.",
        ));
    }
    let target = fs::canonicalize(base.join(path))
        .map_err(|_| Error::new("missing_member", format!("A packaged member is missing or unreadable: {relative}")))?;
    if !target.starts_with(root) {
        return Err(Error::new("unsafe_path", "A packaged member points outside its project."));
    }
    Ok(target)
}

pub fn read_file(path: &Path, maximum: u64) -> Result<Vec<u8>> {
    let file =
        File::open(path).map_err(|_| Error::new("read_failed", "A project member could not be opened. Check its access permissions."))?;
    let before = file
        .metadata()
        .map_err(|_| Error::new("read_failed", "A project member could not be inspected."))?;
    if !before.is_file() || before.len() > maximum {
        return Err(Error::new(
            "size_limit",
            "A project member is not a regular file or exceeds its size limit.",
        ));
    }
    let mut bytes = Vec::new();
    (&file)
        .take(maximum + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::new("read_failed", "A project member could not be read completely."))?;
    let after = file.metadata().map_err(|_| {
        Error::new(
            "source_changed",
            "The source changed while being read. Close it in its editor and try again.",
        )
    })?;
    if bytes.len() as u64 > maximum {
        return Err(Error::new("size_limit", "A project member exceeds its size limit."));
    }
    if before.len() != after.len() || before.modified().ok() != after.modified().ok() || bytes.len() as u64 != before.len() {
        return Err(Error::new(
            "source_changed",
            "The source changed while being read. Close it in its editor and try again.",
        ));
    }
    Ok(bytes)
}

fn filling(root: &Path, folder: &Path) -> Result<Dictionary> {
    let member = member_path(root, folder, "Contents.plist")?;
    let bytes = read_file(&member, MAX_MEMBER)?;
    let value = checked_plist(&bytes)?.ok_or_else(|| Error::new("invalid_package", "A package Contents.plist could not be decoded."))?;
    value
        .as_dictionary()
        .and_then(|v| v.get("SandwichFillings"))
        .and_then(Value::as_array)
        .and_then(|v| v.last())
        .and_then(Value::as_dictionary)
        .cloned()
        .ok_or_else(|| Error::new("invalid_package", "A package has no valid content record."))
}

fn content_dictionary(filling: &Dictionary) -> Result<&Dictionary> {
    filling
        .get("Dictionary")
        .and_then(Value::as_dictionary)
        .ok_or_else(|| Error::new("invalid_package", "A package content dictionary is missing."))
}

pub fn image_extension(bytes: &[u8], original: &str) -> (bool, String) {
    let original_extension = Path::new(original)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let detected = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        Some("tif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && [&b"avif"[..], &b"avis"[..]].contains(&&bytes[8..12]) {
        Some("avif")
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && [&b"heic"[..], &b"heix"[..], &b"mif1"[..]].contains(&&bytes[8..12]) {
        Some("heic")
    } else {
        None
    };
    let svg = std::str::from_utf8(&bytes[..bytes.len().min(8192)])
        .map(|v| v.trim_start_matches('\u{feff}').trim_start().contains("<svg"))
        .unwrap_or(false);
    let declared = [
        "png", "jpg", "jpeg", "gif", "webp", "tif", "tiff", "svg", "heic", "avif", "bmp", "ico",
    ]
    .contains(&original_extension.as_str());
    let extension = if original_extension.is_empty() {
        detected.unwrap_or(if svg { "svg" } else { "bin" }).to_owned()
    } else {
        original_extension
    };
    (detected.is_some() || svg || declared, extension)
}

struct Output {
    path: PathBuf,
    complete: bool,
}

impl Output {
    fn create(source: &Path, destination: &Path) -> Result<Self> {
        let parent = fs::canonicalize(destination.parent().filter(|v| !v.as_os_str().is_empty()).unwrap_or(Path::new(".")))
            .map_err(|_| Error::new("output_parent", "The transfer destination's parent folder does not exist."))?;
        let name = destination
            .file_name()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| Error::new("output_path", "The transfer destination needs a folder name."))?;
        let path = parent.join(name);
        if path.starts_with(source) || source.starts_with(&path) {
            return Err(Error::new("output_path", "The transfer must be outside the original project."));
        }
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).map_err(|_| {
            Error::new(
                "output_exists",
                "The transfer destination exists or cannot be created. Choose a new writable folder.",
            )
        })?;
        let output = Self { path, complete: false };
        for name in ["archives", "resources"] {
            fs::create_dir(output.path.join(name))
                .map_err(|_| Error::new("write_failed", "A transfer member folder could not be created."))?;
        }
        Ok(output)
    }

    fn write(&self, relative: &str, bytes: &[u8]) -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.path.join(relative))
            .map_err(|_| Error::new("write_failed", "A transfer member could not be created."))?;
        file.write_all(bytes).map_err(|_| {
            Error::new(
                "write_failed",
                "A transfer member could not be written. Check disk space and access permissions.",
            )
        })
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if !self.complete {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

struct Reader<'a> {
    root: PathBuf,
    output: Option<Output>,
    manifest: Manifest,
    resource_indices: BTreeMap<String, usize>,
    file_tokens: BTreeMap<String, String>,
    partial_ids: BTreeSet<String>,
    archive_ids: BTreeSet<String>,
    visited_pages: BTreeSet<PathBuf>,
    source_folders: BTreeMap<String, String>,
    page_roots: BTreeSet<String>,
    stored_bytes: u64,
    progress: &'a dyn Fn(Progress),
}

impl<'a> Reader<'a> {
    fn warning(&mut self, code: &str, owner: &str, detail: impl Into<String>) {
        if self.manifest.warnings.len() < 1000 {
            self.manifest.warnings.push(Warning {
                code: code.to_owned(),
                owner: owner.to_owned(),
                detail: detail.into(),
            });
        }
    }

    fn consume(&mut self, size: u64) -> Result<()> {
        self.stored_bytes = self
            .stored_bytes
            .checked_add(size)
            .ok_or_else(|| Error::new("size_limit", "The project exceeds its aggregate size limit."))?;
        if self.stored_bytes > MAX_TOTAL {
            return Err(Error::new("size_limit", "The project exceeds its aggregate size limit."));
        }
        Ok(())
    }

    fn scope(&self, folder: &Path) -> Result<String> {
        let path = folder
            .strip_prefix(&self.root)
            .map_err(|_| Error::new("unsafe_path", "A scope points outside its project."))?;
        Ok(identifier("s", &path.to_string_lossy()))
    }

    fn alias(&mut self, id: &str, scope: &str, value: &str) {
        if let Some(index) = self.manifest.resources.iter().position(|v| v.id == id) {
            let aliases = &mut self.manifest.resources[index].aliases;
            if !aliases.iter().any(|v| v.scope == scope && v.value == value) {
                aliases.push(Alias {
                    scope: scope.to_owned(),
                    value: value.to_owned(),
                });
            }
        }
    }

    fn add_file(&mut self, folder: &Path, name: &str, scope: &str) -> Result<Option<String>> {
        let path = match member_path(&self.root, folder, name) {
            Ok(path) => path,
            Err(error) if error.code == "missing_member" => {
                self.warning(
                    "missing_file",
                    scope,
                    format!("Packaged file '{name}' is missing. Supply a replacement in the receiving editor."),
                );
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let bytes = read_file(&path, MAX_MEMBER)?;
        let checksum = digest(&bytes);
        let identity = format!("{checksum}/{name}");
        if let Some(index) = self.resource_indices.get(&identity) {
            return Ok(Some(self.manifest.resources[*index].id.clone()));
        }
        if self.manifest.resources.len() >= MAX_ITEMS {
            return Err(Error::new("size_limit", "The resource count exceeds its limit."));
        }
        self.consume(bytes.len() as u64)?;
        let id = identifier("r", &identity);
        let (image, extension) = image_extension(&bytes, name);
        let filename = format!("{id}.{extension}");
        let relative = format!("resources/{filename}");
        if let Some(output) = &self.output {
            output.write(&relative, &bytes)?;
        }
        self.resource_indices.insert(identity, self.manifest.resources.len());
        self.manifest.resources.push(Resource {
            id: id.clone(),
            name: Path::new(name).file_name().unwrap_or_default().to_string_lossy().into_owned(),
            filename,
            kind: if image { "image" } else { "file" }.to_owned(),
            path: relative,
            sha256: checksum,
            bytes: bytes.len() as u64,
            aliases: Vec::new(),
        });
        (self.progress)(Progress {
            phase: "resources",
            completed: self.manifest.resources.len(),
            total: None,
        });
        Ok(Some(id))
    }

    fn stored_files(&mut self, folder: &Path, record: &Dictionary, scope: &str) -> Result<()> {
        for name in strings(record, "Files")? {
            if name == "conversion-index.json" {
                continue;
            }
            if let Some(id) = self.add_file(folder, &name, scope)? {
                self.alias(&id, scope, &name);
                if let Some(stem) = Path::new(&name).file_stem().and_then(|v| v.to_str()) {
                    self.alias(&id, scope, stem);
                }
            }
        }
        Ok(())
    }

    fn resources(&mut self, document: &Dictionary) -> Result<()> {
        if let Some(files) = document.get("RWFileReferences").and_then(Value::as_dictionary) {
            if files.len() > MAX_ITEMS {
                return Err(Error::new("size_limit", "The resource table exceeds its limit."));
            }
            for (token, record) in files {
                let record = record
                    .as_dictionary()
                    .ok_or_else(|| Error::new("invalid_resource", "A resource record is invalid."))?;
                if record.get("storedInsideDocument").and_then(Value::as_boolean) != Some(true) {
                    self.warning("external_file", token, "A resource is stored outside the project. Package it in the source editor before converting, or supply it in the receiving editor.");
                    continue;
                }
                let name = text(record, "fileName");
                let folder = match member_path(&self.root, &self.root, &format!("Resources/{token}")) {
                    Ok(folder) => folder,
                    Err(error) if error.code == "missing_member" => {
                        self.warning("missing_file", token, "The packaged resource folder is missing.");
                        continue;
                    }
                    Err(error) => return Err(error),
                };
                if let Some(id) = self.add_file(&folder, &name, "site")? {
                    self.alias(&id, "site", token);
                    self.file_tokens.insert(token.clone(), id);
                }
            }
        }
        if let Some(data) = document.get("Site Resources").and_then(Value::as_data) {
            if let Some(archive) = Archive::parse(data)? {
                for value in &archive.objects {
                    let Some(record) = value.as_dictionary() else { continue };
                    let Some(token) = record.get("FileToken").and_then(|v| archive.string(v)) else {
                        continue;
                    };
                    let Some(alias) = record.get("Identifier").and_then(|v| archive.string(v)) else {
                        continue;
                    };
                    if let Some(id) = self.file_tokens.get(&token).cloned() {
                        self.alias(&id, "site", &alias);
                        self.alias(&id, "site", &format!("rw://resource.{alias}"));
                    }
                }
            }
        }
        Ok(())
    }

    fn hints(&mut self, folder: &Path, record: &Dictionary, scope: &str) -> Result<()> {
        let dictionary = content_dictionary(record)?;
        let bytes = if let Some(data) = dictionary.get("conversionIndex").and_then(Value::as_data) {
            if data.len() > 8 * 1024 * 1024 {
                return Err(Error::new("size_limit", "The optional conversion index exceeds its size limit."));
            }
            data.to_vec()
        } else if strings(record, "Files")?.iter().any(|v| v == "conversion-index.json") {
            let file = member_path(&self.root, folder, "conversion-index.json")?;
            read_file(&file, 8 * 1024 * 1024)?
        } else {
            return Ok(());
        };
        let index: Json = match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(_) => {
                self.warning(
                    "invalid_index",
                    scope,
                    "The optional conversion index is invalid; ordinary archive discovery was used.",
                );
                return Ok(());
            }
        };
        let valid_digests = index
            .get("archiveDigests")
            .and_then(Json::as_object)
            .filter(|v| !v.is_empty())
            .is_some_and(|digests| {
                digests.iter().all(|(key, hash)| {
                    dictionary
                        .get(key)
                        .and_then(Value::as_data)
                        .is_some_and(|bytes| hash.as_str() == Some(digest(bytes).as_str()))
                })
            });
        if index["format"] != "conversion-index" || index["version"] != 1 || !valid_digests {
            self.warning(
                "stale_index",
                scope,
                "The optional conversion index is unsupported or stale; ordinary archive discovery was used.",
            );
            return Ok(());
        }
        if let Some(roots) = index["pageRootKeys"].as_array() {
            for root in roots.iter().filter_map(Json::as_str) {
                self.page_roots.insert(root.to_owned());
            }
        }
        if let Some(aliases) = index["resourceAliases"].as_object() {
            let mut additions = Vec::new();
            for (alias, original) in aliases {
                if let Some(original) = original.as_str() {
                    for resource in &self.manifest.resources {
                        if resource.aliases.iter().any(|v| v.scope == scope && v.value == original) {
                            additions.push((resource.id.clone(), alias.clone()));
                        }
                    }
                }
            }
            for (id, alias) in additions {
                self.alias(&id, scope, &alias);
            }
        }
        if let Some(names) = index["resourceDisplayNames"].as_object() {
            for (alias, name) in names {
                if let Some(name) = name.as_str().filter(|v| !v.is_empty() && v.len() <= 4096) {
                    for resource in &mut self.manifest.resources {
                        if resource.aliases.iter().any(|v| v.scope == scope && v.value == *alias) {
                            resource.name = name.to_owned();
                        }
                    }
                }
            }
        }
        if let Some(bindings) = index["siteImageBindings"].as_object() {
            for (image_id, alias) in bindings {
                if let Some(alias) = alias.as_str() {
                    self.manifest.bindings.site_images.push(SiteImageBinding {
                        scope: scope.to_owned(),
                        image_id: image_id.clone(),
                        resource_alias: alias.to_owned(),
                    });
                }
            }
        }
        Ok(())
    }

    fn archive(&mut self, data: &[u8], scope: &str) -> Result<Option<(String, Option<u64>)>> {
        let Some(archive) = Archive::parse(data)? else { return Ok(None) };
        let checksum = digest(data);
        let id = format!("a-{checksum}");
        let root = archive.page_root(&self.page_roots);
        if self.archive_ids.insert(id.clone()) {
            if self.archive_ids.len() > MAX_ITEMS {
                return Err(Error::new("size_limit", "The archive count exceeds its limit."));
            }
            self.consume(data.len() as u64)?;
            let path = format!("archives/{checksum}.plist");
            if let Some(output) = &self.output {
                output.write(&path, data)?;
            }
            self.manifest.archives.push(ArchiveMember {
                id: id.clone(),
                path,
                sha256: checksum,
                bytes: data.len() as u64,
            });
        }
        for index in archive.partial_indices() {
            let record = archive.objects[index]
                .as_dictionary()
                .ok_or_else(|| Error::new("invalid_partial", "A partial record is invalid."))?;
            let Some(source_id) = record.get("uid").and_then(|v| archive.string(v)).filter(|v| !v.is_empty()) else {
                continue;
            };
            let Some(node) = record.get("topNode").and_then(reference).filter(|v| *v > 0) else {
                self.warning("missing_partial", &source_id, "A partial has no content root.");
                continue;
            };
            if !self.partial_ids.insert(source_id.clone()) {
                continue;
            }
            if self.manifest.partials.len() >= MAX_ITEMS {
                return Err(Error::new("size_limit", "The partial count exceeds its limit."));
            }
            let partial_id = if source_id.len() >= 6
                && source_id.len() <= 128
                && source_id.bytes().all(|v| v.is_ascii_alphanumeric() || b"_-.".contains(&v))
            {
                source_id.clone()
            } else {
                identifier("t", &source_id)
            };
            let title = record.get("title").and_then(|v| archive.string(v)).unwrap_or_default();
            self.manifest.bindings.partials.insert(source_id.clone(), partial_id.clone());
            self.manifest.partials.push(Partial {
                id: partial_id,
                source_id,
                title,
                content: Content {
                    encoding: "keyed-archive".to_owned(),
                    archive: id.clone(),
                    root: node,
                    scope: scope.to_owned(),
                },
            });
        }
        for value in archive.top.values() {
            if let Some(resources) = archive.dictionary(value).and_then(|v| v.get("resources")) {
                for (image_id, alias) in archive.pairs(resources)? {
                    if !self
                        .manifest
                        .bindings
                        .site_images
                        .iter()
                        .any(|v| v.scope == scope && v.image_id == image_id)
                    {
                        self.manifest.bindings.site_images.push(SiteImageBinding {
                            scope: scope.to_owned(),
                            image_id,
                            resource_alias: alias,
                        });
                    }
                }
            }
        }
        Ok(Some((id, root)))
    }

    fn shared(&mut self) -> Result<()> {
        let directory = self.root.join("SharedPluginData");
        if !directory.exists() {
            return Ok(());
        }
        let directory = member_path(&self.root, &self.root, "SharedPluginData")?;
        let mut paths: Vec<_> = fs::read_dir(&directory)
            .map_err(|_| Error::new("read_failed", "Shared project data could not be listed."))?
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|_| Error::new("read_failed", "Shared project data could not be listed."))?;
        paths.sort_by_key(|v| v.file_name());
        if paths.len() > MAX_ITEMS {
            return Err(Error::new("size_limit", "The shared-data member count exceeds its limit."));
        }
        for path in paths {
            if !path.path().join("Contents.plist").exists() {
                continue;
            }
            let folder = member_path(&self.root, &directory, &path.file_name().to_string_lossy())?;
            let record = filling(&self.root, &folder)?;
            let scope = self.scope(&folder)?;
            self.stored_files(&folder, &record, &scope)?;
            self.hints(&folder, &record, &scope)?;
            for value in content_dictionary(&record)?.values() {
                if let Some(data) = value.as_data() {
                    self.archive(data, &scope)?;
                }
            }
        }
        Ok(())
    }

    fn pages(&mut self, folder: &Path, parent: &str, depth: usize) -> Result<()> {
        if depth > MAX_PAGE_DEPTH || !self.visited_pages.insert(folder.to_path_buf()) {
            return Err(Error::new("page_cycle", "The page hierarchy contains a cycle or is too deep."));
        }
        let contents = filling(&self.root, folder)?;
        for name in strings(&contents, "Subsandwiches")? {
            let page_folder = member_path(&self.root, folder, &name)?;
            let contents = filling(&self.root, &page_folder)?;
            let metadata = content_dictionary(&contents)?;
            let source_id = text(metadata, "ID");
            if source_id.is_empty() {
                return Err(Error::new("missing_identity", "A source page has no identifier."));
            }
            let id = identifier("p", &source_id);
            let title = text(metadata, "PageTitle");
            let mut selected = None;
            if page_folder.join("Data/Contents.plist").exists() {
                let data_folder = member_path(&self.root, &page_folder, "Data")?;
                let data = filling(&self.root, &data_folder)?;
                let scope = self.scope(&data_folder)?;
                self.stored_files(&data_folder, &data, &scope)?;
                self.hints(&data_folder, &data, &scope)?;
                for value in content_dictionary(&data)?.values() {
                    if let Some(bytes) = value.as_data() {
                        if let Some((archive, Some(root))) = self.archive(bytes, &scope)? {
                            if selected.is_some() {
                                return Err(Error::new(
                                    "ambiguous_page",
                                    "A page contains more than one supported content root.",
                                ));
                            }
                            selected = Some(Content {
                                encoding: "keyed-archive".to_owned(),
                                archive,
                                root,
                                scope: scope.clone(),
                            });
                        }
                    }
                }
            }
            let included = selected.is_some();
            if let Some(content) = selected {
                if self.manifest.pages.len() >= MAX_ITEMS {
                    return Err(Error::new("size_limit", "The page count exceeds its limit."));
                }
                if self.manifest.bindings.pages.insert(source_id.clone(), id.clone()).is_some() {
                    return Err(Error::new("duplicate_identity", "Two source pages have the same identifier."));
                }
                let attributes_folder = member_path(&self.root, &page_folder, "PageAttributes")?;
                let attributes = filling(&self.root, &attributes_folder)?;
                let attributes = content_dictionary(&attributes)?;
                let mut retained = BTreeMap::new();
                for key in [
                    "BrowserTitle",
                    "MetaDescription",
                    "PagePrefix",
                    "Header",
                    "Body",
                    "CSS",
                    "Javascript",
                ] {
                    let value = text(attributes, key);
                    if !value.is_empty() {
                        retained.insert(key.to_owned(), value);
                    }
                }
                let mut filename = text(attributes, "IndexFilename");
                if filename.is_empty() {
                    filename = "index.html".to_owned();
                }
                if Path::new(&filename).extension().is_none() {
                    let extension = text(attributes, "FilenameExtension");
                    filename.push('.');
                    filename.push_str(if extension.is_empty() { "html" } else { &extension });
                }
                if Path::new(&filename).components().count() != 1 || filename == "." || filename == ".." {
                    return Err(Error::new("unsafe_path", "A page filename is not a basename."));
                }
                self.source_folders.insert(name.clone(), id.clone());
                self.manifest.pages.push(Page {
                    id: id.clone(),
                    source_id,
                    parent_id: parent.to_owned(),
                    title,
                    folder: text(attributes, "FolderName"),
                    filename,
                    hidden: attributes.get("Hidden").and_then(Value::as_boolean).unwrap_or(false),
                    content,
                    metadata: retained,
                });
                (self.progress)(Progress {
                    phase: "pages",
                    completed: self.manifest.pages.len(),
                    total: None,
                });
            } else {
                self.warning(
                    "unsupported_page",
                    &title,
                    "No supported content root was found; this page was not imported.",
                );
            }
            if page_folder.join("ChildPages").exists() {
                let children = member_path(&self.root, &page_folder, "ChildPages")?;
                self.pages(&children, if included { &id } else { parent }, depth + 1)?;
            }
        }
        Ok(())
    }
}

pub fn convert(source: &Path, destination: Option<&Path>, progress: &dyn Fn(Progress)) -> Result<Manifest> {
    let root = fs::canonicalize(source).map_err(|_| Error::new("source_missing", "The source project cannot be found or opened."))?;
    if !root.is_dir() {
        return Err(Error::new("invalid_package", "The source project must be a package folder."));
    }
    let output = match destination {
        Some(path) => Some(Output::create(&root, path)?),
        None => None,
    };
    let mut reader = Reader {
        root,
        output,
        manifest: Manifest {
            format: "project-transfer".to_owned(),
            version: 2,
            site: Site::default(),
            pages: Vec::new(),
            partials: Vec::new(),
            resources: Vec::new(),
            archives: Vec::new(),
            bindings: Bindings::default(),
            warnings: Vec::new(),
        },
        resource_indices: BTreeMap::new(),
        file_tokens: BTreeMap::new(),
        partial_ids: BTreeSet::new(),
        archive_ids: BTreeSet::new(),
        visited_pages: BTreeSet::new(),
        source_folders: BTreeMap::new(),
        page_roots: BTreeSet::new(),
        stored_bytes: 0,
        progress,
    };
    progress(Progress {
        phase: "reading",
        completed: 0,
        total: None,
    });
    let record = filling(&reader.root, &reader.root)?;
    let document = content_dictionary(&record)?;
    reader.resources(document)?;
    reader.shared()?;
    let pages_folder = member_path(&reader.root, &reader.root, "Pages")?;
    let pages_contents = filling(&reader.root, &pages_folder)?;
    let home = text(content_dictionary(&pages_contents)?, "HomePage");
    reader.pages(&pages_folder, "", 0)?;
    if reader.manifest.pages.is_empty() {
        return Err(Error::new(
            "no_pages",
            "No supported pages were found. Check that the source contains editable page data.",
        ));
    }
    if let Some(site) = document.get("SiteAttributes").and_then(Value::as_dictionary) {
        reader.manifest.site.title = text(site, "TitleText");
        reader.manifest.site.url = text(site, "BaseURL");
        for key in ["globalHeader", "globalBody", "globalCSS", "globalJavascript", "globalPrefix"] {
            let value = text(site, key);
            if !value.is_empty() {
                reader.manifest.site.custom_code.insert(key.to_owned(), value);
            }
        }
    }
    reader.manifest.site.home_page_id = reader
        .manifest
        .bindings
        .pages
        .get(&home)
        .or_else(|| reader.source_folders.get(&home))
        .cloned()
        .unwrap_or_else(|| reader.manifest.pages[0].id.clone());
    if let Some(output) = &mut reader.output {
        let data = serde_json::to_vec_pretty(&reader.manifest)
            .map_err(|_| Error::new("encoding_failed", "The transfer manifest could not be encoded."))?;
        if data.len() > 8 * 1024 * 1024 {
            return Err(Error::new("size_limit", "The transfer manifest exceeds its size limit."));
        }
        output.write("manifest.json", &data)?;
        output.complete = true;
    }
    progress(Progress {
        phase: "complete",
        completed: reader.manifest.pages.len(),
        total: Some(reader.manifest.pages.len()),
    });
    Ok(reader.manifest)
}
