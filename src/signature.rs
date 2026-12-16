//! Staff signature templates: a PNG uploaded once (private storage), printed on documents the staff member approved.

/// Raw 8-bit RGB pixels, ready for the PDF.
pub struct SigImage {
    pub rgb: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

/// Decodes a PNG signature, flattening transparency onto white paper. Rejects anything that is not a sane PNG.
pub fn decode_png(bytes: &[u8]) -> Result<SigImage, &'static str> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|_| "Upload a PNG image.")?;
    let (w, h) = (reader.info().width as usize, reader.info().height as usize);
    if w == 0 || h == 0 || w > 3000 || h > 1500 {
        return Err("The signature image must be at most 3000 × 1500 pixels.");
    }
    let mut buf = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).map_err(|_| "Upload a PNG image.")?;
    let data = &buf[..frame.buffer_size()];
    let mut rgb = Vec::with_capacity(w * h * 3);
    let blend = |c: u8, a: u8| ((c as u16 * a as u16 + 255 * (255 - a as u16)) / 255) as u8;
    match frame.color_type {
        png::ColorType::Rgba => data.chunks_exact(4).for_each(|p| rgb.extend([blend(p[0], p[3]), blend(p[1], p[3]), blend(p[2], p[3])])),
        png::ColorType::Rgb => rgb.extend_from_slice(data),
        png::ColorType::GrayscaleAlpha => data.chunks_exact(2).for_each(|p| {
            let g = blend(p[0], p[1]);
            rgb.extend([g, g, g]);
        }),
        png::ColorType::Grayscale => data.iter().for_each(|g| rgb.extend([*g, *g, *g])),
        _ => return Err("Upload a PNG image."),
    }
    if rgb.len() != w * h * 3 {
        return Err("Upload a PNG image.");
    }
    Ok(SigImage { rgb, width: w, height: h })
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_non_png() {
        assert!(super::decode_png(b"not a png").is_err());
    }
}
