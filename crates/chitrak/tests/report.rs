//! `chitrak report`: one file about this PC that can be passed on.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("report")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn report(out: &Path) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_chitrak"));
    c.arg("report").arg("--out").arg(out).output().unwrap()
}

#[test]
fn one_file_tells_all_and_names_nobody() {
    let dir = folder("whole");
    let out = report(&dir.join("pc.html"));
    let said = String::from_utf8_lossy(&out.stdout);
    let wrong = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{wrong}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

    let page = std::fs::read_to_string(dir.join("pc.html")).unwrap();
    let start = page.find("<script type=\"application/json\"").unwrap();
    let data = &page[start + page[start..].find('>').unwrap() + 1..];
    let r: serde_json::Value =
        serde_json::from_str(&data[..data.find("</script>").unwrap()]).unwrap();
    assert_eq!(r["passed"], true, "{r}");
    assert_eq!(r["doctor"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(r["computer"]["cores"].as_u64().unwrap() > 0);
    // Six templates, one of them with 3D, which every device has to draw.
    assert_eq!(r["flat"].as_array().unwrap().len(), 5);
    let devices = r["world"].as_array().unwrap();
    assert!(!devices.is_empty());
    for d in devices {
        assert_eq!(d["picture"]["status"], "works", "{d}");
        assert_eq!(d["repeats"], true, "{d}");
    }
    assert!(r["videos"].as_array().unwrap().len() >= 2);
    // Every picture is inside, next to the one it should look like.
    let pictures = page.matches("src=\"data:image/png;base64,").count();
    assert_eq!(pictures, 2 * (5 + devices.len()), "{said}");
    assert!(!page.contains("http"), "it must not load or link anything");

    let low = page.to_lowercase();
    for name in ["USERNAME", "COMPUTERNAME", "USERPROFILE"] {
        if let Ok(v) = std::env::var(name) {
            let v = v.to_lowercase();
            assert!(!low.contains(&v), "the report holds {name}");
            assert!(!low.contains(&v.replace('\\', "\\\\")), "{name}");
        }
    }
}

#[test]
fn a_bad_place_is_refused_before_the_work() {
    let dir = folder("place");
    let begin = std::time::Instant::now();
    for (out, word) in [("no/pc.html", "no"), ("pc.pdf", ".html")] {
        let out = report(&dir.join(out));
        assert_eq!(out.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&out.stderr).contains(word));
    }
    // Somebody's own page is not overwritten.
    std::fs::write(dir.join("own.html"), "<p>mine</p>").unwrap();
    assert_eq!(report(&dir.join("own.html")).status.code(), Some(2));
    assert_eq!(
        std::fs::read_to_string(dir.join("own.html")).unwrap(),
        "<p>mine</p>"
    );
    assert!(begin.elapsed().as_secs() < 5);
}
