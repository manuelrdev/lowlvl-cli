// SPDX-License-Identifier: Apache-2.0
//! Integration tests that drive the engine against `examples/fake_tool.rs`
//! (built automatically by `cargo test`).

use lowlvl_engine::arduino_cli::{ArduinoCli, CompileRequest};
use lowlvl_engine::proc::{ProcError, ProcEvent, ToolCommand};
use std::path::PathBuf;
use std::time::Duration;

fn fake_tool() -> PathBuf {
    let exe = std::env::current_exe().expect("current exe");
    let name = format!("fake_tool{}", std::env::consts::EXE_SUFFIX);
    // Works with both the classic (`target/<profile>/deps/`) and the newer
    // (`target/<profile>/build/<pkg>/<hash>/out/`) layouts: examples are
    // uplifted to `target/<profile>/examples/`.
    exe.ancestors()
        .map(|dir| dir.join("examples").join(&name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| {
            panic!(
                "{name} not found near {}: run the full `cargo test` so examples are built",
                exe.display()
            )
        })
}

#[tokio::test]
async fn run_captures_output_and_exit_code() {
    let out = ToolCommand::new(fake_tool())
        .arg("fail")
        .run()
        .await
        .unwrap();
    assert_eq!(out.code, Some(3));
    assert!(out.stderr_lossy().contains("something went wrong"));

    let out = ToolCommand::new(fake_tool())
        .args(["echo-args", "a b", "; rm -rf /", "$(whoami)"])
        .run()
        .await
        .unwrap();
    // Arguments arrive verbatim: no shell ever interprets them.
    assert_eq!(out.stdout_lossy().trim(), "a b|; rm -rf /|$(whoami)");
}

#[tokio::test]
async fn timeout_kills_child() {
    let err = ToolCommand::new(fake_tool())
        .arg("sleep")
        .timeout(Duration::from_millis(300))
        .run()
        .await
        .unwrap_err();
    assert!(matches!(err, ProcError::Timeout { .. }));
}

#[tokio::test]
async fn stream_delivers_lines_then_exit() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let cmd = ToolCommand::new(fake_tool()).args(["lines", "500"]);
    let handle = tokio::spawn(async move { cmd.stream(tx).await });
    let mut stdout = 0;
    let mut stderr = Vec::new();
    let mut exit = None;
    while let Some(ev) = rx.recv().await {
        match ev {
            ProcEvent::Stdout(_) => stdout += 1,
            ProcEvent::Stderr(l) => stderr.push(l),
            ProcEvent::Exited(c) => exit = Some(c),
        }
    }
    assert_eq!(stdout, 500);
    assert_eq!(stderr, vec!["done"]);
    assert_eq!(exit, Some(Some(0)));
    assert_eq!(handle.await.unwrap().unwrap(), Some(0));
}

#[tokio::test]
async fn arduino_cli_wrapper_end_to_end() {
    let cli = ArduinoCli::new(fake_tool());
    assert_eq!(cli.version().await.unwrap(), "1.1.1");
    let ports = cli.board_list().await.unwrap();
    assert_eq!(ports[0].boards[0].fqbn, "arduino:avr:uno");
    cli.core_install("arduino:avr").await.unwrap();
    assert!(cli.core_install("--evil").await.is_err());

    let req = CompileRequest {
        sketch_dir: "/s/blink".into(),
        fqbn: "arduino:avr:uno".into(),
        ..Default::default()
    };
    let res = cli.compile(&req).await.unwrap();
    assert!(!res.success);
    let d = &res.diagnostics.items()[0];
    assert_eq!(d.location(), "blink.ino:42:15");
    assert_eq!(d.message, "expected ';' before 'digitalWrite'");
    assert_eq!(d.context.as_deref(), Some("In function 'void loop()'"));
}
