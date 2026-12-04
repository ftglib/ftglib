use plist::{Uid, Value};
use ftg::{call_json, convert, validate};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: PathBuf,
    source: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn dictionary(values: Vec<(&str, Value)>) -> Value {
    Value::Dictionary(values.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}
fn uid(value: u64) -> Value {
    Value::Uid(Uid::new(value))
}

fn archive() -> Vec<u8> {
    let objects = vec![
        string("$null"),
        dictionary(vec![("children", uid(2))]),
        dictionary(vec![("NS.objects", Value::Array(vec![uid(3)]))]),
        dictionary(vec![("uid", uid(4)), ("title", uid(5)), ("topNode", uid(6))]),
        string("partial-id"),
        string("Header"),
        dictionary(vec![("children", uid(7))]),
        dictionary(vec![("NS.objects", Value::Array(Vec::new()))]),
    ];
    let value = dictionary(vec![
        ("$objects", Value::Array(objects)),
        ("$top", dictionary(vec![("pageRoot", uid(1)), ("partials", uid(2))])),
    ]);
    let mut data = Vec::new();
    value.to_writer_binary(&mut data).unwrap();
    data
}

fn filling(folder: &Path, values: Value, files: &[&str], children: &[&str]) {
    fs::create_dir_all(folder).unwrap();
    dictionary(vec![(
        "SandwichFillings",
        Value::Array(vec![dictionary(vec![
            ("Dictionary", values),
            ("Files", Value::Array(files.iter().map(|v| string(v)).collect())),
            ("Subsandwiches", Value::Array(children.iter().map(|v| string(v)).collect())),
        ])]),
    )])
    .to_file_xml(folder.join("Contents.plist"))
    .unwrap();
}

fn fixture() -> Fixture {
    let root = std::env::temp_dir().join(format!(
        "bridge-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    fs::create_dir(&root).unwrap();
    let source = root.join("Input.package");
    filling(
        &source,
        dictionary(vec![(
            "SiteAttributes",
            dictionary(vec![
                ("TitleText", string("Example")),
                ("BaseURL", string("https://example.invalid/")),
                ("globalBody", string("<p>Preserved code</p>")),
            ]),
        )]),
        &[],
        &[],
    );
    filling(
        &source.join("Pages"),
        dictionary(vec![("HomePage", string("1-Home"))]),
        &[],
        &["1-Home", "2-Next"],
    );
    for (folder, id, title) in [("1-Home", "page0", "Home"), ("2-Next", "page1", "Next")] {
        let page = source.join("Pages").join(folder);
        filling(&page, dictionary(vec![("ID", string(id)), ("PageTitle", string(title))]), &[], &[]);
        filling(
            &page.join("PageAttributes"),
            dictionary(vec![
                ("FolderName", string(if title == "Home" { "/" } else { "/next" })),
                ("IndexFilename", string("index.php")),
            ]),
            &[],
            &[],
        );
        filling(
            &page.join("Data"),
            dictionary(vec![("content", Value::Data(archive()))]),
            &["image", "manual.txt"],
            &[],
        );
        fs::write(page.join("Data/image"), b"\xff\xd8\xff\xe0fixture image bytes").unwrap();
        fs::write(page.join("Data/manual.txt"), b"generic resource").unwrap();
    }
    Fixture { root, source }
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut result = BTreeMap::new();
    fn visit(base: &Path, path: &Path, result: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(base, &path, result);
            } else {
                result.insert(path.strip_prefix(base).unwrap().to_owned(), fs::read(&path).unwrap());
            }
        }
    }
    visit(root, root, &mut result);
    result
}

#[test]
fn conversion_preserves_content_and_deduplicates_resources() {
    let fixture = fixture();
    let before = snapshot(&fixture.source);
    let output = fixture.root.join("Output.transfer");
    let manifest = convert(&fixture.source, Some(&output), &|_| {}).unwrap();
    assert_eq!(manifest.pages.len(), 2);
    assert_eq!(manifest.partials.len(), 1);
    assert_eq!(manifest.resources.len(), 2);
    assert_eq!(manifest.archives.len(), 1);
    assert_eq!(manifest.report().images, 1);
    assert_eq!(manifest.site.custom_code["globalBody"], "<p>Preserved code</p>");
    assert_eq!(manifest.site.home_page_id, manifest.pages[0].id);
    assert_eq!(manifest.bindings.partials["partial-id"], "partial-id");
    assert_eq!(fs::read(output.join(&manifest.archives[0].path)).unwrap(), archive());
    assert_eq!(snapshot(&fixture.source), before);
    assert_eq!(validate(&output).unwrap().report().resources, 2);
}

#[test]
fn output_cannot_overwrite_or_enter_source() {
    let fixture = fixture();
    let nested = fixture.source.join("out");
    assert_eq!(convert(&fixture.source, Some(&nested), &|_| {}).unwrap_err().code, "output_path");
    let existing = fixture.root.join("existing");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("keep"), "keep").unwrap();
    assert_eq!(
        convert(&fixture.source, Some(&existing), &|_| {}).unwrap_err().code,
        "output_exists"
    );
    assert_eq!(fs::read_to_string(existing.join("keep")).unwrap(), "keep");
}

