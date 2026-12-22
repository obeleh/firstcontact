#[cfg(feature = "client")]
mod client;
mod injury;
mod net;
#[cfg(feature = "client")]
mod playback;
mod sim;
#[cfg(feature = "client")]
mod update;
fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let mode = args.next();
    let address = args.next().unwrap_or_else(|| "127.0.0.1:4762".into());
    match mode.as_deref() {
        #[cfg(feature = "client")]
        Some("--update" | "--update-assets") => {
            update::update(mode.as_deref() == Some("--update-assets"))
        }
        Some("--server") => net::serve(&address),
        #[cfg(feature = "client")]
        Some("--connect") => {
            client::run(Some(net::Client::connect(&address)?));
            Ok(())
        }
        #[cfg(feature = "client")]
        None => {
            client::run(None);
            Ok(())
        }
        _ => {
            return Err(std::io::Error::other(
                "usage: first-contact [--server|--connect] [host:port]",
            ));
        }
    }
}
