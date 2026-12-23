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
cargo clippy --all-targets -- -D warnings
```

## Expectations for changes

- Every fix and every feature comes with a test that fails without it.
- A new setting needs a default that is right for most projects, an entry in the reference and an error
  message that tells people how to fix a wrong value.
- Everything the installer changes on a system must be undone by rollback and by uninstalling.
- Messages to users are written in plain language, without internal terms.

## Conduct

Be friendly and factual. Assume good intentions, and criticise the code, not the person.
