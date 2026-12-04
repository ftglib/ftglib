use serde_json::{json, Value};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let request = match arguments.as_slice() {
        [operation, source] if operation == "inspect" => json!({"operation": operation, "source": source}),
        [operation, source, destination] if operation == "convert" => {
            json!({"operation": operation, "source": source, "destination": destination})
        }
        [operation, package] if operation == "validate" => json!({"operation": operation, "package": package}),
        [operation, package, endpoint] if operation == "send" => json!({"operation": operation, "package": package, "endpoint": endpoint}),
        [operation, package, endpoint, flag] if operation == "send" && flag == "--no-open" => {
            json!({"operation": operation, "package": package, "endpoint": endpoint, "open": false})
        }
        [operation, endpoint, job] if operation == "status" => json!({"operation": operation, "endpoint": endpoint, "job": job}),
        [flag, request] if flag == "--json" => {
            emit(ftg::call_json(request, &|_| {}));
            return;
        }
        _ => {
            eprintln!("Usage: ftg inspect SOURCE | convert SOURCE DESTINATION | validate PACKAGE | send PACKAGE ENDPOINT [--no-open] | status ENDPOINT JOB | --json REQUEST");
            std::process::exit(64);
        }
    };
    emit(ftg::call_json(&request.to_string(), &|_| {}));
}

fn emit(response: String) {
    println!("{response}");
    let success = serde_json::from_str::<Value>(&response)
        .ok()
        .and_then(|v| v.get("ok").and_then(Value::as_bool))
        .unwrap_or(false);
    if !success {
        std::process::exit(1);
    }
}
