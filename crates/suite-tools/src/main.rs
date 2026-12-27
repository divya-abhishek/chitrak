#![forbid(unsafe_code)]
//! Prints the mean FLIP difference of picture pairs: suite-tools A1 B1 A2 B2 ...

fn load(path: &str) -> Result<nv_flip::FlipImageRgb8, String> {
    let fail = |e: &dyn std::fmt::Display| format!("{path}: {e}");
    let file = std::io::BufReader::new(std::fs::File::open(path).map_err(|e| fail(&e))?);
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| fail(&e))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| fail(&"too large"))?;
    let mut data = vec![0; size];
    let info = reader.next_frame(&mut data).map_err(|e| fail(&e))?;
    let rgb: Vec<u8> = match info.color_type {
        png::ColorType::Rgb => data,
        png::ColorType::Rgba => data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|c| [c[0], c[1], c[2]])
            .collect(),
        other => return Err(fail(&format!("{other:?} pictures are not supported"))),
    };
    Ok(nv_flip::FlipImageRgb8::with_data(
        info.width,
        info.height,
        &rgb,
    ))
}

fn main() -> Result<(), String> {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    for pair in paths.chunks(2) {
        let [a, b] = pair else {
            return Err("give the pictures in pairs".into());
        };
        let (a, b) = (load(a)?, load(b)?);
        if (a.width(), a.height()) != (b.width(), b.height()) {
            return Err("the two pictures have different sizes".into());
        }
        let errors = nv_flip::flip(&a, &b, nv_flip::DEFAULT_PIXELS_PER_DEGREE).to_vec();
        println!(
            "{:.6}",
            errors.iter().map(|&e| f64::from(e)).sum::<f64>() / errors.len() as f64
        );
    }
    Ok(())
}
