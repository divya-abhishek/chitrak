//! The `doctor` command, run the way a user runs it.
use std::process::Command;

#[test]
fn doctor_saves_a_complete_report() {
    let dir = std::env::temp_dir().join(format!("doctor-test-{}", std::process::id()));
    let out = Command::new(env!("CARGO_BIN_EXE_chitrak"))
        .args(["doctor", "--out"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(dir.join("doctor.json")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&text).unwrap();
    let devices = r["devices"].as_array().unwrap();
    assert!(!devices.is_empty());
    for d in devices {
        assert!(d["name"].is_string() && d["backend"].is_string() && d["driver"].is_string());
        if d["not_used_because"].is_string() {
            // Reported, but it may fail: another path must reach the same GPU.
            let same =
                |o: &&serde_json::Value| o["name"] == d["name"] && o["not_used_because"].is_null();
            assert!(
                devices.iter().any(|o| same(&o)),
                "no usable path to {}",
                d["name"]
            );
            continue;
        }
        assert_eq!(d["picture"]["status"], "works", "{d}");
        assert_eq!(d["closes_cleanly"], true, "{d}");
        assert!(dir.join(d["picture"]["file"].as_str().unwrap()).is_file());
        let rq = d["ray_query"]["status"].as_str().unwrap();
        assert!(["works", "fails", "not offered"].contains(&rq), "{rq}");
    }
    assert_eq!(r["renderer_2d"]["status"], "works");
    assert_eq!(
        r["h264_encoder"]["status"],
        if cfg!(windows) { "works" } else { "fails" }
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
