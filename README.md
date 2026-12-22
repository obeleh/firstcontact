# First Contact

Download a [preview](https://github.com/obeleh/firstcontact/releases) for Windows x64, Apple Silicon (arm64) or Intel Mac (x64). Extract the entire ZIP into its own folder. Keep the assets folder and its credits beside the executable.

Open first-contact.exe on Windows or run `./first-contact` from Terminal on macOS to play offline. These previews have no publisher signature or Apple notarization.

To join a server, run `./first-contact --connect HOST:4762` or `.\first-contact.exe --connect HOST:4762` in PowerShell. Use matching client and server revisions.

## Linux server

Run `docker run --rm -p 4762:4762 ghcr.io/obeleh/firstcontact:latest` on amd64 or arm64. The server listens on TCP 4762. Use the full Git commit in place of latest to pin a build.

To build the image locally on Linux, run `cargo build --locked --release --no-default-features` then `docker build -f Dockerfile target/release`.
