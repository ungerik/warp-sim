//! End-to-end tests for the agent-oriented CLI subcommands (`schema`,
//! `preset`, `inspect`, `batch`, `diff`, `mcp`) and fast `render` flags
//! (`--gpu-only`, `--set`, `--width`/`--height`/`--samples`, `--json`, `-`
//! stdin, `preset:<name>`).

mod common;

use std::io::Write;
use std::process::Stdio;

use common::{TempDir, fixture, warp_sim};
use serde_json::{Value, json};

#[test]
fn schema_and_preset_commands_output_valid_json() {
    let out = warp_sim().arg("schema").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let schema: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(schema["schema_version"], 1);
    assert!(schema["entities"]["warp_bubble"].is_object());
    assert!(schema["gr_overlay_fields"].as_array().unwrap().len() >= 10);
    assert_eq!(schema["top_level_fields"]["sky"]["required"], false);

    let list_out = warp_sim().arg("preset").output().unwrap();
    assert!(list_out.status.success(), "{list_out:?}");
    let presets: Value = serde_json::from_slice(&list_out.stdout).unwrap();
    assert!(
        presets
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "papoose")
    );

    let patched = warp_sim()
        .args([
            "preset",
            "warp-bubble",
            "--set",
            "entities[bubble].clock_rate=0.25",
            "--set",
            "entities[bubble].shape=heart",
        ])
        .output()
        .unwrap();
    assert!(patched.status.success(), "{patched:?}");
    let val: Value = serde_json::from_slice(&patched.stdout).unwrap();
    assert_eq!(val["entities"][0]["clock_rate"], 0.25);
    assert_eq!(val["entities"][0]["shape"], "heart");
}

