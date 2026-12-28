# Contributing

Thank you for helping. Bug reports, translations, documentation and code are all welcome.

## Before you start

- For anything larger than a small fix, open an issue first so that nobody works in vain.
- Read the principles in the [roadmap](ROADMAP.md). The most common reason to decline an idea is that it
  would make the simple case harder.

## Building

You need a current stable Rust toolchain, nothing else.

```sh
cargo build
cargo test
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

Continuous integration also runs `cargo deny check` (with `cargo-deny`) to look for security advisories,
licence problems and unknown sources.

If your change is about packages or FreeBSD, two scripts try the result on the real system. The first one needs Docker,
the second one QEMU; it starts FreeBSD in a virtual machine.

```sh
cargo run -p installwerk -- build examples/notes --target linux-x64 --format pacman
sh .github/packages.sh examples/notes/out/*.pkg.tar.zst acme-notes /opt/acme-notes/notes

sh .github/freebsd.sh start 14
sh .github/freebsd.sh copy examples/notes/dist
sh .github/freebsd.sh sh examples/notes/dist/freebsd/notes
```

## Expectations for changes

- Every fix and every feature comes with a test that fails without it.
- A new setting needs a default that is right for most projects, an entry in the reference and an error
  message that tells people how to fix a wrong value.
- Everything the installer changes on a system must be undone by rollback and by uninstalling.
- Messages to users are written in plain language, without internal terms.

## Translations

Every language of the wizard is one file in `crates/core/lang`. For a new one, copy `en.json`, translate the
values and enter the language in `crates/core/src/lang.rs`; tests tell what is missing. This draws all pages
in all languages into `target/languages`, where texts that are too long are easy to find:

```sh
cargo test -p installwerk-ui --test wizard -- --ignored every_language
```

The Studio has files of its own in `crates/studio/lang`, and the languages are listed in `crates/studio/src/lang.rs`.
It speaks every language of the wizard, so a new language needs all texts of both. This prints those of the Studio
that are still missing:

```sh
LIST_TEXTS=1 cargo test -p installwerk-studio --lib every_text -- --nocapture
```

A language written from right to left also needs an entry in `is_right_to_left` in `crates/core/src/lang.rs`. The
interface is mirrored by `crates/ui/src/mirror.rs`; anything that must keep its inside, such as a text field,
calls `mirror::keep`. egui cannot write from right to left, so `vendor/epaint` holds a copy of its text engine that
can; [what it changes](vendor/epaint/INSTALLWERK.md).

## Conduct

Be friendly and factual. Assume good intentions, and criticise the code, not the person.
