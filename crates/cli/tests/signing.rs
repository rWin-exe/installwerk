//! Installers and uninstallers with a digital signature, checked with the tools of each system.
//!
//! Uses the runtimes in the folder `INSTALLWERK_RUNTIMES`; without them there is nothing to sign.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Test(tempfile::TempDir, String);

impl Test {
    fn new(signing: &str) -> Option<Test> {
        env::var_os("INSTALLWERK_RUNTIMES")?;
        let id = format!("installwerk-test-signed-{}", std::process::id());
        let test = Test(tempfile::tempdir().unwrap(), id);
        fs::create_dir(test.path("dist")).unwrap();
        fs::write(test.path("dist/notes.cmd"), "@echo hello\r\n").unwrap();
        let project = format!(
            "[app]\nid = \"{}\"\nname = \"Signed\"\nversion = \"1.0\"\npublisher = \"Acme\"\n\
             [[files]]\nfrom = \"dist\"\n[signing]\n{signing}\n",
            test.1
        );
        fs::write(test.path("installwerk.toml"), project).unwrap();
        Some(test)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    /// Runs a program that has to succeed and returns what it says.
    fn run(&self, program: impl AsRef<Path>, args: &[&str]) -> String {
        let program = program.as_ref();
        let mut command = Command::new(program);
        command.args(args).current_dir(self.0.path());
        if cfg!(unix) {
            command.env("HOME", self.path("home")).env_remove("XDG_DATA_HOME");
        }
        // Another version of the shell may have started the tests and left its own modules here.
        command.env_remove("PSModulePath");
        let out = command.output().unwrap_or_else(|e| panic!("{}: {e}", program.display()));
        let text =
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{} {args:?}\n{text}", program.display());
        text
    }

    fn build(&self, args: &[&str]) -> PathBuf {
        self.run(env!("CARGO_BIN_EXE_installwerk"), &[&["build", ".", "--fast"], args].concat());
        let files: Vec<_> = fs::read_dir(self.path("out")).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(files.len(), 1, "{files:?}");
        files.into_iter().next().unwrap()
    }
}

/// Everything in one place: whoever signs may also write a separate file.
#[test]
fn any_program_can_sign() {
    let copy = if cfg!(windows) { "cmd /c copy /b" } else { "cp" };
    let Some(test) = Test::new(&format!("linux = '{copy} \"{{file}}\" \"{{file}}.sig\"'")) else { return };
    let target = ["--target", if cfg!(target_arch = "aarch64") { "linux-arm64" } else { "linux-x64" }];
    test.run(env!("CARGO_BIN_EXE_installwerk"), &[&["build", ".", "--fast"], &target[..]].concat());
    let mut names: Vec<_> = fs::read_dir(test.path("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert!(names.len() == 2 && names[1] == format!("{}.sig", names[0]), "{names:?}");

    fs::remove_dir_all(test.path("out")).unwrap();
    test.build(&[&target[..], &["--unsigned"]].concat());
}

#[test]
#[cfg(windows)]
fn windows_accepts_the_signatures() {
    // A certificate has to be created for this, which only the automatic tests do.
    if env::var_os("INSTALLWERK_TEST_ADMIN").is_none() {
        return;
    }
    let sign = "windows = 'powershell -NoProfile -ExecutionPolicy Bypass -File sign.ps1 \"{file}\"'";
    let Some(test) = Test::new(sign) else { return };
    let shell = |command: &str| {
        let command = format!("$ErrorActionPreference = 'Stop'; {command}");
        test.run("powershell", &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &command])
    };
    let print = shell(
        "(New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Installwerk Test' \
         -CertStoreLocation Cert:\\CurrentUser\\My).Thumbprint",
    );
    let print = print.trim();
    let script = format!(
        "$c = Get-Item Cert:\\CurrentUser\\My\\{print}\n\
         $r = Set-AuthenticodeSignature -FilePath $args[0] -Certificate $c -HashAlgorithm SHA256\n\
         if (-not $r.SignerCertificate) {{ exit 1 }}\n"
    );
    fs::write(test.path("sign.ps1"), script).unwrap();
    let setup = test.build(&[]);
    // Nobody trusts this certificate, but the signature must belong to the file.
    let state = |file: &Path| {
        shell(&format!(
            "$s = Get-AuthenticodeSignature '{}'; \"$($s.Status) $($s.SignerCertificate.Subject)\"",
            file.display()
        ))
    };
    let installer = state(&setup);
    test.run(&setup, &["--silent"]);
    let base = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join("Installwerk").join(&test.1);
    let uninstaller = state(&base.join("uninstall.exe"));
    test.run(base.join("uninstall.exe"), &["--silent"]);

    fs::remove_dir_all(test.path("out")).unwrap();
    let package = test.build(&["--format", "msi"]);
    let signed = state(&package);
    // The signature is inside of the package, and Windows can still read it.
    for what in ["/i", "/x"] {
        test.run("msiexec", &[what, package.to_str().unwrap(), "/qn"]);
        let program = Path::new("C:\\Program Files\\Signed\\notes.cmd");
        assert_eq!(program.is_file(), what == "/i", "{what}");
    }
    shell(&format!("Remove-Item Cert:\\CurrentUser\\My\\{print}"));
    for state in [installer, uninstaller, signed] {
        assert_eq!(state.trim(), "UnknownError CN=Installwerk Test");
    }
}

#[test]
#[cfg(target_os = "macos")]
fn macos_accepts_the_signatures() {
    // Without a certificate, the signature only protects against changes.
    let Some(test) = Test::new("macos = 'codesign --force --sign - \"{file}\"'") else { return };
    let archive = test.build(&["--format", "installer"]);
    test.run("ditto", &["-x", "-k", archive.to_str().unwrap(), "unpacked"]);
    let app = "unpacked/Install Signed.app";
    test.run("codesign", &["--verify", "--strict", "--deep", "--verbose=2", app]);
    assert!(test.path(app).join("Contents/_CodeSignature/CodeResources").is_file());
    test.run(test.path(app).join("Contents/MacOS/installer"), &["--silent"]);
    let state = test.path("home/Library/Application Support/Installwerk").join(&test.1);
    test.run(state.join("uninstall"), &["--silent"]);

    fs::remove_dir_all(test.path("out")).unwrap();
    let image = test.build(&["--format", "dmg"]);
    test.run("codesign", &["--verify", "--strict", image.to_str().unwrap()]);
    test.run("hdiutil", &["verify", image.to_str().unwrap()]);
}

#[test]
#[cfg(target_os = "linux")]
fn signatures_for_windows_are_valid_on_linux() {
    let known = Command::new("osslsigncode").arg("--version").output().is_ok();
    let Some(test) = Test::new("windows = 'sh sign.sh {file}'").filter(|_| known) else { return };
    let subject = ["-subj", "/CN=Installwerk Test", "-addext", "extendedKeyUsage=codeSigning"];
    let key = ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "key.pem", "-out", "cert.pem"];
    test.run("openssl", &[&key[..], &subject[..]].concat());
    let script = "osslsigncode sign -certs cert.pem -key key.pem -h sha256 -in \"$1\" -out \"$1.new\" \
                  && mv \"$1.new\" \"$1\"\n";
    fs::write(test.path("sign.sh"), script).unwrap();
    for format in ["installer", "msi"] {
        let file = test.build(&["--target", "windows-x64", "--format", format]);
        test.run("osslsigncode", &["verify", "-CAfile", "cert.pem", "-in", file.to_str().unwrap()]);
        fs::remove_dir_all(test.path("out")).unwrap();
    }
}
