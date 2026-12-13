use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use serde_json::{Value, json};
use tempfile::TempDir;
use utterpipe_pocket_tts::{store::Store, xn_bundle::APRIL_MODEL_ID};

const LICENSE_IDS: &[&str] = &["cc-by-4.0", "pocket-tts-acceptable-use"];

const CONTROL: u8 = 0x01;

struct ProviderProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
}

impl ProviderProcess {
    fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_utterpipe-pocket-tts"))
            .args(["protocol", "--stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn Pocket provider");
        Self {
            stdin: child.stdin.take().expect("provider stdin"),
            stdout: child.stdout.take().expect("provider stdout"),
            child,
        }
    }

    fn request(&mut self, id: &str, method: &str, params: Value) {
        let payload = serde_json::to_vec(&json!({
            "kind": "request", "id": id, "method": method, "params": params
        }))
        .unwrap();
        write_frame(&mut self.stdin, CONTROL, &payload);
    }

    fn response(&mut self) -> Value {
        let (kind, payload) = read_frame(&mut self.stdout);
        assert_eq!(kind, CONTROL);
        serde_json::from_slice(&payload).unwrap()
    }

    fn hello(&mut self, session: &str) {
        self.request(
            "hello",
            "protocol.hello",
            json!({
                "protocol": "utterpipe.tts",
                "versions": [1],
                "expected_provider": "pocket-tts",
                "session": session,
                "host": {"name": "provider-test", "version": "0.1.0"},
                "utterance_schema_profiles": ["utterpipe.utterance-options/1"]
            }),
        );
        let response = self.response();
        assert_eq!(response["result"]["provider"]["slug"], "pocket-tts");
    }

    fn initialize_management(&mut self, temp: &TempDir) {
        self.request("init", "session.initialize", initialize_params(temp));
        assert_eq!(self.response()["result"]["ready"], true);
    }

    fn shutdown(mut self) {
        self.request("shutdown", "session.shutdown", json!({}));
        assert_eq!(self.response()["result"]["accepted"], true);
        drop(self.stdin);
        assert!(self.child.wait().unwrap().success());
    }
}

fn initialize_params(temp: &TempDir) -> Value {
    json!({
        "data_dir": temp.path().join("data").to_string_lossy(),
        "cache_dir": temp.path().join("cache").to_string_lossy(),
        "provider_options": {"model": APRIL_MODEL_ID, "voice": "test-voice"}
    })
}

fn write_frame(writer: &mut impl Write, kind: u8, payload: &[u8]) {
    let mut header = [0_u8; 12];
    header[..4].copy_from_slice(b"UTP1");
    header[4] = kind;
    header[8..].copy_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
    writer.write_all(&header).unwrap();
    writer.write_all(payload).unwrap();
    writer.flush().unwrap();
}

fn read_frame(reader: &mut impl Read) -> (u8, Vec<u8>) {
    let mut header = [0_u8; 12];
    reader.read_exact(&mut header).unwrap();
    assert_eq!(&header[..4], b"UTP1");
    assert_eq!(&header[5..8], &[0, 0, 0]);
    let length = u32::from_be_bytes(header[8..12].try_into().unwrap()) as usize;
    let mut payload = vec![0_u8; length];
    reader.read_exact(&mut payload).unwrap();
    (header[4], payload)
}