#[test]
fn validate_supports_presets_patches_json_and_exact_exit_codes() {
    let ok = warp_sim()
        .args([
            "validate",
            "preset:warp-bubble",
            "--set",
            "entities[bubble].clock_rate=0.4",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(ok.status.code(), Some(0), "{ok:?}");
    let report: Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(report["valid"], true);
    assert_eq!(report["metric_kind"], "flat_slice");

    let bad = warp_sim()
        .args([
            "validate",
            "preset:warp-bubble",
            "--set",
            "entities[bubble].clock_rate=-0.5",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2), "{bad:?}");
    let bad_report: Value = serde_json::from_slice(&bad.stdout).unwrap();
    assert_eq!(bad_report["valid"], false);
    assert!(!bad_report["issues"].as_array().unwrap().is_empty());

    // Missing file with --json must still exit 1 (runtime I/O error), not 2.
    let missing = warp_sim()
        .args(["validate", "/nonexistent/warp-sim-missing.json", "--json"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1), "{missing:?}");
}

#[test]
fn render_reads_stdin_writes_standard_probes_and_emits_null_drift() {
    let dir = TempDir::new("agent-stdin-render");
    let png = dir.path().join("out.png");
    let probes = dir.path().join("out.probes.json");
    let scene_text = std::fs::read_to_string(fixture("minkowski.json")).unwrap();

    let mut child = warp_sim()
        .args([
            "render",
            "-",
            "--oracle-only",
            "--width",
            "16",
            "--height",
            "12",
            "--fov",
            "60",
            "--json",
            "-o",
        ])
        .arg(&png)
        .arg("--probes")
        .arg(&probes)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(scene_text.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(png.is_file());
    let summary: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(summary["width"], 16);
    assert_eq!(summary["height"], 12);
    assert_eq!(summary["oracle_diagnostics"]["classes"]["sky"], 192);
    assert_eq!(
        summary["oracle_diagnostics"]["null_drift"]["sample_count"],
        192
    );

    // Probe dump must follow the exact `output::probe_dump_bytes` schema.
    let dump: Value = serde_json::from_slice(&std::fs::read(&probes).unwrap()).unwrap();
    assert!(dump["settings"].is_object());
    assert!(dump["probes"][0]["px"].is_u64());
    assert!(dump["probes"][0]["class"].is_string());
}

#[test]
fn inspect_emits_physics_slice_and_geodesic_pngs() {
    let dir = TempDir::new("agent-inspect");
    let slice_png = dir.path().join("clock.png");
    let geo_png = dir.path().join("geo.png");

    let out = warp_sim()
        .args([
            "inspect",
            "preset:warp-bubble",
            "--grid-n",
            "5",
            "--slice",
            "clock_rate",
            "--plane",
            "xy",
            "--size",
            "16",
            "--slice-png",
        ])
        .arg(&slice_png)
        .args(["--geodesics", "--ray-count", "5", "--geodesics-png"])
        .arg(&geo_png)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["metric_kind"], "flat_slice");
    assert!(
        report["mode_a"]["exotic_budget"]["valid_cells"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(report["slice"]["min_value"].as_f64().unwrap() < 0.6);
    assert_eq!(
        report["geodesics"]["null_rays"].as_array().unwrap().len(),
        5
    );
    assert_eq!(
        &std::fs::read(&slice_png).unwrap()[..8],
        b"\x89PNG\r\n\x1a\n"
    );
    assert_eq!(&std::fs::read(&geo_png).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
}

#[test]
fn batch_renders_variants_contact_sheet_and_nonzero_exit_on_failure() {
    let dir = TempDir::new("agent-batch");
    let sheet = dir.path().join("sheet.png");
    let out_dir = dir.path().join("frames");

    let spec = json!({
        "preset": "minkowski",
        "camera": { "width": 16, "height": 12 },
        "variants": [
            { "label": "v1", "camera": { "vertical_fov_deg": 40.0 } },
            { "label": "v2", "camera": { "vertical_fov_deg": 80.0 } }
        ]
    });

    let mut child = warp_sim()
        .args(["batch", "-", "--oracle-only", "--output-dir"])
        .arg(&out_dir)
        .arg("--contact-sheet")
        .arg(&sheet)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(spec.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["failed_count"], 0);
    assert_eq!(report["variants"].as_array().unwrap().len(), 2);
    assert!(out_dir.join("v1.png").is_file());
    assert!(out_dir.join("v2.png").is_file());
    assert_eq!(&std::fs::read(&sheet).unwrap()[..8], b"\x89PNG\r\n\x1a\n");

    // A batch containing a failing variant must exit non-zero (1) while still writing JSON.
    let bad_spec = json!({
        "preset": "warp-bubble",
        "variants": [
            { "label": "bad", "patches": { "entities[bubble].clock_rate": -1.0 } }
        ]
    });
    let mut bad_child = warp_sim()
        .args(["batch", "-", "--oracle-only"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    bad_child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(bad_spec.to_string().as_bytes())
        .unwrap();
    let bad_out = bad_child.wait_with_output().unwrap();
    assert_eq!(bad_out.status.code(), Some(1), "{bad_out:?}");
    let bad_report: Value = serde_json::from_slice(&bad_out.stdout).unwrap();
    assert_eq!(bad_report["failed_count"], 1);
}

#[test]
fn mcp_stdio_subcommand_serves_tools_and_resources() {
    let requests = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"cli-test","version":"1"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"warp-sim://presets"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"validate_scene","arguments":{"preset":"warp-bubble"}}}"#,
        "\n"
    );

    let mut child = warp_sim()
        .args(["mcp", "--no-gpu"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(requests.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    let responses: Vec<Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(responses.len(), 4);
    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "warp-sim");
    assert_eq!(
        responses[1]["result"]["tools"].as_array().unwrap().len(),
        11
    );
    assert!(
        responses[2]["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("papoose")
    );
    assert_eq!(responses[3]["result"]["isError"], false);
}

/// Sends one HTTP/1.1 request and reads the response until the server closes.
fn http_exchange(addr: std::net::SocketAddr, request: &str) -> String {
    use std::io::Read;
    let mut stream = std::net::TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(60)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn post_mcp(addr: std::net::SocketAddr, origin: Option<&str>, body: &Value) -> String {
    let body = body.to_string();
    let origin = origin.map_or(String::new(), |o| format!("Origin: {o}\r\n"));
    http_exchange(
        addr,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\n{origin}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    )
}

fn json_body(response: &str) -> Value {
    let (_, body) = response.split_once("\r\n\r\n").expect(response);
    serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {response}"))
}

/// Kills the server child when a test assertion fails part-way.
struct KillOnDrop(std::process::Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// `warp-sim mcp --http` is how a long-lived agent session talks to one warm
// engine. This drives the real binary over TCP: it must come up on the
// requested loopback port, answer `/health`, run the MCP handshake and a
// render that writes a PNG and returns it inline, and still refuse a
// cross-origin page, since the server has no authentication.
// Value: protects=the mcp --http subcommand wiring (flag parsing, bind, request loop, tool dispatch, file output) end to end; fails_when=--http is ignored, binds elsewhere, or the HTTP loop stops after one request; why_new=HTTP was only tested in-process and the CLI only over stdio; seam=--no-gpu so the render is the CPU oracle; no_claim=concurrent clients or GPU renders over HTTP
#[test]
fn mcp_http_subcommand_serves_a_full_session_on_loopback() {
    let dir = TempDir::new("mcp-http");
    let png = dir.path().join("view.png");

    // Ask the OS for a free port, then hand it to the server. Another process
    // could take it in between; then the server exits and we try again.
    let (mut server, addr) = (0..5)
        .find_map(|_| {
            let addr = std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap();
            let mut server = KillOnDrop(
                warp_sim()
                    .args(["mcp", "--no-gpu", "--http", &addr.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            for _ in 0..200 {
                if server.0.try_wait().unwrap().is_some() {
                    return None;
                }
                if std::net::TcpStream::connect(addr).is_ok() {
                    return Some((server, addr));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("warp-sim mcp --http did not listen on {addr} within 10 s");
        })
        .expect("no free loopback port for the MCP server");

    let health = http_exchange(addr, "GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(health.starts_with("HTTP/1.1 200 OK"), "{health}");
    assert_eq!(json_body(&health)["gpu_available"], false, "{health}");

    let init = post_mcp(
        addr,
        None,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-03-26","capabilities":{},
            "clientInfo":{"name":"http-test","version":"1"}}}),
    );
    assert!(init.starts_with("HTTP/1.1 200 OK"), "{init}");
    assert_eq!(json_body(&init)["result"]["serverInfo"]["name"], "warp-sim");

    // A page served from localhost (a dev server) may call it; the origin is
    // echoed back, never `*`.
    let render = post_mcp(
        addr,
        Some("http://localhost:5173"),
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
            "name":"render_scene","arguments":{
                "preset":"minkowski","width":12,"height":8,"mode":"oracle",
                "output_path": png}}}),
    );
    assert!(render.starts_with("HTTP/1.1 200 OK"), "{render}");
    assert!(
        render.contains("Access-Control-Allow-Origin: http://localhost:5173\r\n"),
        "{render}"
    );
    let result = &json_body(&render)["result"];
    assert_eq!(result["isError"], false, "{result}");
    let content = result["content"].as_array().unwrap();
    assert!(
        content
            .iter()
            .any(|c| c["type"] == "image" && c["mimeType"] == "image/png"),
        "{result}"
    );
    let written = std::fs::read(&png).unwrap();
    assert_eq!(&written[..8], b"\x89PNG\r\n\x1a\n");

    let foreign = post_mcp(
        addr,
        Some("https://evil.example"),
        &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
            "name":"server_status","arguments":{}}}),
    );
    assert!(foreign.starts_with("HTTP/1.1 403 Forbidden"), "{foreign}");

    // The server is still up after all of that.
    assert!(server.0.try_wait().unwrap().is_none());
    let again = http_exchange(addr, "GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(again.starts_with("HTTP/1.1 200 OK"), "{again}");
}

#[test]
fn gpu_only_and_diff_work_on_real_gpu_including_desert_spacetime() {
    if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set WARP_GPU_TESTS=1 to run the GPU tests");
        return;
    }
    let dir = TempDir::new("agent-gpu");
    let png = dir.path().join("s4.png");
    let out = warp_sim()
        .args([
            "render",
            "preset:papoose",
            "--gpu-only",
            "--width",
            "160",
            "--height",
            "90",
            "--samples",
            "1",
            "--compare-flat",
            "--json",
            "-o",
        ])
        .arg(&png)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(&std::fs::read(&png).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    let summary: Value = serde_json::from_slice(&out.stdout).unwrap();
    let diag = &summary["gpu_diagnostics"];
    assert_eq!(diag["failure_pixels"], 0);
    assert!(diag["classes"]["hull"].as_u64().unwrap() > 0);
    assert!(diag["null_drift"]["sample_count"].as_u64().unwrap() > 0);
    assert!(
        !summary["honesty"]["gpu_only_layers"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        diag["hull_visible_fraction_vs_flat"].as_f64().unwrap() > 1.0,
        "expected magnifying lens at clock_rate=0.3, got {diag}"
    );

    // Diff on Schwarzschild tiny
    let heat = dir.path().join("heat.png");
    let diff_out = warp_sim()
        .args(["diff", "preset:schwarzschild-tiny", "--heatmap"])
        .arg(&heat)
        .output()
        .unwrap();
    assert!(diff_out.status.success(), "{diff_out:?}");
    let diff_json: Value = serde_json::from_slice(&diff_out.stdout).unwrap();
    assert_eq!(diff_json["accepted"], true, "{diff_json}");
    assert_eq!(&std::fs::read(&heat).unwrap()[..8], b"\x89PNG\r\n\x1a\n");

    // Diff on Papoose S4 desert must compare the spacetime against the numbered
    // grid sky (using gpu_job_for), NOT fail with ground/hull ClassFlips!
    let s4_diff = warp_sim()
        .args(["diff", "preset:papoose", "--width", "32", "--height", "18"])
        .output()
        .unwrap();
    assert!(s4_diff.status.success(), "{s4_diff:?}");
    let s4_json: Value = serde_json::from_slice(&s4_diff.stdout).unwrap();
    assert_eq!(
        s4_json["accepted"], true,
        "papoose spacetime diff failed: {s4_json}"
    );
    assert!(s4_json["note"].as_str().unwrap().contains("GPU-only"));
}

// Agents and scripts branch on the exit code: 64 means "fix your arguments",
// 2 means "the scene is physically invalid" (stderr names the entity path to
// fix), 1 means a runtime failure. Every agent subcommand must keep those
// apart, and a rejected render must not leave a partial PNG behind.
// Value: protects=agent subcommands exit 64 for bad --set/preset/field/flags/batch JSON, 2 with entity path, 1 for missing file; fails_when=EngineError::Usage mapped to 1 or 2, or issues lose paths; why_new=only validate's 0/2/1 were tested; seam=none; no_claim=GPU-path exit codes
#[test]
fn agent_subcommands_keep_usage_invalid_scene_and_runtime_exit_codes_apart() {
    let dir = TempDir::new("agent-exit-codes");
    let png = dir.path().join("never.png");
    let usage_cases: Vec<Vec<String>> = vec![
        vec![
            "validate",
            "preset:warp-bubble",
            "--set",
            "entities[ghost].speed=1",
        ],
        vec!["validate", "preset:warp-bubble", "--set", "no-equals-sign"],
        vec!["validate", "preset:no-such-preset"],
        vec!["validate", "preset:warp-bubble", "--camera-pos", "1,2"],
        vec!["inspect", "preset:warp-bubble", "--slice", "curvature"],
        vec!["inspect", "preset:warp-bubble", "--plane", "xw"],
        vec!["preset", "warp-bubble", "--set", "entities[9].speed=1"],
        vec!["render", "preset:minkowski", "--gpu-only", "--oracle-only"],
        vec!["render", "preset:minkowski", "--samples", "0"],
        vec!["mcp", "--warmup", "shaders"],
    ]
    .into_iter()
    .map(|args| args.into_iter().map(str::to_owned).collect())
    .collect();
    for args in &usage_cases {
        let out = common::run(warp_sim().args(args));
        common::assert_exit(&out, 64);
        assert!(
            !common::stderr(&out).is_empty(),
            "{args:?} printed no error"
        );
    }

    // A rejected patch fails before rendering and writes no image.
    let out = common::run(
        warp_sim()
            .args([
                "render",
                "preset:minkowski",
                "--oracle-only",
                "--set",
                "entities[0",
                "-o",
            ])
            .arg(&png),
    );
    common::assert_exit(&out, 64);
    assert!(!png.exists());

    // Batch specs that are not valid batch JSON are usage errors too.
    for spec in ["{not json", r#"{"preset":"minkowski"}"#] {
        let mut child = warp_sim()
            .args(["batch", "-", "--oracle-only"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(spec.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        common::assert_exit(&out, 64);
    }

    // A physically invalid patched value is exit 2 and names the entity path.
    let invalid = common::run(warp_sim().args([
        "validate",
        "preset:warp-bubble",
        "--set",
        "entities[bubble].radius=-3",
    ]));
    common::assert_exit(&invalid, 2);
    assert!(
        common::stderr(&invalid).contains("entities[0] (bubble).radius"),
        "{}",
        common::stderr(&invalid)
    );

    // An unreadable batch spec is a runtime I/O failure.
    let missing = common::run(
        warp_sim()
            .args(["batch"])
            .arg(dir.path().join("missing.json")),
    );
    common::assert_exit(&missing, 1);
}

// The agent flags switch `render` onto the engine path, which must keep the
// tiled render's output rules: an output path that names the scene (or any
// other output) is refused before anything is written, the probe dump beside
// the PNG always comes from the same run, and the tiled render's checkpoint
// flags are refused rather than silently ignored. Batch specs follow the same
// rule: a misspelled variant key or two variants writing one file is a usage
// error, not a silently wrong or overwritten image.
// Value: protects=fast render and batch never overwrite the scene or each other's PNG and reject misspelled variant keys; fails_when=ensure_distinct, deny_unknown_fields or the collision check is dropped; why_new=exit-code test covers parse errors only; seam=none; no_claim=stale GPU column removal (needs a GPU run)
#[test]
fn fast_render_and_batch_never_overwrite_inputs_or_each_other() {
    let dir = TempDir::new("agent-output-guards");
    let scene = dir.path().join("scene.json");
    let preset = common::run(warp_sim().args(["preset", "minkowski"]));
    common::assert_exit(&preset, 0);
    std::fs::write(&scene, &preset.stdout).unwrap();

    let fast = ["--json", "--oracle-only", "--width", "16", "--height", "9"];
    let clobber = common::run(
        warp_sim()
            .arg("render")
            .arg(&scene)
            .args(fast)
            .arg("-o")
            .arg(&scene),
    );
    common::assert_exit(&clobber, 64);
    assert!(
        common::stderr(&clobber).contains("the scene and the PNG"),
        "{}",
        common::stderr(&clobber)
    );
    assert_eq!(std::fs::read(&scene).unwrap(), preset.stdout);

    let png = dir.path().join("out.png");
    let ok = common::run(
        warp_sim()
            .arg("render")
            .arg(&scene)
            .args(fast)
            .arg("-o")
            .arg(&png),
    );
    common::assert_exit(&ok, 0);
    let dump: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("out.probes.json")).unwrap())
            .unwrap();
    let report: Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(dump["revision"], report["revision"]);

    let checkpoint = common::run(
        warp_sim()
            .arg("render")
            .arg(&scene)
            .args(fast)
            .args(["--no-resume", "-o"])
            .arg(&png),
    );
    common::assert_exit(&checkpoint, 64);

    let out_dir = dir.path().join("variants");
    for (spec, needle) in [
        (
            json!({"preset": "minkowski", "variants": [{"label": "a", "patch": {"camera.width": 8}}]}),
            "unknown field `patch`",
        ),
        (
            json!({"preset": "minkowski", "output_dir": out_dir, "variants": [{"label": "a b"}, {"label": "a/b"}]}),
            "would both write",
        ),
    ] {
        let path = dir.path().join("batch.json");
        std::fs::write(&path, spec.to_string()).unwrap();
        let out = common::run(warp_sim().arg("batch").arg(&path).args([
            "--oracle-only",
            "--width",
            "16",
            "--height",
            "9",
        ]));
        common::assert_exit(&out, 64);
        assert!(
            common::stderr(&out).contains(needle),
            "{}",
            common::stderr(&out)
        );
    }
    assert!(!out_dir.exists());
}