#[test]
fn failed_conversion_removes_only_its_new_output() {
    let fixture = fixture();
    fs::write(fixture.source.join("Pages/1-Home/Data/Contents.plist"), b"broken").unwrap();
    let output = fixture.root.join("failed");
    assert!(convert(&fixture.source, Some(&output), &|_| {}).is_err());
    assert!(!output.exists());
    assert!(fixture.source.exists());
}

#[test]
fn checksum_changes_are_rejected() {
    let fixture = fixture();
    let output = fixture.root.join("Output.transfer");
    let manifest = convert(&fixture.source, Some(&output), &|_| {}).unwrap();
    fs::write(output.join(&manifest.resources[0].path), "modified").unwrap();
    assert_eq!(validate(&output).unwrap_err().code, "checksum_mismatch");
}

#[test]
fn invalid_archive_reference_is_rejected_and_cleaned_up() {
    let fixture = fixture();
    let bad = dictionary(vec![
        ("$objects", Value::Array(vec![string("$null")])),
        ("$top", dictionary(vec![("pageRoot", uid(1000))])),
    ]);
    let mut data = Vec::new();
    bad.to_writer_binary(&mut data).unwrap();
    filling(
        &fixture.source.join("Pages/1-Home/Data"),
        dictionary(vec![("content", Value::Data(data))]),
        &[],
        &[],
    );
    let output = fixture.root.join("invalid");
    assert_eq!(
        convert(&fixture.source, Some(&output), &|_| {}).unwrap_err().code,
        "invalid_reference"
    );
    assert!(!output.exists());
}

#[test]
fn multiple_calls_have_independent_state() {
    let fixture = fixture();
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let path = fixture.source.clone();
            std::thread::spawn(move || convert(&path, None, &|_| {}).unwrap().report().pages)
        })
        .collect();
    for worker in workers {
        assert_eq!(worker.join().unwrap(), 2);
    }
}

#[test]
fn invalid_requests_are_returned_as_json_errors() {
    for request in ["[]", "not JSON", "{}", r#"{"operation":"unknown"}"#] {
        let response: serde_json::Value = serde_json::from_str(&call_json(request, &|_| {})).unwrap();
        assert_eq!(response["ok"], false);
        assert_eq!(response["error"]["code"], "invalid_request");
    }
}