fn write_reference(path: &std::path::Path, junk_bytes: usize) {
    let samples = vec![200_i16; 16_000];
    let data_bytes = u32::try_from(samples.len() * 2).unwrap();
    let junk_bytes = u32::try_from(junk_bytes).unwrap();
    let riff_bytes = 36_u32
        .checked_add(data_bytes)
        .and_then(|value| value.checked_add(8 + junk_bytes))
        .unwrap();
    let mut file = std::fs::File::create(path).unwrap();
    file.write_all(b"RIFF").unwrap();
    file.write_all(&riff_bytes.to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16_u32.to_le_bytes()).unwrap();
    file.write_all(&1_u16.to_le_bytes()).unwrap();
    file.write_all(&1_u16.to_le_bytes()).unwrap();
    file.write_all(&16_000_u32.to_le_bytes()).unwrap();
    file.write_all(&32_000_u32.to_le_bytes()).unwrap();
    file.write_all(&2_u16.to_le_bytes()).unwrap();
    file.write_all(&16_u16.to_le_bytes()).unwrap();
    file.write_all(b"JUNK").unwrap();
    file.write_all(&junk_bytes.to_le_bytes()).unwrap();
    file.write_all(&vec![0_u8; junk_bytes as usize]).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&data_bytes.to_le_bytes()).unwrap();
    for sample in samples {
        file.write_all(&sample.to_le_bytes()).unwrap();
    }
}

#[test]
fn direct_cli_flushes_output_when_stdout_is_piped() {
    let output = Command::new(env!("CARGO_BIN_EXE_utterpipe-pocket-tts"))
        .arg("info")
        .stdout(Stdio::piped())
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Pocket TTS provider"));
    assert!(stdout.contains("protocol: utterpipe.tts v1"));
}

#[test]
fn direct_cli_uses_the_platform_data_root_when_no_override_is_supplied() {
    let temp = TempDir::new().unwrap();
    let (environment_name, environment_value, data_dir) = platform_data_root(&temp);
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::write(data_dir.join("schema.json"), r#"{"schema_version":2}"#).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_utterpipe-pocket-tts"))
        .args(["doctor", "--cache-dir"])
        .arg(temp.path().join("explicit-cache"))
        .env(environment_name, environment_value)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("data folder was written by an incompatible version"));
    assert!(!stderr.contains(temp.path().to_string_lossy().as_ref()));
}

#[cfg(windows)]
fn platform_data_root(temp: &TempDir) -> (&'static str, PathBuf, PathBuf) {
    let base = temp.path().join("local-app-data");
    let data = base.join("UtterPipe/providers/pocket-tts/data");
    ("LOCALAPPDATA", base, data)
}

