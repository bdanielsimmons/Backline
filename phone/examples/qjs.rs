//! The iPhone app's QuickJS (src/qjs.rs) as a program shaped like QuickJS's own qjs, so yt-dlp on the PC can use it
//! (`--js-runtimes quickjs:<this>`): proves the iPhone's way of working out YouTube's challenges.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("QuickJS version 2025-04-26");
        std::process::exit(1);
    }
    let Some(file) = args.iter().position(|a| a == "--script").and_then(|i| args.get(i + 1)) else {
        eprintln!("usage: qjs --script <file.js>");
        std::process::exit(2);
    };
    let src = std::fs::read_to_string(file).unwrap_or_default();
    // (QJS_DUMP=<file>: a copy of the script kept, to run again by hand)
    if let Ok(d) = std::env::var("QJS_DUMP") {
        let _ = std::fs::write(d, &src);
    }
    #[cfg(windows)]
    {
        let out = std::thread::Builder::new().stack_size(64 << 20).spawn(move || backline_phone::qjs::eval(&src)).unwrap().join().unwrap();
        match out {
            Ok(s) => print!("{}", s),
            Err(e) => {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        }
    }
}
