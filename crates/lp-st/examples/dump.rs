//! Prints the CST and diagnostics of a file: `cargo run -p lp-st --example dump -- FILE [scl|st] [body]`.
#![allow(clippy::print_stdout, clippy::disallowed_methods)]

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1) else {
        println!("usage: dump FILE [scl|st] [body]");
        return Ok(());
    };
    let text = std::fs::read_to_string(path)?;
    let dialect = if args.get(2).is_some_and(|d| d == "st") {
        lp_st::Dialect::Iec61131
    } else {
        lp_st::Dialect::SiemensScl
    };
    let options = lp_st::ParseOptions::new(dialect);
    let parse = if args.get(3).is_some_and(|m| m == "body") {
        lp_st::parse_statements(&text, &options)
    } else {
        lp_st::parse(&text, &options)
    };
    print!("{}", parse.debug_dump());
    Ok(())
}