#[cfg(target_os = "macos")]
fn platform_data_root(temp: &TempDir) -> (&'static str, PathBuf, PathBuf) {
    let home = temp.path().join("home");
    let data = home.join("Library/Application Support/UtterPipe/providers/pocket-tts/data");
    ("HOME", home, data)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_data_root(temp: &TempDir) -> (&'static str, PathBuf, PathBuf) {
    let data_home = temp.path().join("xdg-data");
    let data = data_home.join("utterpipe/providers/pocket-tts");
    ("XDG_DATA_HOME", data_home, data)
}

#[test]
fn inspect_rejects_known_cross_session_methods_and_unknown_methods_exactly() {
    let temp = TempDir::new().unwrap();
    let mut provider = ProviderProcess::spawn();
    provider.hello("inspect");

    provider.request("init", "session.initialize", initialize_params(&temp));
    assert_eq!(provider.response()["error"]["code"], "wrong_session");
    provider.request("health", "runtime.health", json!({}));
    assert_eq!(provider.response()["error"]["code"], "wrong_session");
    provider.request("catalog", "catalog.items", json!({}));
    assert_eq!(provider.response()["error"]["code"], "wrong_session");
    provider.request("unknown", "future.method", json!({}));
    assert_eq!(provider.response()["error"]["code"], "method_not_supported");
    provider.shutdown();
}

#[test]
fn management_catalog_import_plan_and_remove_are_wire_compatible() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("reference.wav");
    write_reference(&source, 16);
    let mut provider = ProviderProcess::spawn();
    provider.hello("management");
    provider.initialize_management(&temp);

    provider.request(
        "voices-empty",
        "catalog.items",
        json!({"catalog_id":"voices", "scope":"installed", "refresh":false, "limit":100}),
    );
    assert_eq!(provider.response()["result"]["items"], json!([]));
    provider.request(
        "models-installed",
        "catalog.items",
        json!({"catalog_id":"models", "scope":"installed", "refresh":false, "limit":100}),
    );
    assert_eq!(provider.response()["result"]["items"], json!([]));
    provider.request(
        "models-all",
        "catalog.items",
        json!({"catalog_id":"models", "scope":"all", "refresh":false, "limit":100}),
    );
    let models = provider.response();
    assert_eq!(
        models["result"]["items"][0]["provider_options_patch"],
        json!({"model":APRIL_MODEL_ID})
    );

    provider.request(
        "plan",
        "prepare.plan",
        json!({"refresh": false, "allow_network": false}),
    );
    let plan = provider.response();
    assert_eq!(plan["result"]["licenses"].as_array().unwrap().len(), 2);
    let plan_id = plan["result"]["plan_id"].as_str().unwrap();
    provider.request(
        "apply-without-terms",
        "prepare.apply",
        json!({"plan_id": plan_id, "accepted_licenses": [], "operation_id": "apply-1"}),
    );
    assert_eq!(provider.response()["error"]["code"], "license_required");

    provider.request(
        "import",
        "asset.import",
        json!({
            "kind":"voice",
            "source_path": source.to_string_lossy(), "requested_id": "test-voice",
            "consent_confirmed": true, "operation_id": "import-1"
        }),
    );
    let imported = provider.response();
    assert_eq!(imported["result"]["status"], "installed");
    assert_eq!(imported["result"]["artifact_id"], "voice:test-voice");
    assert_eq!(
        imported["result"]["provider_options_patch"],
        json!({"voice":"test-voice"})
    );
    provider.request(
        "voices",
        "catalog.items",
        json!({"catalog_id":"voices", "scope":"installed", "refresh":false, "limit":100}),
    );
    let voices = provider.response();
    assert_eq!(voices["result"]["items"][0]["id"], "test-voice");
    assert_eq!(
        voices["result"]["items"][0]["license"]["url"],
        "https://github.com/4piu/utterpipe-pocket-tts#voice-provenance-and-consent"
    );
    assert_eq!(
        voices["result"]["items"][0]["provider_options_patch"],
        json!({"voice":"test-voice"})
    );
    provider.request(
        "voices-available",
        "catalog.items",
        json!({"catalog_id":"voices", "scope":"available", "refresh":false, "limit":100}),
    );
    // The pinned curated voices not installed yet: prepare downloads the
    // selected one. CC0 asks nothing; attribution and non-commercial terms
    // need accepting.
    let available = provider.response()["result"]["items"].clone();
    let available = available.as_array().unwrap();
    assert_eq!(available.len(), 16);
    for item in available {
        assert_eq!(item["status"], "available");
        assert_eq!(item["provider_options_patch"], json!({"voice": item["id"]}));
        assert!(item["download_bytes"].as_u64().unwrap() > 0);
        assert_eq!(
            item["license"]["requires_acceptance"],
            item["license"]["id"] != "cc0-1.0"
        );
    }

    provider.request(
        "remove-plan",
        "remove.plan",
        json!({"artifacts": ["voice:test-voice"], "purge": false}),
    );
    let remove_plan = provider.response();
    let remove_plan_id = remove_plan["result"]["plan_id"].as_str().unwrap();
    provider.request(
        "remove",
        "remove.apply",
        json!({"plan_id": remove_plan_id, "operation_id": "remove-1"}),
    );
    assert_eq!(
        provider.response()["result"]["removed"],
        json!(["voice:test-voice"])
    );
    provider.shutdown();
}

