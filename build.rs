//! Puts icon and version into the program, and packs `shell/init.sh` into the one line that Swishell types on a server.

use std::{env, fs, path::Path, process::Command};

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    for f in ["build.rs", "shell/init.sh", "assets/swishell.ico"] {
        println!("cargo:rerun-if-changed={f}");
    }

    let script: String = fs::read_to_string("shell/init.sh").unwrap().lines().filter(|l| !l.starts_with('#')).map(|l| l.to_string() + "\n").collect();
    let plain = Path::new(&out).join("init.sh");
    fs::write(&plain, script).unwrap();
    // .NET can gzip, so no extra package is needed.
    let ps = format!(
        "$i=[IO.File]::ReadAllBytes('{0}');$m=[IO.MemoryStream]::new();$g=[IO.Compression.GZipStream]::new($m,[IO.Compression.CompressionLevel]::Optimal);$g.Write($i,0,$i.Length);$g.Close();[IO.File]::WriteAllText('{0}.b64',[Convert]::ToBase64String($m.ToArray()))",
        plain.display()
    );
    assert!(Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &ps]).status().unwrap().success(), "cannot pack init.sh");

    let v = env::var("CARGO_PKG_VERSION").unwrap();
    let rc = format!(
        "1 ICON \"{}\"\n1 24 \"{out}/swishell.manifest\"\n1 VERSIONINFO\nFILEVERSION {n},0\nPRODUCTVERSION {n},0\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904b0\"\nBEGIN\nVALUE \"FileDescription\", \"Swishell\"\nVALUE \"ProductName\", \"Swishell\"\nVALUE \"CompanyName\", \"{who}\"\nVALUE \"LegalCopyright\", \"Copyright (c) 2026 {who}, MIT License\"\nVALUE \"FileVersion\", \"{v}\"\nVALUE \"ProductVersion\", \"{v}\"\nEND\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n",
        env::current_dir().unwrap().join("assets/swishell.ico").display().to_string().replace('\\', "/"),
        n = v.replace('.', ","),
        who = env::var("CARGO_PKG_AUTHORS").unwrap().split(" <").next().unwrap(),
        out = out.replace('\\', "/")
    );
    fs::write(format!("{out}/swishell.manifest"), r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><assemblyIdentity type="win32" name="Swishell" version="1.0.0.0"/><dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency><compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility><application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness><longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware></windowsSettings></application></assembly>"#).unwrap();
    fs::write(format!("{out}/swishell.rc"), rc).unwrap();
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut tools: Vec<_> = fs::read_dir(kits).expect("Windows SDK not found").flatten().map(|d| d.path().join(r"x64\rc.exe")).filter(|p| p.exists()).collect();
    tools.sort();
    let rc = tools.last().expect("rc.exe not found in the Windows SDK");
    assert!(Command::new(rc).args(["/nologo", "/fo", &format!("{out}/swishell.res"), &format!("{out}/swishell.rc")]).status().unwrap().success(), "rc.exe failed");
    println!("cargo:rustc-link-arg-bins={out}/swishell.res");
}
