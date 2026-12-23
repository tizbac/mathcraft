use std::io::{self, BufRead, Write};

use mathcraft_cas::Engine;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut engine = Engine::new();
    let mut had_input = false;
    for arg in &mut args {
        had_input = true;
        print_response(&mut engine, &arg);
    }
    if !had_input {
        let stdin = io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            print_response(&mut engine, &line);
        }
    }
}

fn print_response(engine: &mut Engine, input: &str) {
    let response = engine.evaluate(input);
    for output in &response.outputs {
        println!("{}", output.text);
    }
    if let Some(error) = &response.error {
        let _ = writeln!(io::stderr(), "error: {}", error);
    }
    let _ = io::stdout().flush();
}
