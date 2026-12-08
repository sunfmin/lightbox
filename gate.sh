#!/usr/bin/env bash
# The definition of "may land": the same wherever it runs.
set -euo pipefail
cd "$(dirname "$0")"

# The whole gate runs on rustup's nightly that the installed flux-toolchain
# names, the one Flux runs on, whatever the shell that started it has on its
# PATH: a Homebrew `cargo` ahead of rustup's lacks rustup's components. It
# moves when the toolchain moves; verify.sh refuses one rustup lacks, naming
# the line that installs it. Flux's attributes expand to nothing elsewhere, so
# a release still builds on stable.
PATH="$HOME/.cargo/bin:$PATH"
RUSTUP_TOOLCHAIN=$(./verify.sh --toolchain)
export PATH RUSTUP_TOOLCHAIN

cargo fmt --all --check

# Flux runs first, alone, before anything else is built: run beside the tests
# it shares the cores with every one of them, and how long it took says more of
# them than of it. verify.sh stops a solver query of one function past twenty
# seconds as an error naming it, checks on past an error so one run names every
# slow function, and times each function; with --gate it fails unless every
# function of every Flux crate is checked, none trusted or ignored.
./verify.sh --gate

cargo clippy --workspace --all-targets --quiet -- -D warnings

# The workspace compiles for Linux and Windows, as the cut builds them, on
# the release's own toolchain: this Mac builds only macOS above, and a use of
# `std::os::unix` unguarded by `#[cfg(unix)]` would fail only the cut.
# release.sh is the one home of the platforms and the toolchain.
packaging/release.sh check >/dev/null

# The documents: each registered under its kind, within its budget, and what
# it points at there (`docfit check --help`).
docfit check

# The pages' own flows under qa/: each one's script the one that passed its
# trial, no defect left without an end, and lightbox.flows.json as
# `trot-cli lightbox flows` writes it (`trot-cli check --help`). It runs no
# browser: `trot-cli replay` does, outside the gate.
trot-cli check --open

# Each stand-in truefit.toml declares answers its cases (`truefit --help`,
# "truefit contract"); with none declared yet, the first one declared is
# held here.
truefit contract

# The tests, the real binary's among them, run by slimfit in place of
# `cargo nextest run`: it holds the change to its baseline (`slimfit help
# factorium`).
slimfit check

# The doctests, which nextest does not run.
cargo test --quiet --doc --workspace

# The three builds of the one binary: all-in-one and the client, which links
# no store, here, and the server below, which serves the tests.
cargo clippy -p lightbox --all-targets --quiet --all-features -- -D warnings
cargo clippy -p lightbox --all-targets --quiet --no-default-features --features remote -- -D warnings
cargo build --quiet -p lightbox --features local,serve,remote
cargo build --quiet -p lightbox --no-default-features --features remote
if cargo tree -p lightbox --no-default-features --features remote -e normal | grep -q rusqlite; then
    echo "gate: the client build links rusqlite: only lightbox-service may take the runtime's db" >&2
    exit 1
fi

# The same tests against a server on loopback, from the client build and from
# the all-in-one build: each answers as it does in-process.
served=$(mktemp -d)
server=
# The server is killed and reaped quietly: its exit status, 143, is no failure.
trap 'test -z "$server" || { kill "$server" && wait "$server"; } 2>/dev/null || true; rm -rf "$served"' EXIT
cargo build --quiet -p lightbox --no-default-features --features serve
cp "${CARGO_TARGET_DIR:-target}/debug/lightbox" "$served/lightbox"
# Each run of the served binary has a home of its own, made empty here, never
# the HOME of whoever runs the gate: nothing installed for them reaches its
# answers.
mkdir "$served/home"
store="$served/store.db"
HOME="$served/home" "$served/lightbox" serve --listen 127.0.0.1:0 --db "$store" >"$served/serving" &
server=$!
for _ in $(seq 100); do
    grep -q serving "$served/serving" && break
    sleep 0.1
done
url=$(sed -n 's/.*"serving":"\([^"]*\)".*/\1/p' "$served/serving")
if [ -z "$url" ]; then
    echo "gate: lightbox serve did not say where it listens: $(cat "$served/serving")" >&2
    exit 1
fi
LIGHTBOX_SERVER=$url cargo nextest run -p lightbox --no-default-features --features remote
LIGHTBOX_SERVER=$url cargo nextest run -p lightbox --features local,serve,remote
