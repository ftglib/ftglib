use crate::error::{Error, Result};
use crate::model::Progress;
use crate::validate::validate;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_RESPONSE: usize = 8 * 1024 * 1024;

fn endpoint(value: &str) -> Result<SocketAddr> {
    let target = value
        .strip_prefix("http://")
        .and_then(|v| v.strip_suffix("/agent"))
        .ok_or_else(|| Error::new("endpoint", "The endpoint must be a loopback HTTP /agent URL with an explicit port."))?;
    let address: SocketAddr = target
        .parse()
        .map_err(|_| Error::new("endpoint", "The endpoint must use a numeric loopback address and port."))?;
    if !address.ip().is_loopback() || address.port() == 0 {
        return Err(Error::new("endpoint", "The endpoint must use a loopback address and nonzero port."));
    }
    Ok(address)
}

fn request(address: SocketAddr, command: &str, arguments: Value) -> Result<Value> {
    let timeout = Duration::from_secs(10);
    let mut stream = TcpStream::connect_timeout(&address, timeout).map_err(|_| {
        Error::new(
            "connection_failed",
            "The receiving application is not available. Open a compatible receiver and retry the preserved transfer.",
        )
    })?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|_| Error::new("connection_failed", "The receiver connection could not be configured."))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|_| Error::new("connection_failed", "The receiver connection could not be configured."))?;
    let body = serde_json::to_vec(&json!({"command": command, "arguments": arguments}))
        .map_err(|_| Error::new("encoding_failed", "The request could not be encoded."))?;
    let header = format!(
        "POST /agent HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|_| Error::new("connection_failed", "The request could not be sent completely."))?;
    let mut header = Vec::new();
    let mut byte = [0_u8];
    while !header.ends_with(b"\r\n\r\n") {
        if header.len() >= 16 * 1024 {
            return Err(Error::new("invalid_response", "The receiver response header is too large."));
        }
        stream
            .read_exact(&mut byte)
            .map_err(|_| Error::new("connection_failed", "The receiver did not return a complete response header."))?;
        header.push(byte[0]);
    }
    let header = std::str::from_utf8(&header).map_err(|_| Error::new("invalid_response", "The receiver response header is invalid."))?;
    let mut lines = header.split("\r\n");
    let status = lines
        .next()
        .and_then(|v| v.split_whitespace().nth(1))
        .ok_or_else(|| Error::new("invalid_response", "The receiver did not return an HTTP status."))?;
    if status != "200" {
        return Err(Error::new("http_error", format!("The receiver returned HTTP status {status}.")));
    }
    let mut length = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        if name.eq_ignore_ascii_case("Transfer-Encoding") {
            return Err(Error::new(
                "invalid_response",
                "The receiver must return a fixed-length JSON response.",
            ));
        }
        if name.eq_ignore_ascii_case("Content-Length") {
            if length.is_some() {
                return Err(Error::new("invalid_response", "The receiver returned duplicate content lengths."));
            }
            length = Some(
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| Error::new("invalid_response", "The receiver content length is invalid."))?,
            );
        }
    }
    let length = length
        .filter(|v| *v > 0 && *v <= MAX_RESPONSE)
        .ok_or_else(|| Error::new("invalid_response", "The receiver response is empty or exceeds its size limit."))?;
    let mut data = vec![0; length];
    stream
        .read_exact(&mut data)
        .map_err(|_| Error::new("connection_failed", "The receiver response was incomplete or timed out."))?;
    let response: Value =
        serde_json::from_slice(&data).map_err(|_| Error::new("invalid_response", "The receiver returned invalid JSON."))?;
    let accepted = response
        .get("ok")
        .and_then(Value::as_bool)
        .ok_or_else(|| Error::new("invalid_response", "The receiver returned an invalid result."))?;
    if !accepted {
        let message = response
            .get("error")
            .and_then(Value::as_str)
            .or_else(|| response.get("error").and_then(|v| v.get("message")).and_then(Value::as_str))
            .unwrap_or("The receiving application rejected the transfer.");
        return Err(Error::new("receiver_rejected", message));
    }
    response
        .get("result")
        .filter(|v| v.is_object())
        .cloned()
        .ok_or_else(|| Error::new("invalid_response", "The receiver returned no result object."))
}

fn file_url(path: &Path) -> Result<String> {
    let absolute = std::fs::canonicalize(path).map_err(|_| Error::new("package_missing", "The transfer package cannot be found."))?;
    let value = absolute
        .to_str()
        .ok_or_else(|| Error::new("path_encoding", "The transfer path cannot be encoded as UTF-8."))?;
    let mut output = String::from("file://");
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    Ok(output)
}

pub fn send(package: &Path, target: &str, open: bool, seconds: u64, progress: &dyn Fn(Progress)) -> Result<Value> {
    let address = endpoint(target)?;
    if seconds == 0 || seconds > 3600 {
        return Err(Error::new("timeout", "The import timeout must be between 1 and 3600 seconds."));
    }
    validate(package)?;
    progress(Progress {
        phase: "sending",
        completed: 0,
        total: None,
    });
    let accepted = request(
        address,
        "importProjectTransfer",
        json!({"transferURL": file_url(package)?, "open": open}),
    )?;
    let job = accepted
        .get("jobID")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| Error::new("invalid_response", "The receiver did not return a job identifier."))?;
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let status = request(address, "getProjectTransferStatus", json!({"jobID": job}))?;
        match status.get("state").and_then(Value::as_str) {
            Some("complete") => {
                progress(Progress {
                    phase: "complete",
                    completed: 1,
                    total: Some(1),
                });
                return Ok(status);
            }
            Some("failed") => {
                return Err(Error::new(
                    "receiver_failed",
                    status
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("The receiving application could not import this transfer."),
                ))
            }
            Some("importing" | "queued") => {}
            _ => return Err(Error::new("invalid_response", "The receiver returned an unknown job state.")),
        }
        if Instant::now() >= deadline {
            return Err(Error::new(
                "still_importing",
                format!(
                    "The receiver is still processing job {job}. Keep polling that job before resubmitting; the transfer is preserved."
                ),
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub fn status(target: &str, job: &str) -> Result<Value> {
    if job.is_empty() || job.len() > 128 {
        return Err(Error::new("job_id", "The job identifier is invalid."));
    }
    request(endpoint(target)?, "getProjectTransferStatus", json!({"jobID": job}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;

    #[test]
    fn endpoints_are_strictly_loopback() {
        for value in [
            "https://127.0.0.1:1234/agent",
            "http://example.invalid:1234/agent",
            "http://127.0.0.1:1234/agent?x=1",
            "http://127.0.0.1:0/agent",
            "http://user@127.0.0.1:1234/agent",
        ] {
            assert!(endpoint(value).is_err());
        }
        assert!(matches!(endpoint("http://127.0.0.1:1234/agent").unwrap().ip(), IpAddr::V4(_)));
        assert!(matches!(endpoint("http://[::1]:1234/agent").unwrap().ip(), IpAddr::V6(_)));
    }
}
