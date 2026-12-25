use siliconui_core::paint::apply_cpu_backdrop_blur;
use siliconui_core::SiliconEngine;
use std::fs;
use std::time::{Duration, SystemTime};
use tiny_skia::{Pixmap, PixmapPaint, Transform};

fn print_usage() {
    eprintln!(
        "SiliconUI Preview & Validator v{}
Usage:
  siliconui-preview render <file.html> [--state data.json] [--bg bg.png] [--w 1280] [--h 720] [--font name=file.ttf]... [--out out.png] [--validate]
  siliconui-preview watch  <file.html> [--state data.json] [--bg bg.png] [--w 1280] [--h 720] [--font name=file.ttf]... [--out out.png]",
        siliconui_core::ENGINE_VERSION
    );
}

fn make_gradient_bg(w: u32, h: u32) -> Pixmap {
    let mut pm = Pixmap::new(w, h).expect("bg alloc");
    let data = pm.data_mut();
    for y in 0..h {
        let ty = y as f32 / h as f32;
        for x in 0..w {
            let tx = x as f32 / w as f32;
            // Atmospheric Oregon dusk scene so frosted blur is immediately legible
            let sun = ((tx - 0.65).powi(2) + (ty - 0.35).powi(2)).sqrt();
            let glow = (1.0 - sun * 1.8).clamp(0.0, 1.0).powi(2);
            let ridge = 0.58 + 0.08 * (tx * 9.0).sin() + 0.04 * (tx * 21.0).cos();
            let in_trees = ty > ridge;
            let (mut r, mut g, mut b) = if in_trees {
                (14.0 + 18.0 * (1.0 - ty), 26.0 + 24.0 * (1.0 - ty), 28.0 + 20.0 * (1.0 - ty))
            } else {
                (28.0 + 95.0 * glow + 18.0 * ty, 38.0 + 62.0 * glow + 26.0 * ty, 58.0 + 38.0 * glow + 12.0 * (1.0 - tx))
            };
            // Subtle architectural grid lines to visually verify blur distortion
            if x % 80 == 0 || y % 80 == 0 {
                r += 24.0;
                g += 28.0;
                b += 34.0;
            }
            let i = ((y * w + x) * 4) as usize;
            data[i] = r.clamp(0.0, 255.0) as u8;
            data[i + 1] = g.clamp(0.0, 255.0) as u8;
            data[i + 2] = b.clamp(0.0, 255.0) as u8;
            data[i + 3] = 255;
        }
    }
    pm
}

fn load_bg(path: Option<&str>, w: u32, h: u32) -> Pixmap {
    if let Some(p) = path {
        if let Ok(img) = image::open(p) {
            let resized = img.resize_exact(w, h, image::imageops::FilterType::Triangle).to_rgba8();
            let mut pm = Pixmap::new(w, h).expect("bg");
            pm.data_mut().copy_from_slice(&resized);
            return pm;
        }
    }
    make_gradient_bg(w, h)
}

fn render_once(
    html_path: &str,
    state_path: Option<&str>,
    bg_path: Option<&str>,
    fonts: &[(String, String)],
    w: u32,
    h: u32,
    out_path: &str,
    validate: bool,
) -> Result<usize, String> {
    let html = fs::read_to_string(html_path).map_err(|e| format!("read {html_path}: {e}"))?;
    let mut engine = SiliconEngine::new(w, h);
    for (fam, fpath) in fonts {
        let bytes = fs::read(fpath).map_err(|e| format!("read font {fpath}: {e}"))?;
        engine.load_font(fam, &bytes)?;
    }
    engine.mount("screen", &html, 10, true);
    if let Some(sp) = state_path {
        let json = fs::read_to_string(sp).map_err(|e| format!("read {sp}: {e}"))?;
        engine.set_state("screen", &json);
    }

    let frame = engine.render_frame().ok_or("no frame rendered")?;

    // Composite over background with CPU frosted backdrop blur matching DX9/GL shaders
    let mut canvas = load_bg(bg_path, w, h);
    apply_cpu_backdrop_blur(&mut canvas, &frame.blur_regions);

    let mut ui_pm = Pixmap::new(frame.width, frame.height).ok_or("ui pixmap alloc")?;
    ui_pm.data_mut().copy_from_slice(&frame.pixels_rgba);
    canvas.draw_pixmap(0, 0, ui_pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);

    // Un-premultiply RGBA for PNG save
    let mut img = image::RgbaImage::new(w, h);
    let raw = canvas.data();
    for (i, px) in img.pixels_mut().enumerate() {
        let a = raw[i * 4 + 3];
        px.0 = [raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], a];
    }
    img.save(out_path).map_err(|e| format!("save {out_path}: {e}"))?;

    println!(
        "Rendered {out_path} ({w}x{h}) | layout={:.2}ms paint={:.2}ms blurs={} ram={}KB",
        frame.stats.layout_ms, frame.stats.paint_ms, frame.stats.blur_regions, frame.stats.ram_kb
    );

    let mut err_count = 0usize;
    if validate {
        let diags = engine.validate("screen");
        if diags.is_empty() {
            println!("Validate: 0 issues");
        } else {
            for d in &diags {
                println!("Validate [{}] {}: {}", d.severity, d.code, d.message);
                if d.severity == "error" {
                    err_count += 1;
                }
            }
        }
    }
    Ok(err_count)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        print_usage();
        std::process::exit(1);
    }
    let cmd = args[1].as_str();
    let html_path = &args[2];
    let mut state_path: Option<String> = None;
    let mut bg_path: Option<String> = None;
    let mut out_path = "preview.png".to_string();
    let mut w = 1280u32;
    let mut h = 720u32;
    let mut validate = false;
    let mut fonts: Vec<(String, String)> = Vec::new();

    let mut i = 3;
    while i < args.len() {
        match args[i].as_str() {
            "--state" => { i += 1; state_path = args.get(i).cloned(); }
            "--bg" => { i += 1; bg_path = args.get(i).cloned(); }
            "--out" => { i += 1; if let Some(v) = args.get(i) { out_path = v.clone(); } }
            "--w" => { i += 1; if let Some(v) = args.get(i) { w = v.parse().unwrap_or(1280); } }
            "--h" => { i += 1; if let Some(v) = args.get(i) { h = v.parse().unwrap_or(720); } }
            "--validate" => { validate = true; }
            "--font" => {
                i += 1;
                if let Some(pair) = args.get(i) {
                    if let Some((n, p)) = pair.split_once('=') {
                        fonts.push((n.to_string(), p.to_string()));
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }

    match cmd {
        "render" => {
            match render_once(html_path, state_path.as_deref(), bg_path.as_deref(), &fonts, w, h, &out_path, validate) {
                Ok(errs) if errs == 0 => {}
                Ok(errs) => {
                    eprintln!("Validation failed with {errs} error(s)");
                    std::process::exit(2);
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "watch" => {
            let mut last_mod: Option<SystemTime> = None;
            println!("Watching {html_path} -> {out_path} (Ctrl+C to stop)...");
            loop {
                let cur = fs::metadata(html_path).and_then(|m| m.modified()).ok();
                if cur.is_some() && cur != last_mod {
                    last_mod = cur;
                    if let Err(e) = render_once(html_path, state_path.as_deref(), bg_path.as_deref(), &fonts, w, h, &out_path, true) {
                        eprintln!("Render error: {e}");
                    }
                }
                std::thread::sleep(Duration::from_millis(120));
            }
        }
        _ => {
            print_usage();
            std::process::exit(1);
        }
    }
}
