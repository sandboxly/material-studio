//! Images for tool results: PNG encoding, size limits and tiling.

pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

pub fn encode_png(img: &Rgba) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, img.width, img.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&img.data).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// Shrinks so neither side exceeds `max`, averaging the source pixels under each output pixel.
pub fn fit(img: Rgba, max: u32) -> Rgba {
    let max = max.max(1);
    if img.width <= max && img.height <= max {
        return img;
    }
    let s = max as f64 / img.width.max(img.height) as f64;
    let w = ((img.width as f64 * s).round() as u32).max(1);
    let h = ((img.height as f64 * s).round() as u32).max(1);
    let span = |o: u32, out: u32, src: u32| {
        let a = (o as u64 * src as u64 / out as u64) as u32;
        let b = (((o as u64 + 1) * src as u64).div_ceil(out as u64) as u32).clamp(a + 1, src);
        a..b
    };
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let ys = span(y, h, img.height);
        for x in 0..w {
            let xs = span(x, w, img.width);
            let mut sum = [0u32; 4];
            for sy in ys.clone() {
                for sx in xs.clone() {
                    let i = ((sy * img.width + sx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += img.data[i + c] as u32;
                    }
                }
            }
            let n = ys.len() as u32 * xs.len() as u32;
            data.extend(sum.iter().map(|v| ((v + n / 2) / n) as u8));
        }
    }
    Rgba { width: w, height: h, data }
}

/// Two by two copies, which shows whether the texture tiles without seams.
pub fn tile2x2(img: &Rgba) -> Rgba {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut data = Vec::with_capacity(w * h * 16);
    for y in 0..h * 2 {
        let row = &img.data[(y % h) * w * 4..(y % h + 1) * w * 4];
        data.extend_from_slice(row);
        data.extend_from_slice(row);
    }
    Rgba { width: img.width * 2, height: img.height * 2, data }
}

pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc_4648() {
        for (i, o) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(i.as_bytes()), o);
        }
        assert_eq!(base64(&[0xff, 0xfe, 0x00]), "//4A");
    }

    #[test]
    fn fit_averages_and_keeps_aspect() {
        let img = Rgba { width: 4, height: 2, data: [[0u8, 0, 0, 255], [200, 100, 50, 255]].repeat(4).concat() };
        let small = fit(img, 2);
        assert_eq!((small.width, small.height), (2, 1));
        assert_eq!(&small.data[..4], &[100, 50, 25, 255]);
        let same = fit(Rgba { width: 3, height: 3, data: vec![7; 36] }, 8);
        assert_eq!((same.width, same.height), (3, 3));
    }

    #[test]
    fn tiling_repeats_rows_and_columns() {
        let img = Rgba { width: 2, height: 1, data: vec![1, 1, 1, 1, 2, 2, 2, 2] };
        let t = tile2x2(&img);
        assert_eq!((t.width, t.height), (4, 2));
        let px: Vec<u8> = t.data.chunks(4).map(|p| p[0]).collect();
        assert_eq!(px, [1, 2, 1, 2, 1, 2, 1, 2]);
    }
}
