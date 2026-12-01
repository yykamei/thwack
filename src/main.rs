use std::env;
use std::io::{IsTerminal, stderr, stdout};

use thwack::{DefaultTerminal, Outcome, run, safe_exit};

fn main() {
    let mut out = stdout();
    let err = stderr();
    let interactive = std::io::stdin().is_terminal() && out.is_terminal();
    match run(env::args_os(), DefaultTerminal, &mut out, interactive) {
        Ok(Outcome::Success) => safe_exit(0, out, err),
        Ok(Outcome::NoMatch) => safe_exit(1, out, err),
        Err(e) if e.is_broken_pipe() => safe_exit(0, out, err),
        Err(e) => {
            eprintln!("{}", e); // TODO: Write a more readable error message.
            safe_exit(e.exit_code, out, err);
        }
    }
}
