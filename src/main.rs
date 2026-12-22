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
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    #[cfg(feature = "client")]
    let latency = latency_arg(&mut args)?;
    let mut args = args.into_iter();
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
            client::run(
                Some(net::Client::with_latency(&address, latency)?),
                false,
                latency,
            );
            Ok(())
        }
        #[cfg(feature = "client")]
        None | Some("--lobby") => {
            client::run(None, mode.is_some(), latency);
            Ok(())
        }
        _ => {
            return Err(std::io::Error::other(
                "usage: first-contact [--server|--connect] [host:port]",
            ));
        }
    }
}

#[cfg(feature = "client")]
fn latency_arg(args: &mut Vec<String>) -> std::io::Result<u64> {
    let Some(index) = args.iter().position(|a| a == "--latency-ms") else {
        return Ok(0);
    };
    let invalid = || std::io::Error::other("use --connect HOST:PORT --latency-ms 0..1000");
    let ms = args
        .get(index + 1)
        .and_then(|v| v.parse().ok())
        .filter(|v: &u64| *v <= 1000)
        .ok_or_else(invalid)?;
    args.drain(index..=index + 1);
    if !matches!(
        args.first().map(String::as_str),
        Some("--connect" | "--lobby")
    ) || args.len() > 2
    {
        return Err(invalid());
    }
    Ok(ms)
}
#[cfg(all(test, feature = "client"))]
#[test]
fn latency_is_opt_in() {
    let mut args = vec!["--connect".into(), "localhost:4762".into()];
    assert_eq!(latency_arg(&mut args).unwrap(), 0);
    args.extend(["--latency-ms".into(), "60".into()]);
    assert_eq!(latency_arg(&mut args).unwrap(), 60);
    assert_eq!(args.len(), 2);
    args.push("--latency-ms".into());
    assert!(latency_arg(&mut args).is_err());
}
