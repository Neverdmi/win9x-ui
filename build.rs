use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

/// Prepare one independent original C object for each owning executable.
/// This keeps the Rust library ABI-free and prevents legacy symbols colliding.
fn main() {
    println!("cargo:rerun-if-changed=tools/prepare-cargo.py");
    println!("cargo:rerun-if-changed=tools/local-desktop.py");
    println!("cargo:rerun-if-env-changed=WIN31_SOURCE");
    if env::var_os("CARGO_FEATURE_DESKTOP").is_none() {
        // The small source-only Rust host and the old manual developer
        // workflows can still be built with --no-default-features.
        return;
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        // Non-Linux cargo check is supported; native desktop binaries are Linux only.
        return;
    }
    assert_eq!(
        env::var("CARGO_CFG_TARGET_ARCH").as_deref(),
        Ok("x86_64"),
        "the original native desktop bridge requires x86-64 Linux"
    );
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("build output dir"));
    let source = env::var_os("WIN31_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("local-original"));
    let source = if source.is_absolute() {
        source
    } else {
        root.join(source)
    };
    println!("cargo:rerun-if-changed={}", source.display());
    for entry in std::fs::read_dir(root.join("tools")).expect("tools directory") {
        let p = entry.expect("tool file").path();
        if p.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("prepare-") && name.ends_with(".py"))
        {
            println!("cargo:rerun-if-changed={}", p.display());
        }
    }
    // On Linux the normal compiler is GCC; a Windows host may cross-test the
    // Linux target with WSL's GCC. Native Windows is not a runtime target.
    let script = root.join("tools/prepare-cargo.py");
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("wsl.exe");
        c.args(["-e", "python3"])
            .arg(wsl_path(&script))
            .arg(wsl_path(&source))
            .arg(wsl_path(&out));
        c
    } else {
        let mut c = Command::new("python3");
        c.arg(script).arg(source).arg(&out);
        c
    };
    let prepared = cmd.output().unwrap_or_else(|e| {
        panic!("could not start native object preparation; install Python 3 and GCC: {e}")
    });
    if !prepared.status.success() {
        panic!(
            "native object preparation failed:\n{}\n{}",
            String::from_utf8_lossy(&prepared.stderr),
            String::from_utf8_lossy(&prepared.stdout)
        );
    }
    let manifest = std::str::from_utf8(&prepared.stdout).expect("object manifest UTF-8");
    for line in manifest.lines() {
        let (binary, object) = line.split_once('\t').expect("native object manifest line");
        let path = out.join("legacy-objects").join(object);
        assert!(
            path.is_file(),
            "native object not found: {}",
            path.display()
        );
        println!("cargo:rustc-link-arg-bin={binary}={}", path.display());
        // Rust's own -lm can occur before raw native objects. Keep the
        // calculator's glibc resolution explicitly after its object.
        if binary == "accessory-calc" && env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            println!("cargo:rustc-link-arg-bin={binary}=-lm");
        }
    }
}

#[cfg(windows)]
fn wsl_path(path: &Path) -> String {
    let result = Command::new("wsl.exe")
        .args(["-e", "wslpath", "-a"])
        .arg(path)
        .output()
        .expect("WSL must be installed for Windows-to-Linux desktop tests");
    assert!(result.status.success(), "could not convert WSL build path");
    String::from_utf8(result.stdout)
        .expect("WSL path UTF-8")
        .trim()
        .to_owned()
}
#[cfg(not(windows))]
fn wsl_path(_path: &Path) -> String {
    unreachable!()
}
