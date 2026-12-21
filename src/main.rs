//! `sigmaos-dpkg-gensymbols` — CLI entry point.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use sigmaos_dpkg_gensymbols::{expand_explicit_lib, run, GenSymbolsOptions};
use sigmaos_dpkg_shlibs::set_progname;

const VERSION: &str = "1.22.6";

/// $0 as invoked — perl `warn` diagnostics use the full path.
fn prog0() -> String {
    std::env::args_os()
        .next()
        .map(|a| a.to_string_lossy().into_owned())
        .unwrap_or_else(|| "dpkg-gensymbols".to_string())
}

/// basename($0) — perl `Dpkg::PROGNAME` semantics.
fn progname() -> String {
    let s = prog0();
    s.rsplit('/').next().unwrap_or(&s).to_string()
}

fn usage(prog: &str) {
    // printf — stdout, exit 0.
    print!(
        "Usage: {prog} [<option>...]\n\
         \n\
         Options:\n\
         \x20 -l<library-path>         add directory to private shared library search list.\n\
         \x20 -p<package>              generate symbols file for package.\n\
         \x20 -P<package-build-dir>    temporary build directory instead of debian/tmp.\n\
         \x20 -e<library>              explicitly list libraries to scan.\n\
         \x20 -v<version>              version of the packages (defaults to\n\
         \x20                          version extracted from debian/changelog).\n\
         \x20 -c<level>                compare generated symbols file with the reference\n\
         \x20                          template in the debian directory and fail if\n\
         \x20                          difference is too important; level goes from 0 for\n\
         \x20                          no check, to 4 for all checks (default level is 1).\n\
         \x20 -q                       keep quiet and never emit any warnings or\n\
         \x20                          generate a diff between generated symbols\n\
         \x20                          file and the reference template.\n\
         \x20 -I<file>                 force usage of <file> as reference symbols\n\
         \x20                          file instead of the default file.\n\
         \x20 -O[<file>]               write to stdout (or <file>), not .../DEBIAN/symbols.\n\
         \x20 -t                       write in template mode (tags are not\n\
         \x20                          processed and included in output).\n\
         \x20 -V                       verbose output; write deprecated symbols and pattern\n\
         \x20                          matching symbols as comments (in template mode only).\n\
         \x20 -a<arch>                 assume <arch> as host architecture when processing\n\
         \x20                          symbol files.\n\
         \x20 -d                       display debug information during work.\n\
         \x20 -?, --help               show this help message.\n\
         \x20     --version            show the version.\n"
    );
}

fn version(prog: &str) {
    println!("Debian {prog} version {VERSION}.");
    print!(
        "\nThis is free software; see the GNU General Public License version 2 or\n\
         later for copying conditions. There is NO warranty.\n"
    );
}

/// usageerr — warn report(ERROR) + help hint + exit 2.
fn usageerr(prog: &str, msg: &str) -> ! {
    eprintln!("{prog}: error: {msg}");
    eprint!("\nUse --help for program usage information.\n");
    std::process::exit(2);
}

/// Parse argv with the real tool's ordered regex dispatch.
fn parse_args(args: &[String], prog: &str) -> GenSymbolsOptions {
    let mut opts = GenSymbolsOptions::default();
    set_progname(prog);
    for arg in args {
        let a = arg.as_str();
        if let Some(rest) = a.strip_prefix("-p") {
            opts.package = Some(rest.to_string());
        } else if let Some(rest) = a.strip_prefix("-l") {
            opts.lib_dirs.push(rest.to_string());
        } else if a == "-c" {
            opts.compare = 1;
        } else if a.starts_with("-c") && a.len() == 3 && a.as_bytes()[2].is_ascii_digit() {
            opts.compare = (a.as_bytes()[2] - b'0') as i32;
        } else if a == "-q" {
            opts.quiet = true;
        } else if a == "-d" {
            opts.debug = true;
        } else if a.starts_with("-v") && a.len() > 2 {
            opts.version = Some(a[2..].to_string());
        } else if a.starts_with("-e") && a.len() > 2 {
            for f in expand_explicit_lib(&a[2..]) {
                opts.explicit_libs.push(f);
            }
        } else if a.starts_with("-P") && a.len() > 2 {
            opts.build_dir = a[2..].trim_end_matches('/').to_string();
        } else if a == "-O" {
            opts.stdout = true;
        } else if a.starts_with("-I") && a.len() > 2 {
            opts.input_file = Some(a[2..].to_string());
        } else if a.starts_with("-O") && a.len() > 2 {
            opts.output_file = Some(a[2..].to_string());
        } else if a == "-t" {
            opts.template_mode = true;
        } else if a == "-V" {
            opts.verbose = true;
        } else if a.starts_with("-a") && a.len() > 2 {
            opts.arch = Some(a[2..].to_string());
        } else if a == "-?" || a == "--help" {
            usage(prog);
            std::process::exit(0);
        } else if a == "--version" {
            version(prog);
            std::process::exit(0);
        } else {
            usageerr(prog, &format!("unknown option '{a}'"));
        }
    }
    opts
}

fn main() -> ExitCode {
    let prog = progname();
    let prog0 = prog0();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = parse_args(&args, &prog);
    ExitCode::from(run(&opts, &prog0) as u8)
}
