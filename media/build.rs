mod resources {
    include!("../assets/resources.rs");
    pub fn pack() {
        main();
    }
}

fn main() {
    resources::pack();
    if std::env::args_os().len() > 1 {
        return;
    }
    use windows::{
        Win32::Graphics::Direct3D::Fxc::*,
        core::{PCSTR, s},
    };
    let source = include_bytes!("src/video.hlsl");
    let dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=src/video.hlsl");
    println!("cargo:rerun-if-env-changed=SMILEY_BUNDLE_DIR");
    let mut code = String::from("fn bundled(name:&str)->Option<&'static [u8]>{match name{");
    if let Some(root) = std::env::var_os("SMILEY_BUNDLE_DIR") {
        for name in [
            "Smiley.exe",
            "smiley-launcher.exe",
            "smiley-host.exe",
            "smiley-image.exe",
            "smiley-video.exe",
            "smiley-web.exe",
            "smileyctl.exe",
            "WebView2Loader.dll",
            "DinoEye-Amber-DX12-InputFix.zip",
            "Red-Iris-Raptor-DX12-InputFix.zip",
            "EventHorizon-Native-DX12-Lively.zip",
            "EventHorizon-Third-Party-Notices.zip",
            "THIRD-PARTY.txt",
            "README.md",
            "CHANGELOG.md",
            "COMPATIBILITY.md",
            "AFTER-ACTION.md",
            "PRIVACY.md",
            "SECURITY.md",
            "SHA256SUMS.txt",
        ] {
            let file = std::path::Path::new(&root).join(name);
            println!("cargo:rerun-if-changed={}", file.display());
            code.push_str(&format!("{name:?}=>Some(include_bytes!({file:?})),"));
        }
    }
    if std::env::var_os("SMILEY_BUNDLE_DIR").is_some() {
        code.push_str("_=>None,}}");
    } else {
        code = "fn bundled(_: &str)->Option<&'static [u8]>{None}".into();
    }
    std::fs::write(dir.join("payload.rs"), code).unwrap();
    for (entry, target, file) in [
        (s!("vertex"), s!("vs_4_0"), "vertex.bin"),
        (s!("adjust"), s!("ps_4_0"), "adjust.bin"),
    ] {
        let mut code = None;
        unsafe {
            D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                PCSTR::null(),
                None,
                None,
                entry,
                target,
                D3DCOMPILE_OPTIMIZATION_LEVEL3,
                0,
                &mut code,
                None,
            )
            .expect("Compile video shader");
            let blob = code.unwrap();
            std::fs::write(
                dir.join(file),
                std::slice::from_raw_parts(
                    blob.GetBufferPointer().cast::<u8>(),
                    blob.GetBufferSize(),
                ),
            )
            .unwrap();
        }
    }
}
