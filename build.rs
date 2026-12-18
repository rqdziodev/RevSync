fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut ico = vec![0u8, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for v in [
        40u32 + 64 * 64 * 4 + 512,
        22,
        40,
        64,
        128,
        2097153,
        0,
        16384,
        0,
        0,
        0,
        0,
    ] {
        ico.extend(v.to_le_bytes());
    }
    for y in -32i32..32 {
        for x in -32i32..32 {
            let r = x * x + y * y;
            let color = if r > 980 {
                [0, 0, 0, 0]
            } else if ((420..=670).contains(&r) && y > -10)
                || (r < 360 && x >= -4 && (x - y).abs() < 5)
                || r < 25
            {
                [174, 231, 69, 255]
            } else {
                [31, 26, 21, 255]
            };
            ico.extend(color);
        }
    }
    ico.resize(ico.len() + 512, 0);
    let file = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("RevSync.ico");
    std::fs::write(&file, ico).unwrap();
    winres::WindowsResource::new()
        .set_icon(file.to_str().unwrap())
        .set("FileDescription", "RevSync")
        .compile()
        .unwrap();
}
