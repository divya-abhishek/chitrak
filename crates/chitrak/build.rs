//! Gives the Windows program its icon, name and version, as Explorer shows them.
//! Writes the resource file itself, so that no resource compiler is needed.
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icon.ico");
    let is = |name: &str, value: &str| std::env::var(name).is_ok_and(|v| v == value);
    if !is("CARGO_CFG_TARGET_OS", "windows") || !is("CARGO_CFG_TARGET_ENV", "msvc") {
        return;
    }
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let file = Path::new(&out).join("chitrak.res");
    let icon = std::fs::read("icon.ico").expect("icon.ico is next to build.rs");
    std::fs::write(&file, resources(&icon)).expect("the output folder is writable");
    println!("cargo:rustc-link-arg-bins={}", file.display());
}

fn resources(icon: &[u8]) -> Vec<u8> {
    const ICON: u16 = 3;
    const ICON_GROUP: u16 = 14;
    const VERSION: u16 = 16;
    let mut all = vec![];
    // Every resource file starts with an empty entry.
    add(&mut all, 0, 0, &[]);
    let number = |at: usize| u32::from_le_bytes(icon[at..at + 4].try_into().expect("4 bytes"));
    let count = u16::from_le_bytes([icon[4], icon[5]]);
    let mut group = icon[..6].to_vec();
    for id in 1..=count {
        let entry = 6 + usize::from(id - 1) * 16;
        let (size, start) = (number(entry + 8) as usize, number(entry + 12) as usize);
        add(&mut all, ICON, id, &icon[start..start + size]);
        // The same entry, with a resource number in place of the position in the file.
        group.extend(&icon[entry..entry + 12]);
        group.extend(id.to_le_bytes());
    }
    add(&mut all, ICON_GROUP, 1, &group);
    add(&mut all, VERSION, 1, &version());
    all
}

fn add(all: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    all.extend((data.len() as u32).to_le_bytes());
    all.extend(32u32.to_le_bytes());
    for number in [0xffff, kind, 0xffff, id] {
        all.extend(number.to_le_bytes());
    }
    let (flags, language) = if kind == 0 {
        (0u16, 0u16)
    } else {
        (0x1030, 0x0409)
    };
    all.extend(0u32.to_le_bytes());
    all.extend(flags.to_le_bytes());
    all.extend(language.to_le_bytes());
    all.extend([0; 8]);
    all.extend(data);
    pad(all);
}

fn pad(v: &mut Vec<u8>) {
    v.resize(v.len().next_multiple_of(4), 0);
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// One block of version information, with others inside.
fn block(name: &str, text: bool, value: &[u8], inside: &[Vec<u8>]) -> Vec<u8> {
    let length = if text { value.len() / 2 } else { value.len() };
    let mut v = vec![0, 0];
    v.extend((length as u16).to_le_bytes());
    v.extend(u16::from(text).to_le_bytes());
    v.extend(wide(name));
    pad(&mut v);
    v.extend(value);
    for one in inside {
        pad(&mut v);
        v.extend(one);
    }
    let all = v.len() as u16;
    v[..2].copy_from_slice(&all.to_le_bytes());
    v
}

fn version() -> Vec<u8> {
    let text = env!("CARGO_PKG_VERSION");
    let part = |name| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0u32)
    };
    let high = part("CARGO_PKG_VERSION_MAJOR") << 16 | part("CARGO_PKG_VERSION_MINOR");
    let low = part("CARGO_PKG_VERSION_PATCH") << 16;
    // Signature, format, file and product version, then: a program for Windows.
    let fixed = [
        0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ];
    let fixed: Vec<u8> = fixed.iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
    let strings = [
        ("CompanyName", "The chitrak authors"),
        ("FileDescription", "chitrak"),
        ("FileVersion", text),
        ("LegalCopyright", "The chitrak authors. Apache License 2.0"),
        ("OriginalFilename", "chitrak.exe"),
        ("ProductName", "chitrak"),
        ("ProductVersion", text),
    ];
    let strings = strings.map(|(name, value)| block(name, true, &wide(value), &[]));
    let table = block("040904b0", true, &[], &strings);
    let language = [0x09, 0x04, 0xb0, 0x04];
    block(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[
            block("StringFileInfo", true, &[], &[table]),
            block(
                "VarFileInfo",
                true,
                &[],
                &[block("Translation", false, &language, &[])],
            ),
        ],
    )
}
