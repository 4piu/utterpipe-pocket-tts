//! Protocol major 2 over a real provider process, without the model: hello
//! negotiation, slot grants, the management slot, and session ends.
//! Synthesis under v2 is covered by `utterpipe-conformance --major 2`
//! against an installed model (see docs/SPEC.md).

use std::{
    io::{Read, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tempfile::TempDir;
use utterpipe_pocket_tts::xn_bundle::APRIL_MODEL_ID;

const CONTROL: u8 = 0x01;
const DATA: u8 = 0x02;

struct Provider {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
}

impl Provider {
    fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_utterpipe-pocket-tts"))
            .args(["protocol", "--stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn Pocket provider");
        Self {
            stdin: child.stdin.take().unwrap(),
            stdout: child.stdout.take().unwrap(),
            child,
        }
    }

    /// The hello exchange, in UTP1 framing whatever the major.
    fn hello(&mut self, versions: &[u64], session: &str, extensions: Value) -> Value {
        let payload = serde_json::to_vec(&json!({
            "kind":"request", "id":"hello", "method":"protocol.hello",
            "params":{
                "protocol":"utterpipe.tts",
                "versions":versions,
                "expected_provider":"pocket-tts",
                "session":session,
                "host":{"name":"provider-test", "version":"0.1.0"},
                "utterance_schema_profiles":["utterpipe.utterance-options/1"],
                "extensions":extensions
            }
        }))
        .unwrap();
        let mut header = [0_u8; 12];
        header[..4].copy_from_slice(b"UTP1");
        header[4] = CONTROL;
        header[8..].copy_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
        self.stdin.write_all(&header).unwrap();
        self.stdin.write_all(&payload).unwrap();
        self.stdin.flush().unwrap();
        let mut header = [0_u8; 12];
        self.stdout.read_exact(&mut header).unwrap();
        assert_eq!(&header[..5], b"UTP1\x01");
        let mut payload = vec![0_u8; u32::from_be_bytes(header[8..].try_into().unwrap()) as usize];
        self.stdout.read_exact(&mut payload).unwrap();
        serde_json::from_slice(&payload).unwrap()
    }

    fn v2_hello(&mut self, session: &str) {
        let hello = self.hello(&[2, 1], session, json!([]));
        assert_eq!(hello["result"]["version"], 2, "{hello}");
    }

    fn send(&mut self, kind: u8, flags: u8, stream: u32, payload: &[u8]) {
        let mut header = [0_u8; 16];
        header[..4].copy_from_slice(b"UTP2");
        header[4] = kind;
        header[5] = flags;
        header[8..12].copy_from_slice(&stream.to_be_bytes());
        header[12..].copy_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
        self.stdin.write_all(&header).unwrap();
        self.stdin.write_all(payload).unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, id: &str, method: &str, params: Value) {
        let payload = serde_json::to_vec(&json!({
            "kind":"request", "id":id, "method":method, "params":params
        }))
        .unwrap();
        self.send(CONTROL, 0, 0, &payload);
    }

    fn control(&mut self) -> Value {
        let mut header = [0_u8; 16];
        self.stdout.read_exact(&mut header).unwrap();
        assert_eq!(&header[..5], b"UTP2\x01", "a UTP2 control frame");
        let mut payload = vec![0_u8; u32::from_be_bytes(header[12..].try_into().unwrap()) as usize];
        self.stdout.read_exact(&mut payload).unwrap();
        serde_json::from_slice(&payload).unwrap()
    }

    fn call(&mut self, id: &str, method: &str, params: Value) -> Value {
        self.request(id, method, params);
        let response = self.control();
        assert_eq!(response["id"], id);
        response
    }

    /// The process must exit on its own: stdin stays open (v1 §16).
    fn exits(mut self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                drop(self.stdin);
                return status.success();
            }
            assert!(Instant::now() < deadline, "provider kept running");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn shutdown(mut self) {
        let response = self.call("shutdown", "session.shutdown", json!({}));
        assert_eq!(response["result"]["accepted"], true);
        assert!(self.exits());
    }
}

fn roots(temp: &TempDir) -> Value {
    json!({
        "data_dir": temp.path().join("data").to_string_lossy(),
        "cache_dir": temp.path().join("cache").to_string_lossy(),
    })
}

fn with(mut base: Value, extra: Value) -> Value {
    for (key, value) in extra.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

#[test]
fn hello_picks_the_first_offered_major_this_provider_implements() {
    let mut v2 = Provider::spawn();
    let hello = v2.hello(&[3, 2, 1], "inspect", json!([]));
    assert_eq!(hello["result"]["version"], 2);
    assert_eq!(hello["result"]["framing"], "UTP2");
    assert_eq!(
        hello["result"]["max_slots"],
        json!({"synthesis": 4, "management": 1})
    );
    assert_eq!(hello["result"]["required_extensions"], json!([]));
    v2.shutdown();

    // A host that offers [1, 2] prefers v1, and v1 framing stays.
    let mut v1 = Provider::spawn();
    let hello = v1.hello(&[1, 2], "inspect", json!([]));
    assert_eq!(hello["result"]["version"], 1);
    assert_eq!(hello["result"]["framing"], "UTP1");
    assert!(hello["result"].get("max_slots").is_none());
}

#[test]
fn a_required_extension_fails_the_hello_and_a_retry_can_succeed() {
    let mut provider = Provider::spawn();
    let hello = provider.hello(
        &[2],
        "inspect",
        json!([{"name":"x-example.thing", "versions":[1], "required":true}]),
    );
    assert_eq!(hello["error"]["code"], "unsupported_extension");
    // Optional offers are simply not taken.
    let hello = provider.hello(
        &[2],
        "inspect",
        json!([{"name":"x-example.thing", "versions":[1]}]),
    );
    assert_eq!(hello["result"]["extensions"], json!([]));
    provider.shutdown();
}

#[test]
fn inspect_sessions_refuse_initialization_and_session_methods() {
    let mut provider = Provider::spawn();
    provider.v2_hello("inspect");
    let response = provider.call("init", "session.initialize", json!({}));
    assert_eq!(response["error"]["code"], "wrong_session");
    let response = provider.call("health", "runtime.health", json!({}));
    assert_eq!(response["error"]["code"], "wrong_session");
    let response = provider.call("odd", "no.such.method", json!({}));
    assert_eq!(response["error"]["code"], "method_not_supported");
    let response = provider.call("again", "protocol.hello", json!({}));
    assert_eq!(response["error"]["code"], "invalid_state");
    provider.shutdown();
}

#[test]
fn management_grants_one_slot_and_serves_catalogs() {
    let temp = TempDir::new().unwrap();
    let mut provider = Provider::spawn();
    provider.v2_hello("management");
    let response = provider.call(
        "early",
        "catalog.items",
        json!({"catalog_id":"models", "scope":"all", "refresh":false, "limit":10}),
    );
    assert_eq!(response["error"]["code"], "invalid_state");
    // Only the management class exists in a management session.
    let response = provider.call(
        "wrong-class",
        "session.initialize",
        with(
            roots(&temp),
            json!({"provider_options":{}, "slots":{"synthesis":1}}),
        ),
    );
    assert_eq!(response["error"]["code"], "invalid_message");
    let response = provider.call(
        "init",
        "session.initialize",
        with(
            roots(&temp),
            json!({"provider_options":{}, "slots":{"management":3}}),
        ),
    );
    assert_eq!(
        response["result"],
        json!({"ready": true, "slots": {"management": 1}})
    );
    let response = provider.call(
        "models",
        "catalog.items",
        json!({"catalog_id":"models", "scope":"all", "refresh":false, "limit":10}),
    );
    assert_eq!(
        response["result"]["items"][0]["provider_options_patch"],
        json!({"model": APRIL_MODEL_ID})
    );
    let response = provider.call("synth", "synthesis.start", json!({}));
    assert_eq!(response["error"]["code"], "wrong_session");
    provider.shutdown();
}

#[test]
fn runtime_initialization_checks_the_window_before_loading_anything() {
    let temp = TempDir::new().unwrap();
    let mut provider = Provider::spawn();
    provider.v2_hello("runtime");
    let runtime = with(
        roots(&temp),
        json!({
            "provider_options": {"model": APRIL_MODEL_ID, "voice": "nobody"},
            "limits": {"max_text_code_points": 1000, "max_audio_bytes": 10_000_000, "synthesis_timeout_ms": 10_000},
            "accepted_audio_deliveries": [{"mode":"incremental", "format":"audio/pcm;codec=pcm_s16le"}]
        }),
    );
    let response = provider.call(
        "small-window",
        "session.initialize",
        with(
            runtime.clone(),
            json!({"initial_stream_window_bytes": 1024}),
        ),
    );
    assert_eq!(response["error"]["code"], "invalid_message");
    // No model is installed in the empty roots.
    let response = provider.call("init", "session.initialize", runtime);
    assert!(response.get("error").is_some(), "{response}");
    let response = provider.call("synth", "synthesis.start", json!({}));
    assert_eq!(response["error"]["code"], "invalid_state");
    provider.shutdown();
}

#[test]
fn host_data_frames_and_reused_framing_are_fatal() {
    let mut provider = Provider::spawn();
    provider.v2_hello("inspect");
    provider.send(DATA, 0, 2, b"audio");
    assert!(!provider.exits());

    // UTP1 after a v2 hello is fatal too.
    let mut provider = Provider::spawn();
    provider.v2_hello("inspect");
    let payload = br#"{"kind":"request","id":"x","method":"runtime.health","params":{}}"#;
    let mut header = [0_u8; 12];
    header[..4].copy_from_slice(b"UTP1");
    header[4] = CONTROL;
    header[8..].copy_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
    provider.stdin.write_all(&header).unwrap();
    provider.stdin.write_all(payload).unwrap();
    provider.stdin.write_all(&[0; 4]).unwrap();
    provider.stdin.flush().unwrap();
    assert!(!provider.exits());
}
