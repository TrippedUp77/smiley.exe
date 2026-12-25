// Render a small, hand-designed glass badge. Coordinates use a unit circle.
// Keep eyes and smile heavier at tray sizes so the expression survives downsampling.
use std::{fs, io};
type Rgb = [f64; 3];
fn mix(a: Rgb, b: Rgb, f: f64) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f.clamp(0., 1.))
}
fn ellipse(x: f64, y: f64, a: f64, b: f64) -> f64 {
    (x / a).hypot(y / b)
}
fn sample(x: f64, y: f64, small: bool, face: u8) -> Option<Rgb> {
    let r = x.hypot(y);
    if r > 0.964 {
        return None;
    }
    let edge = if small { 0.872 } else { 0.908 };
    if r > edge {
        return Some(mix(
            [119., 51., 5.],
            [238., 152., 14.],
            0.52 - 0.5 * y - 0.22 * x,
        ));
    }
    let z = (1. - r * r).max(0.).sqrt();
    let light = (0.81 * z - 0.35 * x - 0.48 * y).clamp(0., 1.);
    let mut c = mix([244., 115., 7.], [255., 234., 12.], light * 1.19);
    c = mix(c, [255., 255., 149.], (light - 0.76) * 2.2);
    c = mix(c, [255., 229., 72.], ((r - 0.81) * 11.) * (0.6 + 0.54 * y));
    if r > edge - 0.029 {
        c = mix(c, [255., 253., 182.], 0.6 - y * 0.3);
    }
    let x1 = x - 0.055 * y;
    let y1 = y + 0.055 * x;
    let eye = ellipse(
        x1.abs() - 0.286,
        y1 + 0.168,
        if small { 0.11 } else { 0.089 },
        0.192,
    );
    let arc = (x1.hypot(y1 + 0.065) - 0.605).abs();
    let mouth = if y1 + 0.065 > x1.abs() * 0.39 {
        arc
    } else {
        (x1.abs() - 0.564).hypot(y1 - 0.155)
    };
    let cheek = ellipse(
        x1.abs() - 0.56,
        y1 - 0.156 - (x1.abs() - 0.56) * 0.41,
        0.108,
        0.047,
    );
    let dark = mix([29., 19., 39.], [93., 49., 15.], (y1 + 0.5) * 0.45);
    let ax = x.abs();
    if face == 1 {
        if ((ax - 0.32).abs() - (y + 0.19).abs()).abs() < 0.078
            && (y + 0.19).abs() < 0.17
            && (ax - 0.32).abs() < 0.17
        {
            c = dark;
        }
        if y > 0.13 && ellipse(x, y - 0.13, 0.55, 0.53) < 1. {
            c = if y > 0.44 + 0.55 * x * x {
                [252., 95., 72.]
            } else {
                dark
            };
        }
    } else if face == 2 {
        if ellipse(ax - 0.31, y + 0.18, 0.157, 0.27) < 1. {
            c = if ellipse(ax - 0.31, y + 0.16, 0.035, 0.04) < 1. {
                [255.; 3]
            } else {
                [23., 15., 10.]
            };
        }
        if ax < 0.49 && (y - 0.24 - 1.37 * x * x).abs() < 0.064 {
            c = dark;
        }
    } else if face == 3 {
        if (x < 0. && eye < 1.)
            || (x > 0.
                && ax < 0.52
                && ax > 0.13
                && (y + 0.18 - 0.6 * (ax - 0.30).abs()).abs() < 0.055)
        {
            c = dark;
        }
        if (y > 0.12 && ellipse(x, y - 0.12, 0.52, 0.36) < 1.)
            || (ax < 0.53 && (y - 0.12).abs() < 0.05)
        {
            c = dark;
        }
        if y > 0.23 && ellipse(x - 0.14, y - 0.27, 0.235, 0.455) < 1. {
            c = if y < 0.48 && (x - 0.14).abs() < 0.025 {
                [165., 26., 56.]
            } else {
                [255., 85., 113.]
            };
        }
    } else if eye < 1. || mouth < if small { 0.071 } else { 0.052 } || (!small && cheek < 1.) {
        c = dark;
        if !small && ellipse((x1 - 0.02).abs() - 0.286, y1 + 0.24, 0.024, 0.04) < 1. {
            c = [255., 254., 226.]
        }
    } else if mouth < 0.084 && y1 > 0.16 {
        c = mix(c, [255., 244., 131.], 0.85);
    }
    if !small {
        let shine = ellipse(x + 0.072, y + 0.56 + 0.07 * x, 0.685, 0.308);
        if shine < 1. {
            c = mix(c, [255., 255., 251.], (1. - shine).sqrt() * 0.49);
        }
        let spot = ellipse(x + 0.355, y + 0.645 + 0.46 * (x + 0.355), 0.174, 0.06);
        c = mix(c, [255., 255., 255.], (1. - spot) * 1.9);
        if (x + 0.582).hypot(y + 0.49) < 0.039 {
            c = [255., 255., 252.]
        }
    }
    Some(c)
}
fn word(v: &mut Vec<u8>, n: u16) {
    v.extend(n.to_le_bytes())
}
fn dword(v: &mut Vec<u8>, n: u32) {
    v.extend(n.to_le_bytes())
}
fn bitmap(n: usize, face: u8) -> Vec<u8> {
    let mut v = vec![];
    let stride = n.div_ceil(32) * 4;
    let mut mask = vec![0; n * stride];
    for i in [
        40,
        n as u32,
        2 * n as u32,
        0x00200001,
        0,
        4 * (n * n) as u32,
        0,
        0,
        0,
        0,
    ] {
        dword(&mut v, i)
    }
    for j in 0..n {
        for i in 0..n {
            let mut sum = [0.; 3];
            let mut a = 0.;
            let proj = |k: usize, s: usize| 2. * (k as f64 + (s as f64 + 0.5) / 6.) / n as f64 - 1.;
            for v in 0..6 {
                for u in 0..6 {
                    if let Some(rgb) = sample(proj(i, u), proj(n - j - 1, v), n <= 24, face) {
                        a += 1.;
                        for k in 0..3 {
                            sum[k] += rgb[k]
                        }
                    }
                }
            }
            if a == 0. {
                mask[j * stride + i / 8] |= 0x80 >> (i % 8);
            }
            for x in sum.iter().rev() {
                v.push((x / a).round() as u8)
            }
            v.push((255. * a / 36.).round() as u8)
        }
    }
    v.extend(mask);
    v
}
fn main() -> io::Result<()> {
    if std::env::args().any(|s| s == "--faces") {
        for i in 1..=3 {
            fs::write(format!("assets/face{i}.dib"), bitmap(144, i))?;
        }
        return Ok(());
    }
    let sizes = [16, 24, 32, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, 7, 0];
    let mut images = vec![];
    for n in sizes {
        let b = bitmap(n, 0);
        ico.extend([n as u8, n as u8, 0, 0]);
        word(&mut ico, 1);
        word(&mut ico, 32);
        dword(&mut ico, b.len() as _);
        dword(&mut ico, (6 + 16 * 7 + images.len()) as _);
        images.extend(b)
    }
    ico.extend(images);
    fs::write("assets/Smiley.ico", ico)
}
