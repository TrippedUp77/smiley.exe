// The packer consumes the ICO directory verbatim. The small build helper doubles
// as the Windows resource preprocessor so the pinned build needs no C compiler.
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    let args: Vec<_> = env::args_os().collect();
    if args.len() > 1 {
        let source = args
            .iter()
            .find(|s| s.to_string_lossy().ends_with(".rc"))
            .expect("Missing RC input");
        print!("{}", fs::read_to_string(source).unwrap());
        return;
    }
    println!("cargo:rerun-if-changed=../assets/Smiley.ico");
    println!("cargo:rerun-if-changed=../assets/resources.rs");
    let product_version = env::var("CARGO_PKG_VERSION").expect("Package version");
    let major: u16 = env::var("CARGO_PKG_VERSION_MAJOR").unwrap().parse().unwrap();
    let minor: u16 = env::var("CARGO_PKG_VERSION_MINOR").unwrap().parse().unwrap();
    let patch: u16 = env::var("CARGO_PKG_VERSION_PATCH").unwrap().parse().unwrap();
    let pre = env::var("CARGO_PKG_VERSION_PRE").unwrap();
    let revision: u16 = pre.strip_prefix("rc.").map(|n| n.parse().expect("RC number fits Windows version resource")).unwrap_or(0);
    let flags = if pre.is_empty() { "0" } else { "0x2" };
    let numeric_version = format!("{major},{minor},{patch},{revision}");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy("../assets/Smiley.ico", out.join("Smiley.ico")).unwrap();
    for entry in fs::read_dir("src/bin").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let bin = path.file_stem().unwrap().to_str().unwrap();
        let role = match bin {
            "Smiley" => "Wallpaper library",
            "SmileySetup" => "Per-user installer",
            "smiley-host" => "Wallpaper host",
            "smileyctl" => "Command line",
            "smiley-launcher" => "Stable shortcut launcher",
            "smiley-video" => "Video player",
            "smiley-web" => "Web wallpaper",
            "smiley-image" => "Image player",
            _ => "Wallpaper engine",
        };
        let rc = format!(
            r#"
101 ICON "Smiley.ico"
STRINGTABLE
BEGIN
 201 "Smiley"
END
1 VERSIONINFO
 FILEVERSION {numeric_version}
 PRODUCTVERSION {numeric_version}
 FILEFLAGSMASK 0x3f
 FILEFLAGS {flags}
 FILEOS 0x40004
 FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "ProductName", "smiley.exe"
   VALUE "CompanyName", "smiley.exe"
   VALUE "FileDescription", "smiley.exe - {role}"
   VALUE "FileVersion", "{product_version}"
   VALUE "ProductVersion", "{product_version}"
   VALUE "InternalName", "{bin}"
   VALUE "OriginalFilename", "{bin}.exe"
   VALUE "Comments", "Because it makes you smile."
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409,1200
 END
END
"#
        );
        fs::write(out.join("app.rc"), rc).unwrap();
        let obj = out.join(format!("{bin}.o"));
        let exe = env::current_exe().unwrap();
        let status = Command::new("windres.exe")
            .current_dir(&out)
            .arg(format!("--preprocessor=\"{}\"", exe.display()))
            .args(["-J", "rc", "-O", "coff", "-i", "app.rc", "-o"])
            .arg(&obj)
            .status()
            .unwrap();
        assert!(status.success(), "Resource compilation failed");
        println!("cargo:rustc-link-arg-bin={bin}={}", obj.display());
    }
}