#[test]
fn unsupported_transfer_version_is_rejected() {
    let fixture = fixture();
    let output = fixture.root.join("Output.transfer");
    convert(&fixture.source, Some(&output), &|_| {}).unwrap();
    let file = output.join("manifest.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    value["version"] = json!(999);
    fs::write(file, serde_json::to_vec(&value).unwrap()).unwrap();
    assert_eq!(validate(&output).unwrap_err().code, "unsupported_version");
}

#[test]
#[cfg(unix)]
fn symlink_escape_is_rejected() {
    use std::os::unix::fs::symlink;
    let fixture = fixture();
    let image = fixture.source.join("Pages/1-Home/Data/image");
    fs::remove_file(&image).unwrap();
    fs::write(fixture.root.join("outside"), b"private").unwrap();
    symlink(fixture.root.join("outside"), image).unwrap();
    assert_eq!(convert(&fixture.source, None, &|_| {}).unwrap_err().code, "unsafe_path");
}

#[test]
fn stale_optional_index_falls_back_to_archive_discovery() {
    let fixture = fixture();
    let folder = fixture.source.join("SharedPluginData/Shared");
    filling(&folder, dictionary(vec![]), &["conversion-index.json"], &[]);
    fs::write(
        folder.join("conversion-index.json"),
        r#"{"format":"conversion-index","version":1,"archiveDigests":{"missing":"bad"}}"#,
    )
    .unwrap();
    let manifest = convert(&fixture.source, None, &|_| {}).unwrap();
    assert_eq!(manifest.pages.len(), 2);
    assert!(manifest.warnings.iter().any(|v| v.code == "stale_index"));
    assert_eq!(manifest.resources.len(), 2);
}

#[test]
fn valid_index_supplies_empty_roots_aliases_and_friendly_names() {
    use sha2::Digest;
    let fixture = fixture();
    let folder = fixture.source.join("Pages/1-Home/Data");
    let mut value = Value::from_reader(std::io::Cursor::new(archive())).unwrap();
    value
        .as_dictionary_mut()
        .unwrap()
        .get_mut("$objects")
        .unwrap()
        .as_array_mut()
        .unwrap()[1] = dictionary(vec![]);
    let mut data = Vec::new();
    value.to_writer_binary(&mut data).unwrap();
    let hash = format!("{:x}", sha2::Sha256::digest(&data));
    filling(
        &folder,
        dictionary(vec![("content", Value::Data(data))]),
        &["image", "manual.txt", "conversion-index.json"],
        &[],
    );
    let index = json!({"format":"conversion-index", "version":1, "archiveDigests":{"content":hash}, "pageRootKeys":["pageRoot"], "resourceAliases":{"friendly-image":"image"}, "resourceDisplayNames":{"friendly-image":"Logo"}});
    fs::write(folder.join("conversion-index.json"), serde_json::to_vec(&index).unwrap()).unwrap();
    let manifest = convert(&fixture.source, None, &|_| {}).unwrap();
    assert_eq!(manifest.pages.len(), 2);
    assert!(manifest.warnings.is_empty());
    assert!(manifest
        .resources
        .iter()
        .any(|v| v.name == "Logo" && v.aliases.iter().any(|v| v.value == "friendly-image")));
}

#[test]
fn real_http_send_polls_until_completion_and_preserves_package() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    let fixture = fixture();
    let output = fixture.root.join("Output.transfer");
    convert(&fixture.source, Some(&output), &|_| {}).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/agent", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        for index in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut header = Vec::new();
            let mut byte = [0];
            while !header.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                header.push(byte[0]);
            }
            let header = String::from_utf8(header).unwrap();
            let length = header
                .lines()
                .find_map(|v| v.strip_prefix("Content-Length: "))
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let request: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let response = if index == 0 {
                assert_eq!(request["command"], "importProjectTransfer");
                assert_eq!(request["arguments"]["open"], false);
                assert!(request["arguments"]["transferURL"].as_str().unwrap().starts_with("file:///"));
                json!({"ok":true,"result":{"jobID":"sample-job","state":"importing"}})
            } else {
                assert_eq!(request["command"], "getProjectTransferStatus");
                json!({"ok":true,"result":{"state":if index == 1 {"importing"} else {"complete"}}})
            }
            .to_string();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", response.len(), response).unwrap();
        }
    });
    let status = ftg::send(&output, &endpoint, false, 5, &|_| {}).unwrap();
    assert_eq!(status["state"], "complete");
    worker.join().unwrap();
    assert!(output.join("manifest.json").exists());
}

#[test]
fn embedded_index_is_read_without_publishing_a_sidecar() {
    use sha2::Digest;
    let fixture = fixture();
    let data = archive();
    let hash = format!("{:x}", sha2::Sha256::digest(&data));
    let index = json!({"format":"conversion-index", "version":1, "archiveDigests":{"content":hash}, "resourceDisplayNames":{"image":"Illustration"}});
    filling(
        &fixture.source.join("Pages/1-Home/Data"),
        dictionary(vec![
            ("content", Value::Data(data)),
            ("conversionIndex", Value::Data(serde_json::to_vec(&index).unwrap())),
        ]),
        &["image", "manual.txt"],
        &[],
    );
    let manifest = convert(&fixture.source, None, &|_| {}).unwrap();
    assert!(manifest.warnings.is_empty());
    assert!(manifest.resources.iter().any(|v| v.name == "Illustration"));
    assert_eq!(manifest.resources.len(), 2);
}

#[test]
fn renamed_cli_inspects_converts_and_validates_the_same_fixture() {
    let fixture = fixture();
    let before = snapshot(&fixture.source);
    let destination = fixture.root.join("CLI.transfer");
    let run = |arguments: &[&std::ffi::OsStr]| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_ftg")).args(arguments).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
        assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
        let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(response["ok"], true);
        response
    };
    let inspected = run(&[std::ffi::OsStr::new("inspect"), fixture.source.as_os_str()]);
    let converted = run(&[std::ffi::OsStr::new("convert"), fixture.source.as_os_str(), destination.as_os_str()]);
    let validated = run(&[std::ffi::OsStr::new("validate"), destination.as_os_str()]);
    assert_eq!(inspected["result"]["report"], converted["result"]["report"]);
    assert_eq!(converted["result"]["report"], validated["result"]["report"]);
    assert_eq!(converted["result"]["report"]["pages"], 2);
    assert_eq!(before, snapshot(&fixture.source));
}
