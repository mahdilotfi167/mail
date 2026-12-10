use mock_exchange::{AuthMode, MockConfig, MockServer, Seed};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut listen = "127.0.0.1:8080".to_owned();
    let mut user = std::env::var("MOCK_EXCHANGE_USER").unwrap_or_else(|_| "mock".to_owned());
    let mut password =
        std::env::var("MOCK_EXCHANGE_PASSWORD").unwrap_or_else(|_| "mock".to_owned());
    let mut ntlm = false;
    let mut none = false;
    let mut seed = Seed::Synthetic;
    let mut dump = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--listen" => listen = args.next().unwrap_or_else(|| listen.clone()),
            "--user" => user = args.next().unwrap_or_else(|| user.clone()),
            "--password" => password = args.next().unwrap_or_else(|| password.clone()),
            "--ntlm" => ntlm = true,
            "--none" | "--no-auth" => none = true,
            "--empty" => seed = Seed::Empty,
            "--dump" => {
                dump = Some(std::path::PathBuf::from(
                    args.next().ok_or("--dump requires a directory")?,
                ))
            }
            "--help" | "-h" => {
                println!(
                    "mock-exchange — local EWS SOAP server\n\n\
                     USAGE: mock-exchange [OPTIONS]\n\n\
                     OPTIONS:\n\
                       --listen ADDR    bind address (default 127.0.0.1:8080)\n\
                       --user USER      Basic/NTLM user (default mock, or MOCK_EXCHANGE_USER)\n\
                       --password PASS  Basic/NTLM password (default mock, or MOCK_EXCHANGE_PASSWORD)\n\
                       --ntlm           require NTLM instead of Basic\n\
                       --none, --no-auth  disable authentication (loopback only)\n\
                       --empty          start with no seed data\n\
                       --dump DIR       serve a mailbox dump (loopback only)\n\
                       -h, --help       show this help\n\n\
                     Endpoint: http://<listen>/EWS/Exchange.asmx\n\
                     No real Exchange server or credentials are used."
                );
                return Ok(());
            }
            other => {
                eprintln!("unknown argument {other}; use --help");
                std::process::exit(2);
            }
        }
    }

    if none
        && !listen
            .parse::<std::net::SocketAddr>()
            .is_ok_and(|addr| addr.ip().is_loopback())
    {
        return Err("--none requires a numeric loopback listen address".into());
    }

    if dump.is_some() && seed == Seed::Empty {
        return Err("--dump and --empty cannot be combined".into());
    }
    let auth = if none {
        AuthMode::None
    } else if ntlm {
        AuthMode::Ntlm {
            user: user.clone(),
            password: password.clone(),
        }
    } else {
        AuthMode::Basic {
            username: user.clone(),
            password: password.clone(),
        }
    };
    let config = MockConfig { listen, auth, seed };
    let server = match dump {
        Some(root) => MockServer::start_dump(config, &root).await?,
        None => MockServer::start(config).await?,
    };
    let endpoint = server.endpoint().clone();
    println!("mock-exchange listening on {endpoint}");
    if none {
        println!("authentication: none");
    } else if ntlm {
        println!("authentication: NTLM (test mode)");
    } else {
        println!("authentication: Basic");
    }
    println!("user: {user}");
    println!("press Ctrl+C to stop");

    tokio::signal::ctrl_c().await?;
    server.shutdown().await;
    Ok(())
}
