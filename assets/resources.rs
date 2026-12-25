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
            "smiley-video" => "Video player",
            "smiley-web" => "Web wallpaper",
            "smiley-image" => "Image player",
            _ => "Wallpaper engine",
        };
        let rc = format!(
            r#"
101 ICON "Smiley.ico"
1 VERSIONINFO
 FILEVERSION 0,4,0,1
 PRODUCTVERSION 0,4,0,1
 FILEFLAGSMASK 0x3f
 FILEFLAGS 0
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
   VALUE "FileVersion", "0.4.0-rc.1"
   VALUE "ProductVersion", "0.4.0-rc.1"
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
