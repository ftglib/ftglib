use ftg::{call_json, status};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpListener;

fn read_request(stream: &mut std::net::TcpStream) -> Value {
    let mut header = Vec::new();
    let mut byte = [0];
    while !header.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        header.push(byte[0]);
    }
    let header = String::from_utf8(header).unwrap();
    let length = header
        .lines()
        .find_map(|line| line.strip_prefix("Content-Length: "))
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let mut body = vec![0; length];
    stream.read_exact(&mut body).unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[test]
fn status_uses_the_actual_local_http_transport() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/agent", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let request = read_request(&mut stream);
        assert_eq!(request["command"], "getProjectTransferStatus");
        assert_eq!(request["arguments"]["jobID"], "test-job");
        let body = json!({"ok": true, "result": {"state": "complete", "projectURL": "file:///example"}}).to_string();
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", body.len(), body).unwrap();
    });
    assert_eq!(status(&endpoint, "test-job").unwrap()["state"], "complete");
    worker.join().unwrap();
}

#[test]
fn malformed_http_result_is_an_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/agent", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        read_request(&mut stream);
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]").unwrap();
    });
    assert_eq!(status(&endpoint, "test-job").unwrap_err().code, "invalid_response");
    worker.join().unwrap();
}

#[test]
fn remote_endpoint_is_rejected_before_any_network_access() {
    let result: Value = serde_json::from_str(&call_json(
        r#"{"operation":"status","endpoint":"http://192.0.2.1:1234/agent","job":"test-job"}"#,
        &|_| {},
    ))
    .unwrap();
    assert_eq!(result["ok"], false);
    assert_eq!(result["error"]["code"], "endpoint");
}

#[test]
fn ffi_validates_null_and_invalid_utf8_and_releases_results() {
    unsafe {
        let response = ftg::pc_call(std::ptr::null(), None, std::ptr::null_mut());
        let value: Value = serde_json::from_slice(std::ffi::CStr::from_ptr(response).to_bytes()).unwrap();
        assert_eq!(value["error"]["code"], "invalid_request");
        ftg::pc_free(response);
        ftg::pc_free(std::ptr::null_mut());
        let input = [0xff_u8, 0];
        let response = ftg::pc_call(input.as_ptr().cast(), None, std::ptr::null_mut());
        let value: Value = serde_json::from_slice(std::ffi::CStr::from_ptr(response).to_bytes()).unwrap();
        assert_eq!(value["error"]["code"], "invalid_request");
        ftg::pc_free(response);
    }
    assert_eq!(ftg::pc_api_version(), 1);
    assert_eq!(ftg::pc_transfer_version(), 2);
}
