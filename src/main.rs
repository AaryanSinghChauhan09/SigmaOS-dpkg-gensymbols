//! `sigmaos-dpkg-gensymbols` — CLI entry point.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use sigmaos_dpkg_gensymbols::{run, write_output, GenSymbolsOptions, OutputTarget};

const VERSION: &str = "0.1.0";

fn usage() {
    eprintln!(
        "Usage: sigmaos-dpkg-gensymbols [<option>…]\n\
         \n\
         Options:\n\
           -l<library-path>         add directory to private shared library search list.\n\
           -p<package>              generate symbols file for package.\n\
           -P<package-build-dir>    temporary build directory instead of debian/tmp.\n\
           -e<library>              explicitly list libraries to scan.\n\
           -v<version>              version of the packages.\n\
           -c<level>                check level 0-4 (default 1).\n\
           -q                       quiet.\n\
           -I<file>                 reference symbols file.\n\
           -O[<file>]               write to stdout or file.\n\
           -t                       template mode.\n\
           -V                       verbose.\n\
           -a<arch>                 assume arch.\n\
           -d                       debug.\n\
           -?, --help               show this help.\n\
               --version            show version."
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut opts = GenSymbolsOptions::default();
    let mut i = 0;

    while i < args.len() {
        let arg = &args[i];
        if arg == "-?" || arg == "--help" {
            usage();
            return ExitCode::SUCCESS;
        }
        if arg == "--version" {
            println!("Debian sigmaos-dpkg-gensymbols version {VERSION}.");
            return ExitCode::SUCCESS;
        }
        if arg == "-q" {
            opts.quiet = true;
        } else if arg == "-t" {
            opts.template_mode = true;
        } else if arg == "-V" {
            opts.verbose = true;
        } else if arg == "-d" {
            opts.debug = true;
        } else if let Some(rest) = arg.strip_prefix("-p") {
            opts.package = Some(rest.to_string());
        } else if let Some(rest) = arg.strip_prefix("-P") {
            opts.build_dir = PathBuf::from(rest);
        } else if let Some(rest) = arg.strip_prefix("-e") {
            opts.explicit_libs.push(rest.to_string());
        } else if let Some(rest) = arg.strip_prefix("-v") {
            opts.version = Some(rest.to_string());
        } else if let Some(rest) = arg.strip_prefix("-c") {
            match rest.parse::<u32>() {
                Ok(n) if n <= 4 => opts.check_level = n,
                _ => {
                    eprintln!("sigmaos-dpkg-gensymbols: check level must be 0-4");
                    return ExitCode::from(2);
                }
            }
        } else if let Some(rest) = arg.strip_prefix("-I") {
            opts.input_file = Some(PathBuf::from(rest));
        } else if let Some(rest) = arg.strip_prefix("-O") {
            opts.output_file = Some(if rest.is_empty() {
                OutputTarget::Stdout
            } else {
                OutputTarget::File(PathBuf::from(rest))
            });
        } else if let Some(rest) = arg.strip_prefix("-a") {
            opts.arch = Some(rest.to_string());
        } else if let Some(rest) = arg.strip_prefix("-l") {
            opts.lib_dirs.push(rest.to_string());
        } else {
            eprintln!("sigmaos-dpkg-gensymbols: unknown option {arg}");
            return ExitCode::from(2);
        }
        i += 1;
    }

    match run(&opts) {
        Err(e) => {
            eprintln!("sigmaos-dpkg-gensymbols: error: {e}");
            ExitCode::from(2)
        }
        Ok(result) => {
            for w in &result.warnings {
                eprintln!("sigmaos-dpkg-gensymbols: warning: {w}");
            }
            let package = opts.package.as_deref().unwrap_or("unknown");
            if let Err(e) = write_output(
                &result.symbols_text,
                opts.output_file.as_ref(),
                &opts.build_dir,
                package,
            ) {
                eprintln!("sigmaos-dpkg-gensymbols: {e}");
                return ExitCode::from(2);
            }
            ExitCode::from(result.exit_code as u8)
        }
    }
}
