use std::{fs, path::Path};

fn item(src: &str, start: &str, end: &str) -> String {
    let a = src.find(start).unwrap_or_else(|| panic!("missing {start}"));
    let b = src[a..].find(end).unwrap() + a + end.len();
    src[a..b].to_string()
}

fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    let out = Path::new(&out);
    let gui = "../spektrafilm-gui/src/main.rs";
    let params = "../spektrafilm-core/src/params.rs";
    let profile = "../spektrafilm-core/src/profile.rs";
    let profiles = "../../data/profiles";
    for p in [gui, params, profile, profiles] {
        println!("cargo:rerun-if-changed={p}");
    }
    let src = fs::read_to_string(gui).unwrap();
    let panel = item(&src, "    fn controls_panel(", "\n    }\n");
    let zoom = item(&src, "    fn draw_preview_with_zoom(", "\n    }\n");
    let zoom_web = zoom.replacen("tex: &egui::TextureHandle", "tex: &NativeTex", 1);
    assert_ne!(zoom, zoom_web);
    let mut gen_src = format!("impl App {{\n{panel}\n{zoom_web}\n}}\n");
    for f in ["struct ProfileEntry", "fn dev_time_combo(", "fn profile_combo(", "fn fps_label(", "fn pick_default_stock("] {
        gen_src += &item(&src, f, "\n}\n");
    }
    fs::write(out.join("panel.rs"), gen_src).unwrap();

    let p = fs::read_to_string(params).unwrap();
    fs::write(out.join("params.rs"), format!("use super::spektrafilm_model;\n{p}")).unwrap();
    let pr = fs::read_to_string(profile).unwrap();
    fs::write(out.join("dev_time.rs"), item(&pr, "pub fn development_time_index(", "\n}\n")).unwrap();

    let mut idx = Vec::new();
    for e in fs::read_dir(profiles).unwrap().flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        idx.push(serde_json::json!({
            "stock": path.file_stem().unwrap().to_str().unwrap(),
            "info": v["info"],
            "dev": v["data"]["development_time"],
        }));
    }
    fs::write(out.join("index.json"), serde_json::to_string(&idx).unwrap()).unwrap();
}
