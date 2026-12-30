//! The same task, once in plain Rust and once with `bloodline::effects`.
//!
//! Run with `cargo run --example effects_vs_plain`. Both versions write
//! `config.bak`, and both log one line. The point is the signatures: the plain
//! version names `impl FileSystem` and `impl Sink<LogEntry>` at the call site,
//! the effectful one names a `Handler` and lets `run_with` supply the pieces.

use bloodline::effects::{
    run_with, FileSystem, FsError, Handler, LogEntry, MemFs, MemHandler, Sink,
};

/// Plain: the caller says which services this may use.
fn backup_plain(fs: &mut impl FileSystem, log: &mut impl Sink<LogEntry>) -> Result<(), FsError> {
    let mut buf = [0u8; 64];
    let n = fs.read("config.toml", &mut buf)?;
    fs.write("config.bak", &buf[..n])?;
    log.emit(LogEntry::info("backed up config.toml"));
    Ok(())
}

/// Effectful: the body is unchanged; the services come from the handler.
fn backup_effectful<H: Handler>(h: &mut H) -> Result<(), FsError> {
    run_with(h, |fs, log| {
        let mut buf = [0u8; 64];
        let n = fs.get_mut().read("config.toml", &mut buf)?;
        fs.get_mut().write("config.bak", &buf[..n])?;
        log.emit(LogEntry::info("backed up config.toml"));
        Ok(())
    })
}

fn main() {
    let contents = b"port = 8080";

    let mut fs = MemFs::new();
    fs.write("config.toml", contents).unwrap();
    let mut log = Vec::new();
    backup_plain(&mut fs, &mut log).unwrap();
    println!(
        "plain     : backup = {:?}, log = {}",
        fs.peek("config.bak").map(String::from_utf8_lossy),
        log.len()
    );

    let mut handler = MemHandler::new();
    handler.fs().write("config.toml", contents).unwrap();
    backup_effectful(&mut handler).unwrap();
    let ef_backup = handler
        .fs()
        .peek("config.bak")
        .map(|b| String::from_utf8_lossy(b).into_owned());
    println!(
        "effectful : backup = {:?}, log = {}",
        ef_backup,
        handler.log().len()
    );

    assert_eq!(fs.peek("config.bak"), handler.fs().peek("config.bak"));
}
