use std::path::Path;
use std::process::ExitCode;

use comet::demo::demo_module;
use comet::emit::emit_module;
use comet::frontend::parse_module;
use comet::ir::Module;

const DEFAULT_SOURCE: &str = include_str!("../docs/examples/demo.rs");
const DEFAULT_OUT: &str = "dev/out/generated.mjs";

fn main() -> ExitCode {
    // Kullanim:
    //   comet                         -> docs/examples/demo.rs -> dev/out/generated.mjs
    //   comet cikti.mjs               -> varsayilan kaynak -> cikti.mjs
    //   comet kaynak.rs [cikti.mjs]   -> kaynak.rs -> cikti.mjs
    //   comet --ir-demo [cikti.mjs]   -> elle kurulmus IR demosu
    let mut args = std::env::args().skip(1);
    let first = args.next();
    let second = args.next();
    if args.next().is_some() {
        eprintln!("kullanim: comet [kaynak.rs] [cikti.mjs] | comet --ir-demo [cikti.mjs]");
        return ExitCode::FAILURE;
    }

    let (module, out_path) = match first.as_deref() {
        Some("--ir-demo") => (
            demo_module(),
            second.unwrap_or_else(|| DEFAULT_OUT.to_string()),
        ),
        Some(source_path) if source_path.ends_with(".rs") => {
            let source = match std::fs::read_to_string(source_path) {
                Ok(source) => source,
                Err(error) => {
                    eprintln!("kaynak okunamadi ({}): {error}", source_path);
                    return ExitCode::FAILURE;
                }
            };
            let module = match parse_source(&source) {
                Ok(module) => module,
                Err(()) => return ExitCode::FAILURE,
            };
            (module, second.unwrap_or_else(|| DEFAULT_OUT.to_string()))
        }
        Some(out_path) => {
            let module = match parse_source(DEFAULT_SOURCE) {
                Ok(module) => module,
                Err(()) => return ExitCode::FAILURE,
            };
            (module, out_path.to_string())
        }
        None => {
            let module = match parse_source(DEFAULT_SOURCE) {
                Ok(module) => module,
                Err(()) => return ExitCode::FAILURE,
            };
            (module, DEFAULT_OUT.to_string())
        }
    };

    let js = match emit_module(&module) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("derleme hatasi: {error}");
            return ExitCode::FAILURE;
        }
    };

    print!("{js}");

    let path = Path::new(&out_path);
    if let Some(parent) = path.parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            eprintln!("dizin olusturulamadi ({}): {error}", parent.display());
            return ExitCode::FAILURE;
        }
    }
    if let Err(error) = std::fs::write(path, &js) {
        eprintln!("dosya yazilamadi ({}): {error}", path.display());
        return ExitCode::FAILURE;
    }
    eprintln!("yazildi: {}", path.display());
    ExitCode::SUCCESS
}

fn parse_source(source: &str) -> Result<Module, ()> {
    parse_module(source).map_err(|error| {
        eprintln!("on yuz hatasi: {error}");
    })
}
