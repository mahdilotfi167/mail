use std::process::ExitCode;

use spike_ntlm::config::{ParseOutcome, help_text, parse_args};
use spike_ntlm::{diagnostic, run};

fn main() -> ExitCode {
    let cli = match parse_args(std::env::args()) {
        Ok(cli) => cli,
        Err(ParseOutcome::Help) => {
            print!("{}", help_text());
            return ExitCode::SUCCESS;
        }
        Err(ParseOutcome::Version) => {
            println!("spike-ntlm {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(ParseOutcome::Error(message)) => {
            eprintln!("spike-ntlm: {message}\n\n{}", help_text());
            return ExitCode::from(2);
        }
    };

    if !cli.execute {
        // Plan mode is intentionally credential-free: it never reads the
        // password environment variable and never opens a socket.
        let config = match cli.into_run_config() {
            Ok(config) => config,
            Err(error) => {
                eprintln!(
                    "spike-ntlm: {error}\n\nPlan mode needs --user to describe the run; add --execute only when you are ready for traffic."
                );
                return ExitCode::from(2);
            }
        };
        let report = diagnostic::plan(&config);
        print_report(&report);
        eprintln!("spike-ntlm: plan only; no network traffic. Add --execute to run.");
        return ExitCode::SUCCESS;
    }

    let config = match cli.into_run_config() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("spike-ntlm: {error}");
            return ExitCode::from(2);
        }
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("spike-ntlm: cannot start Tokio runtime: {error}");
            return ExitCode::from(2);
        }
    };

    let report = runtime.block_on(run(config));
    print_report(&report);
    match report.passed {
        Some(true) => ExitCode::SUCCESS,
        Some(false) => ExitCode::from(1),
        None => ExitCode::from(2),
    }
}

fn print_report(report: &spike_ntlm::Report) {
    match serde_json::to_string_pretty(report) {
        Ok(json) => println!("{json}"),
        Err(error) => eprintln!("spike-ntlm: cannot encode report: {error}"),
    }
}