#[test]
fn management_accepts_empty_options_and_reports_actionable_incomplete_status() {
    let temp = TempDir::new().unwrap();
    let mut provider = ProviderProcess::spawn();
    provider.hello("management");
    provider.request(
        "init",
        "session.initialize",
        json!({
            "data_dir":temp.path().join("data").to_string_lossy(),
            "cache_dir":temp.path().join("cache").to_string_lossy(),
            "provider_options":{}
        }),
    );
    assert_eq!(provider.response()["result"], json!({"ready":true}));
    provider.request("validate", "provider.validate", json!({}));
    let validation = provider.response();
    assert_eq!(validation["result"]["status"], "incomplete");
    let codes = validation["result"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|issue| issue["code"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(codes.contains(&"model_option_missing"));
    assert!(codes.contains(&"voice_option_missing"));
    provider.shutdown();
}

#[test]
fn competing_process_mutation_returns_resource_busy_before_source_decode() {
    let temp = TempDir::new().unwrap();
    let store = Store::new(temp.path().join("data"), temp.path().join("cache")).unwrap();
    let _guard = store.begin_mutation().unwrap();
    let mut provider = ProviderProcess::spawn();
    provider.hello("management");
    provider.initialize_management(&temp);
    provider.request(
        "import",
        "asset.import",
        json!({
            "kind":"voice",
            "source_path": temp.path().join("missing.wav").to_string_lossy(),
            "requested_id": "test-voice", "consent_confirmed": true,
            "operation_id": "contended-import"
        }),
    );
    assert_eq!(provider.response()["error"]["code"], "resource_busy");
    provider.shutdown();
}

#[test]
fn contended_prepare_can_be_retried_and_detects_a_stale_plan() {
    let temp = TempDir::new().unwrap();
    let store = Store::new(temp.path().join("data"), temp.path().join("cache")).unwrap();
    let mut provider = ProviderProcess::spawn();
    provider.hello("management");
    provider.initialize_management(&temp);
    provider.request(
        "plan",
        "prepare.plan",
        json!({"refresh": false, "allow_network": true}),
    );
    let planned = provider.response();
    let plan_id = planned["result"]["plan_id"].as_str().unwrap().to_owned();
    let accepted = LICENSE_IDS.to_vec();

    let guard = store.begin_mutation().unwrap();
    provider.request(
        "contended",
        "prepare.apply",
        json!({
            "plan_id": plan_id, "accepted_licenses": accepted,
            "operation_id": "contended-prepare"
        }),
    );
    assert_eq!(provider.response()["error"]["code"], "resource_busy");

    let model_root = temp.path().join("data/models").join(APRIL_MODEL_ID);
    std::fs::create_dir_all(model_root.join("versions/corrupt-version")).unwrap();
    std::fs::write(model_root.join("active"), "corrupt-version\n").unwrap();
    drop(guard);
    provider.request(
        "stale",
        "prepare.apply",
        json!({
            "plan_id": plan_id, "accepted_licenses": LICENSE_IDS,
            "operation_id": "stale-prepare"
        }),
    );
    assert_eq!(provider.response()["error"]["code"], "plan_stale");
    provider.request(
        "repair-plan",
        "prepare.plan",
        json!({"refresh": false, "allow_network": true}),
    );
    let repair = provider.response();
    assert_eq!(repair["result"]["licenses"].as_array().unwrap().len(), 2);
    assert_eq!(repair["result"]["actions"][0]["kind"], "download");
    provider.shutdown();
}

/// Selecting a curated voice that isn't installed makes prepare download
/// it, pinned to its size and hash, once its license is accepted.
#[test]
fn prepare_downloads_a_selected_curated_voice_once_its_license_is_accepted() {
    let temp = TempDir::new().unwrap();
    let mut provider = ProviderProcess::spawn();
    provider.hello("management");
    provider.request(
        "init",
        "session.initialize",
        json!({
            "data_dir": temp.path().join("data").to_string_lossy(),
            "cache_dir": temp.path().join("cache").to_string_lossy(),
            "provider_options": {"model": APRIL_MODEL_ID, "voice": "expresso-ex01-default"}
        }),
    );
    assert_eq!(provider.response()["result"]["ready"], true);
    provider.request(
        "plan",
        "prepare.plan",
        json!({"refresh": false, "allow_network": true}),
    );
    let plan = provider.response()["result"].clone();
    let voice = plan["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["artifact"] == "voice:expresso-ex01-default")
        .unwrap()
        .clone();
    assert_eq!(voice["kind"], "download");
    assert_eq!(voice["download_bytes"], 960_044);
    assert_eq!(voice["sha256"].as_str().unwrap().len(), 64);
    assert!(
        plan["licenses"]
            .as_array()
            .unwrap()
            .iter()
            .any(|license| license["id"] == "cc-by-nc-4.0")
    );
    // Accepting the model's disclosures doesn't cover the voice's terms.
    provider.request(
        "apply",
        "prepare.apply",
        json!({
            "plan_id": plan["plan_id"], "accepted_licenses": LICENSE_IDS,
            "operation_id": "voice-unaccepted"
        }),
    );
    assert_eq!(provider.response()["error"]["code"], "license_required");
    provider.shutdown();
}

#[test]
fn shutdown_cancels_an_active_import_and_exits_cleanly() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("large-reference.wav");
    write_reference(&source, 5_000_000);
    let mut provider = ProviderProcess::spawn();
    provider.hello("management");
    provider.initialize_management(&temp);
    provider.request(
        "import",
        "asset.import",
        json!({
            "kind":"voice",
            "source_path": source.to_string_lossy(), "requested_id": "test-voice",
            "consent_confirmed": true, "operation_id": "import-cancel"
        }),
    );
    provider.request("shutdown", "session.shutdown", json!({}));
    let terminal = provider.response();
    assert_eq!(terminal["id"], "import");
    assert_eq!(terminal["error"]["code"], "cancelled");
    let shutdown = provider.response();
    assert_eq!(shutdown["id"], "shutdown");
    assert_eq!(shutdown["result"]["accepted"], true);
    drop(provider.stdin);
    assert!(provider.child.wait().unwrap().success());
    assert!(
        Store::new(temp.path().join("data"), temp.path().join("cache"))
            .unwrap()
            .voice_catalog()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn shutdown_terminal_matches_whether_import_cancel_or_commit_won() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("reference.wav");
    write_reference(&source, 0);
    let mut provider = ProviderProcess::spawn();
    provider.hello("management");
    provider.initialize_management(&temp);
    provider.request(
        "import",
        "asset.import",
        json!({
            "kind":"voice",
            "source_path": source.to_string_lossy(), "requested_id": "race-voice",
            "consent_confirmed": true, "operation_id": "import-race"
        }),
    );
    provider.request("shutdown", "session.shutdown", json!({}));
    let terminal = provider.response();
    assert_eq!(terminal["id"], "import");
    let reported_installed = terminal["result"]["status"] == "installed";
    if !reported_installed {
        assert_eq!(terminal["error"]["code"], "cancelled");
    }
    assert_eq!(provider.response()["result"]["accepted"], true);
    drop(provider.stdin);
    assert!(provider.child.wait().unwrap().success());
    let installed = Store::new(temp.path().join("data"), temp.path().join("cache"))
        .unwrap()
        .voice_catalog()
        .unwrap()
        .iter()
        .any(|voice| voice["id"] == "race-voice");
    assert_eq!(reported_installed, installed);
}

#[test]
fn eof_during_an_active_import_exits_without_publishing_partial_state() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("large-reference.wav");
    write_reference(&source, 5_000_000);
    let mut provider = ProviderProcess::spawn();
    provider.hello("management");
    provider.initialize_management(&temp);
    provider.request(
        "import",
        "asset.import",
        json!({
            "kind":"voice",
            "source_path": source.to_string_lossy(), "requested_id": "test-voice",
            "consent_confirmed": true, "operation_id": "import-eof"
        }),
    );
    drop(provider.stdin);
    assert!(provider.child.wait().unwrap().success());
    assert!(
        Store::new(temp.path().join("data"), temp.path().join("cache"))
            .unwrap()
            .voice_catalog()
            .unwrap()
            .is_empty()
    );
}
