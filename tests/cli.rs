use std::process::Command;

#[test]
fn invalid_arguments_show_the_new_command_name() {
    let output = Command::new(env!("CARGO_BIN_EXE_ftg")).output().unwrap();
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(message.starts_with("Usage: ftg "));
    assert!(!message.contains("project-convert"));
}

#[test]
fn json_failure_preserves_the_response_contract_and_exit_status() {
    let request = r#"{"operation":"unknown"}"#;
    let output = Command::new(env!("CARGO_BIN_EXE_ftg")).args(["--json", request]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected: serde_json::Value = serde_json::from_str(&ftg::call_json(request, &|_| {})).unwrap();
    assert_eq!(response, expected);
    assert_eq!(response["error"]["code"], "invalid_request");
}
