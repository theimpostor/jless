use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use tempfile::tempdir;

fn jless() -> Command {
    Command::new(env!("CARGO_BIN_EXE_jless"))
}

#[test]
fn redirected_directory_output_is_sorted_and_recursive() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("z/empty")).unwrap();
    fs::write(root.join("z/.data.JSON"), r#"{"n":42,"s":[true,null]}"#).unwrap();
    fs::write(root.join("a.jsonl"), "1\r\n\n{\"id\":2}\nfalse").unwrap();
    fs::write(root.join("b.JSONL"), "[]\n").unwrap();
    fs::write(root.join("empty.jsonl"), "").unwrap();
    fs::write(root.join("a\n\"\\☀.json"), r#""hi""#).unwrap();
    fs::write(root.join("plain.txt"), "private").unwrap();
    symlink("..", root.join("z/loop")).unwrap();
    symlink("plain.txt", root.join("link.json")).unwrap();

    let output = jless().arg(root).output().unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("{\n  \"z\": {"));
    let data: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        data,
        json!({
            "z": {"empty": {}, ".data.JSON": {"n":42,"s":[true,null]}, "loop":"<symlink>"},
            "a.jsonl": [1, {"id":2}, false],
            "b.JSONL": [[]],
            "empty.jsonl": [],
            "a\n\"\\☀.json": "hi",
            "plain.txt": "<file>",
            "link.json": "<symlink>"
        })
    );
}

#[test]
fn errors_do_not_hide_other_files_or_records() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("bad.json"), "1, \"injected\": 42").unwrap();
    fs::write(root.join("binary.json"), [0xff, 0xfe]).unwrap();
    fs::write(root.join("events.jsonl"), "true\n\ninvalid\n123\n").unwrap();
    fs::write(
        root.join("good.json"),
        r#"{"x":123456789012345678901234567890,"x":2e-12}"#,
    )
    .unwrap();
    let output = jless().arg(root).output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("\"x\": 123456789012345678901234567890,"));
    assert!(text.contains("\"x\": 2e-12"));
    let data: Value = serde_json::from_str(&text).unwrap();
    assert!(data.get("injected").is_none());
    for key in ["bad.json", "binary.json"] {
        assert!(data[key].as_str().unwrap().starts_with("<error:"));
    }
    assert_eq!(data["events.jsonl"][0], true);
    assert!(data["events.jsonl"][1].as_str().unwrap().contains("line 3"));
    assert_eq!(data["events.jsonl"][2], 123);
}

#[test]
fn files_and_stdin_retain_their_original_formats() {
    let dir = tempdir().unwrap();
    let yaml = dir.path().join("data.yaml");
    fs::write(&yaml, "key: [a, b]\n").unwrap();
    assert_eq!(
        jless().arg(&yaml).output().unwrap().stdout,
        b"key: [a, b]\n"
    );
    assert!(
        !jless()
            .arg("--json")
            .arg(&yaml)
            .output()
            .unwrap()
            .status
            .success()
    );
    let file = dir.path().join("records.jsonl");
    let input = b"{\"key\":1}\nfalse\n";
    let expected = b"{\n  \"key\": 1\n}\nfalse\n";
    fs::write(&file, input).unwrap();
    assert_eq!(jless().arg(&file).output().unwrap().stdout, expected);
    for args in [vec![], vec!["-"]] {
        let mut child = jless()
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, expected);
    }
}
