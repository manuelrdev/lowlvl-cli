// SPDX-License-Identifier: Apache-2.0
//! Test double that impersonates `arduino-cli` and compilers so the engine's
//! integration tests run without any real toolchain installed.

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let code = match a.as_slice() {
        ["version", ..] => {
            println!(r#"{{"Application":"arduino-cli","VersionString":"1.1.1","Commit":"fake"}}"#);
            0
        }
        ["board", "list", ..] => {
            println!(
                r#"{{"detected_ports":[{{"matching_boards":[{{"name":"Arduino Uno","fqbn":"arduino:avr:uno"}}],"port":{{"address":"/dev/ttyACM0","label":"/dev/ttyACM0","protocol":"serial","properties":{{"vid":"0x2341","pid":"0x0043"}}}}}}]}}"#
            );
            0
        }
        ["compile", ..] => {
            println!(
                r#"{{"compiler_out":"","compiler_err":"/s/blink/blink.ino: In function 'void loop()':\n/s/blink/blink.ino:42:15: error: expected ';' before 'digitalWrite'\n","success":false,"error":"exit status 1"}}"#
            );
            1
        }
        ["core", "install", "--", _] => 0,
        ["echo-args", rest @ ..] => {
            println!("{}", rest.join("|"));
            0
        }
        ["--version"] => {
            println!("fake-tool 9.9.9");
            0
        }
        ["lines", n] => {
            let n: usize = n.parse().unwrap_or(0);
            let mut out = std::io::stdout().lock();
            for i in 0..n {
                let _ = writeln!(out, "line {i}");
            }
            eprintln!("done\r");
            0
        }
        ["fail"] => {
            eprintln!("Error: something went wrong");
            3
        }
        ["sleep"] => {
            std::thread::sleep(std::time::Duration::from_secs(30));
            0
        }
        _ => {
            eprintln!("fake_tool: unknown args {a:?}");
            64
        }
    };
    std::process::exit(code);
}
