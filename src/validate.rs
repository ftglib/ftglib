use crate::archive::{Archive, MAX_MEMBER};
use crate::error::{Error, Result};
use crate::import::{digest, member_path, read_file};
use crate::model::Manifest;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub fn valid_id(value: &str) -> bool {
    (6..=128).contains(&value.len()) && value.bytes().all(|v| v.is_ascii_alphanumeric() || b"_-.".contains(&v))
}

pub fn validate(path: &Path) -> Result<Manifest> {
    let root = fs::canonicalize(path).map_err(|_| Error::new("package_missing", "The transfer package cannot be found."))?;
    let bytes = read_file(&member_path(&root, &root, "manifest.json")?, 8 * 1024 * 1024)?;
    let manifest: Manifest = serde_json::from_slice(&bytes)
        .map_err(|_| Error::new("invalid_manifest", "The transfer manifest is invalid or has missing fields."))?;
    if manifest.format != "project-transfer" || manifest.version != 2 {
        return Err(Error::new("unsupported_version", "This transfer format or version is unsupported."));
    }
    for count in [
        manifest.pages.len(),
        manifest.partials.len(),
        manifest.resources.len(),
        manifest.archives.len(),
    ] {
        if count > 10_000 {
            return Err(Error::new("size_limit", "A transfer collection exceeds its item limit."));
        }
    }
    if manifest.pages.is_empty() {
        return Err(Error::new("no_pages", "The transfer contains no pages."));
    }
    let mut identities = BTreeSet::new();
    for id in manifest
        .pages
        .iter()
        .map(|v| &v.id)
        .chain(manifest.partials.iter().map(|v| &v.id))
        .chain(manifest.resources.iter().map(|v| &v.id))
    {
        if !valid_id(id) || !identities.insert(id.clone()) {
            return Err(Error::new("duplicate_identity", "A transfer identity is invalid or duplicated."));
        }
    }
    let mut archives = BTreeMap::new();
    let mut total = 0_u64;
    for archive in &manifest.archives {
        if !valid_id(&archive.id) || archives.contains_key(&archive.id) {
            return Err(Error::new("duplicate_identity", "An archive identity is invalid or duplicated."));
        }
        let bytes = read_file(&member_path(&root, &root, &archive.path)?, MAX_MEMBER)?;
        if bytes.len() as u64 != archive.bytes || digest(&bytes) != archive.sha256 {
            return Err(Error::new(
                "checksum_mismatch",
                "An archive checksum does not match. Recreate the transfer.",
            ));
        }
        total = total
            .checked_add(archive.bytes)
            .ok_or_else(|| Error::new("size_limit", "The transfer exceeds its size limit."))?;
        let parsed = Archive::parse(&bytes)?.ok_or_else(|| Error::new("invalid_archive", "A content archive is invalid."))?;
        archives.insert(archive.id.clone(), parsed.objects.len());
    }
    for resource in &manifest.resources {
        if !["image", "file"].contains(&resource.kind.as_str()) {
            return Err(Error::new("resource_kind", "A resource kind is unsupported."));
        }
        if resource.filename.is_empty()
            || resource.filename == "."
            || resource.filename == ".."
            || Path::new(&resource.filename).components().count() != 1
        {
            return Err(Error::new("unsafe_path", "A resource filename must be a basename."));
        }
        let bytes = read_file(&member_path(&root, &root, &resource.path)?, MAX_MEMBER)?;
        if bytes.len() as u64 != resource.bytes || digest(&bytes) != resource.sha256 {
            return Err(Error::new(
                "checksum_mismatch",
                "A resource checksum does not match. Recreate the transfer.",
            ));
        }
        total = total
            .checked_add(resource.bytes)
            .ok_or_else(|| Error::new("size_limit", "The transfer exceeds its size limit."))?;
    }
    if total > 1024 * 1024 * 1024 {
        return Err(Error::new("size_limit", "The transfer exceeds its aggregate size limit."));
    }
    for content in manifest
        .pages
        .iter()
        .map(|v| &v.content)
        .chain(manifest.partials.iter().map(|v| &v.content))
    {
        if content.encoding != "keyed-archive" {
            return Err(Error::new("content_encoding", "A content encoding is unsupported."));
        }
        let count = archives
            .get(&content.archive)
            .ok_or_else(|| Error::new("missing_archive", "A page or partial refers to a missing archive."))?;
        if content.root == 0 || content.root >= *count as u64 {
            return Err(Error::new("invalid_reference", "A page or partial has an invalid content root."));
        }
    }
    let parents: BTreeMap<_, _> = manifest.pages.iter().map(|v| (v.id.as_str(), v.parent_id.as_str())).collect();
    for page in &manifest.pages {
        let mut seen = BTreeSet::new();
        let mut next = page.id.as_str();
        while let Some(parent) = parents.get(next) {
            if !seen.insert(next) {
                return Err(Error::new("page_cycle", "The page hierarchy contains a cycle."));
            }
            if parent.is_empty() {
                break;
            }
            if !parents.contains_key(parent) {
                return Err(Error::new("missing_parent", "A page refers to a missing parent page."));
            }
            next = parent;
        }
    }
    if !parents.contains_key(manifest.site.home_page_id.as_str()) {
        return Err(Error::new("missing_home", "The home page does not exist in the transfer."));
    }
    Ok(manifest)
}
