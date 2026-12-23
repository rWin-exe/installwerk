//! Common software for Windows that many programs need.
//!
//! The publishers offer the latest version under a fixed address. Its checksum changes with every version, so
//! the installer checks the signature of the publisher instead.

use installwerk_core::{
    Arch, Os, Platform,
    manifest::{Sign, Software},
};

/// Names for suggestions; the number at the end can be any version.
pub const KNOWN: [&str; 5] = ["vcredist", "webview2", "dotnet-10", "dotnet-desktop-10", "aspnetcore-10"];

/// `compiler` is the version of the compiler that has built the program, for example `14.44`.
pub fn known(id: &str, target: Platform, compiler: Option<&str>) -> Option<Software> {
    if target.os != Os::Windows {
        return None;
    }
    let arch = if target.arch == Some(Arch::Arm64) { "arm64" } else { "x64" };
    let quiet = ["/install", "/quiet", "/norestart"].map(str::to_owned).to_vec();
    let microsoft = |name: String, found, url: String, args| {
        let file = url.rsplit('/').next().unwrap_or_default();
        let file = if file.ends_with(".exe") { file.to_owned() } else { "setup.exe".into() };
        let publisher = "Microsoft Corporation".into();
        Some(Software { name, found, url, file, args, publisher, ..Default::default() })
    };
    match id {
        "vcredist" => {
            // The runtime has to be at least as new as the compiler.
            let version = compiler.filter(|c| c.starts_with("14.")).unwrap_or_default().to_owned();
            let found = ["SOFTWARE", "SOFTWARE\\WOW6432Node"].map(|root| Sign::Registry {
                key: format!("HKLM\\{root}\\Microsoft\\VisualStudio\\14.0\\VC\\Runtimes\\{arch}"),
                name: "Version".into(),
                version: version.clone(),
            });
            let url = format!("https://aka.ms/vc14/vc_redist.{arch}.exe");
            microsoft("Microsoft Visual C++ Runtime".into(), found.to_vec(), url, quiet)
        }
        "webview2" => {
            let client = "Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
            let found = ["HKLM\\SOFTWARE\\WOW6432Node", "HKLM\\SOFTWARE", "HKCU\\Software"].map(|root| {
                let key = format!("{root}\\{client}");
                Sign::Registry { key, name: "pv".into(), version: String::new() }
            });
            let url = "https://go.microsoft.com/fwlink/p/?LinkId=2124703".into();
            let args = ["/silent", "/install"].map(str::to_owned).to_vec();
            microsoft("Microsoft Edge WebView2 Runtime".into(), found.to_vec(), url, args)
        }
        _ => {
            let (kind, version) = id.rsplit_once('-')?;
            let major: u32 = version.parse().ok().filter(|v| *v >= 5)?;
            let (name, folder, file) = match kind {
                "dotnet" => ("Runtime", "Microsoft.NETCore.App", "dotnet-runtime"),
                "dotnet-desktop" => {
                    ("Desktop Runtime", "Microsoft.WindowsDesktop.App", "windowsdesktop-runtime")
                }
                "aspnetcore" => ("ASP.NET Core Runtime", "Microsoft.AspNetCore.App", "aspnetcore-runtime"),
                _ => return None,
            };
            let found = vec![Sign::Path(format!("{{programs}}/dotnet/shared/{folder}/{major}.*"))];
            let url = format!("https://aka.ms/dotnet/{major}.0/{file}-win-{arch}.exe");
            microsoft(format!("Microsoft .NET {major} {name}"), found, url, quiet)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_software_is_complete() {
        let windows = "windows-arm64".parse().unwrap();
        for id in KNOWN {
            let software = known(id, windows, Some("14.44")).unwrap_or_else(|| panic!("{id}"));
            assert!(software.url.starts_with("https://") && !software.found.is_empty());
            assert!(software.file.ends_with(".exe") && !software.args.is_empty());
            assert!(known(id, "linux-x64".parse().unwrap(), None).is_none(), "only for Windows");
        }
        let name = known("dotnet-desktop-9", windows, None).unwrap().name;
        assert_eq!(name, "Microsoft .NET 9 Desktop Runtime");
        for wrong in ["dotnet", "dotnet-x", "java-21", "dotnet-4"] {
            assert!(known(wrong, windows, None).is_none(), "{wrong}");
        }
    }
}
