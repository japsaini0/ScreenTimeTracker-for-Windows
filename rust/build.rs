use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app_icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let ico_path = manifest_dir.join("app_icon.ico");
        let rc_path = out_dir.join("app_resource.rc");
        let obj_path = out_dir.join("app_resource.o");

        let ico_escaped = ico_path.to_string_lossy().replace('\\', "/");
        let rc_content = format!(
            "1 VERSIONINFO\n\
             FILEVERSION 1,0,0,0\n\
             PRODUCTVERSION 1,0,0,0\n\
             FILEOS 0x40004\n\
             FILETYPE 0x1\n\
             {{\n\
             BLOCK \"StringFileInfo\" {{\n\
             BLOCK \"040904b0\" {{\n\
             VALUE \"FileDescription\", \"Screen Time Tracker\"\n\
             VALUE \"ProductName\", \"Screen Time Tracker\"\n\
             VALUE \"FileVersion\", \"1.0.0\"\n\
             VALUE \"ProductVersion\", \"1.0.0\"\n\
             }}\n\
             }}\n\
             BLOCK \"VarFileInfo\" {{\n\
             VALUE \"Translation\", 0x0409, 0x04b0\n\
             }}\n\
             }}\n\
             1 ICON \"{}\"\n",
            ico_escaped
        );
        std::fs::write(&rc_path, rc_content).expect("failed to write app_resource.rc");

        let status = Command::new("windres")
            .arg(&rc_path)
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&obj_path)
            .status()
            .expect("failed to execute windres");
        assert!(status.success(), "windres failed with {}", status);

        println!("cargo:rustc-link-arg-bins={}", obj_path.display());
    } else {
        let mut res = winres::WindowsResource::new();
        res.set_icon("app_icon.ico");
        res.compile().expect("winres failed");
    }
}
