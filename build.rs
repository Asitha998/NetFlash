use std::env;
use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR not set"));
        let ico_path = out_dir.join("netflash.ico");
        write_minimal_ico(&ico_path)?;

        winresource::WindowsResource::new()
            .set_icon(ico_path.to_str().expect("valid UTF-8 ico path"))
            .compile()?;
    }

    Ok(())
}

/// Generates a crisp multi-size (16/32/48/64) minimalist NetFlash ICO with 4x4 supersampling.
fn write_minimal_ico(path: &PathBuf) -> io::Result<()> {
    const SIZES: [u32; 4] = [16, 32, 48, 64];

    let mut frames: Vec<(u32, Vec<u8>)> = Vec::with_capacity(SIZES.len());
    for &sz in &SIZES {
        frames.push((sz, build_dib_frame(sz)));
    }

    let mut out = Vec::new();
    // ICONDIR (6 bytes)
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&(frames.len() as u16).to_le_bytes());

    let mut offset = 6_u32 + (frames.len() as u32) * 16;
    for (sz, data) in &frames {
        out.push(*sz as u8);
        out.push(*sz as u8);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1_u16.to_le_bytes());
        out.extend_from_slice(&32_u16.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }

    for (_, data) in frames {
        out.extend_from_slice(&data);
    }

    let mut file = File::create(path)?;
    file.write_all(&out)?;
    Ok(())
}

fn build_dib_frame(size: u32) -> Vec<u8> {
    let and_stride = ((size + 31) / 32) * 4;
    let xor_bytes = size * size * 4;
    let and_bytes = and_stride * size;
    let mut dib = Vec::with_capacity((40 + xor_bytes + and_bytes) as usize);

    // BITMAPINFOHEADER (40 bytes)
    dib.extend_from_slice(&40_u32.to_le_bytes());
    dib.extend_from_slice(&(size as i32).to_le_bytes());
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1_u16.to_le_bytes());
    dib.extend_from_slice(&32_u16.to_le_bytes());
    dib.extend_from_slice(&0_u32.to_le_bytes());
    dib.extend_from_slice(&xor_bytes.to_le_bytes());
    dib.extend_from_slice(&0_i32.to_le_bytes());
    dib.extend_from_slice(&0_i32.to_le_bytes());
    dib.extend_from_slice(&0_u32.to_le_bytes());
    dib.extend_from_slice(&0_u32.to_le_bytes());

    // Bottom-up BGRA XOR pixels
    let scale = size as f32;
    for py in (0..size).rev() {
        for px in 0..size {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;

            for sy in 0..4 {
                for sx in 0..4 {
                    let u = (px as f32 + (sx as f32 + 0.5) * 0.25) / scale;
                    let v = (py as f32 + (sy as f32 + 0.5) * 0.25) / scale;
                    let (r, g, b, a) = sample_icon_pixel(u, v);
                    acc_r += r * a;
                    acc_g += g * a;
                    acc_b += b * a;
                    acc_a += a;
                }
            }

            if acc_a > 0.001 {
                let r = (acc_r / acc_a).clamp(0.0, 255.0).round() as u8;
                let g = (acc_g / acc_a).clamp(0.0, 255.0).round() as u8;
                let b = (acc_b / acc_a).clamp(0.0, 255.0).round() as u8;
                let a = ((acc_a / 16.0) * 255.0).clamp(0.0, 255.0).round() as u8;
                dib.push(b);
                dib.push(g);
                dib.push(r);
                dib.push(a);
            } else {
                dib.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }

    // AND mask (zeros; alpha channel governs transparency)
    dib.resize(dib.len() + and_bytes as usize, 0);
    dib
}

/// Samples normalized icon coordinates `(u, v)` in `[0, 1]^2`.
fn sample_icon_pixel(u: f32, v: f32) -> (f32, f32, f32, f32) {
    // Rounded squircle container
    let dx = (u - 0.5).abs() - 0.25;
    let dy = (v - 0.5).abs() - 0.25;
    let sdf = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - 0.20;
    if sdf > 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    // Clean minimalist lightning/pulse mark centered in normalized coordinates
    let in_upper = v >= 0.20
        && v <= 0.53
        && u >= (0.55 - (v - 0.20) * 0.78)
        && u <= (0.65 - (v - 0.20) * 0.34);
    let in_lower = v >= 0.47
        && v <= 0.80
        && u >= (0.45 - (v - 0.47) * 0.34)
        && u <= (0.63 - (v - 0.47) * 0.78);

    if in_upper || in_lower {
        let t = ((v - 0.20) / 0.60).clamp(0.0, 1.0);
        // Clean ice-white to soft sky accent
        let r = 248.0 * (1.0 - t) + 125.0 * t;
        let g = 250.0 * (1.0 - t) + 211.0 * t;
        let b = 252.0 * (1.0 - t) + 252.0 * t;
        return (r, g, b, 1.0);
    }

    if sdf > -0.045 {
        // Subtle crisp slate rim
        return (46.0, 58.0, 80.0, 1.0);
    }

    // Deep slate monochrome backdrop
    (17.0, 22.0, 34.0, 1.0)
}
