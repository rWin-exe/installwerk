//! An installed program finds a new version on the web, checks it and installs it.
//!
//! The files come from this computer, which only runtimes for development accept. So there is nothing to do
//! with finished ones.

mod common;

use common::{EXE, Test};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::PathBuf,
    thread,
};

/// Offers a folder like any web space would. Returns the address.
fn serve(folder: PathBuf) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines.next().and_then(Result::ok).unwrap_or_default();
            while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
            let path = request.split(' ').nth(1).unwrap_or("/").trim_start_matches('/').to_owned();
            let (state, body) = match fs::read(folder.join(path)) {
                Ok(body) => ("200 OK", body),
                Err(_) => ("404 Not Found", Vec::new()),
            };
            let head =
                format!("HTTP/1.1 {state}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body));
        }
    });
    address
}

#[test]
fn an_installed_program_updates_itself() {
    if env::var_os("INSTALLWERK_RUNTIMES").is_some() {
        return;
    }
    let t = Test::new("updates");
    let address = serve(t.path("out"));
    t.write("dist/notes.txt", "one");
    t.write("news.txt", "Much faster.\n");
    t.write(
        "installwerk.toml",
        &format!(
            "# A comment that has to stay\n[app]\nid = \"{}\"\nname = \"Updates\"\nversion = \"0\"\n\
             [[files]]\nfrom = \"dist\"\n\
             [publish]\nurl = \"{address}\"\nupdates = \"daily\"\nnews = \"news.txt\"\n",
            t.id
        ),
    );
    // Without a key, nothing gets built.
    let check = t.command(env!("CARGO_BIN_EXE_installwerk"), &["build"]);
    assert!(String::from_utf8_lossy(&check.stderr).contains("updates need a key"));
    assert!(t.installwerk(&["key"]).contains("Keep a copy"));
    let project = fs::read_to_string(t.path("installwerk.toml")).unwrap();
    assert!(project.contains("# A comment") && project.contains("key = \""), "{project}");

    let app = t.path("app");
    let first = t.build("1.0");
    assert_eq!(t.run(&first, &["--silent", "--folder", app.to_str().unwrap()]), 0);
    let maintenance = t.state().join(format!("uninstall{EXE}"));
    assert_eq!(t.run(&maintenance, &["--check-update"]), 0, "it is the latest version");
    if cfg!(target_os = "linux") {
        // The search starts when somebody logs in.
        let mut entries = fs::read_dir(t.path("home/.config/autostart")).unwrap();
        let entry = fs::read_to_string(entries.next().unwrap().unwrap().path()).unwrap();
        assert!(entry.contains("uninstall\" \"--offer-update\""), "{entry}");
    }

    // The new version is offered as soon as its files are on the web.
    t.write("dist/notes.txt", "two");
    t.build("2.0");
    let out = t.command(&maintenance, &["--check-update"]);
    assert_eq!(out.status.code(), Some(11));
    let news: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(news, serde_json::json!({ "version": "2.0", "news": "Much faster." }));

    // Files that were exchanged on the web server are refused.
    let feed = t.path("out/updates.update.json");
    let good = fs::read_to_string(&feed).unwrap();
    fs::write(&feed, good.replace("Much faster", "Much better")).unwrap();
    assert_eq!(t.run(&maintenance, &["--update", "--silent"]), 1);
    fs::write(&feed, &good).unwrap();
    let mut files = fs::read_dir(t.path("out")).unwrap().map(|e| e.unwrap().path());
    let installer = files.find(|p| p.to_string_lossy().contains("-2.0-")).unwrap();
    let genuine = fs::read(&installer).unwrap();
    let mut wrong = genuine.clone();
    *wrong.last_mut().unwrap() ^= 1;
    fs::write(&installer, wrong).unwrap();
    assert_eq!(t.run(&maintenance, &["--update", "--silent"]), 1);
    assert_eq!(fs::read_to_string(app.join("notes.txt")).unwrap(), "one");

    fs::write(&installer, genuine).unwrap();
    assert_eq!(t.run(&maintenance, &["--update", "--silent"]), 0);
    assert_eq!(fs::read_to_string(app.join("notes.txt")).unwrap(), "two", "in the same folder as before");
    assert_eq!(t.run(&maintenance, &["--check-update"]), 0);

    // Somebody else's key cannot publish updates for this program.
    let project = fs::read_to_string(t.path("installwerk.toml")).unwrap();
    let line = project.lines().find(|l| l.starts_with("key = ")).unwrap();
    fs::write(t.path("installwerk.toml"), project.replace(&format!("{line}\n"), "")).unwrap();
    t.installwerk(&["key"]);
    fs::remove_file(&feed).unwrap();
    t.build("3.0");
    assert_eq!(t.run(&maintenance, &["--check-update"]), 1);

    assert_eq!(t.run(&maintenance, &["--silent"]), 0);
    assert!(!app.exists());
}

/// Packages for Alpine Linux contain other programs, so they are built in a second step.
#[test]
fn a_part_of_a_project_with_updates_can_be_built_alone() {
    let t = Test::new("parts");
    t.write("dist/notes.txt", "one");
    let project = |formats: &str| {
        format!(
            "[app]\nid = \"{}\"\nname = \"Parts\"\nversion = \"1.0\"\n[[files]]\nfrom = \"dist\"\n\
             [build]\ntargets = [\"linux-x64\", \"windows-x64\"]\nformats = [{formats}]\n\
             [publish]\nurl = \"https://acme.example\"\nupdates = \"daily\"\nmanagers = [\"winget\"]\n",
            t.id
        )
    };
    t.write("installwerk.toml", &project("\"installer\", \"apk\""));
    t.installwerk(&["key"]);
    let text = t.installwerk(&["build", "--target", "linux-x64", "--format", "apk"]);
    assert!(text.contains("parts-1.0-r0.x86_64.apk") && !text.contains("warning"), "{text}");

    // The project as a whole does need the installer.
    t.write("installwerk.toml", &project("\"apk\""));
    t.installwerk(&["key"]);
    let check = t.command(env!("CARGO_BIN_EXE_installwerk"), &["check"]);
    let text = String::from_utf8_lossy(&check.stderr);
    assert!(!check.status.success(), "{text}");
    for part in ["updates need the installer", "WinGet needs the installer for Windows"] {
        assert!(text.contains(part), "{text}");
    }
}
