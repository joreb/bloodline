//! Static effect handlers: capabilities handed to a program, monomorphised.
//!
//! Blood puts effects in the signature: the caller can see what a function may
//! do. Rust has no general effect system on stable, but the reader and writer
//! half of the idea needs none: pass the service in, and say so in the type.
//! There is no runtime, no `dyn`, and nothing to configure.
//!
//! Three pieces:
//!
//! - [`FileSystem`] is a service. A capability [`Cap<FileSystem>`](Cap) is the
//!   permission to touch it, and it is a plain reference, not a global.
//! - [`Sink`] is a place events go, the writer side of the same story.
//! - [`Handler`] supplies both to one run of a program, and [`run_with`] hands
//!   them over. Because the handler is a type parameter, the program is
//!   compiled once per handler, not dispatched at run time.
//!
//! ## The same program, twice
//!
//! Plain Rust first: concrete types in the signature, nothing hidden.
//!
//! ```
//! # use bloodline::effects::{FileSystem, FsError, LogEntry, Sink};
//! fn backup_plain(
//!     fs: &mut impl FileSystem,
//!     log: &mut impl Sink<LogEntry>,
//! ) -> Result<(), FsError> {
//!     let mut buf = [0u8; 64];
//!     let n = fs.read("config.toml", &mut buf)?;
//!     fs.write("config.bak", &buf[..n])?;
//!     log.emit(LogEntry::info("backed up config.toml"));
//!     Ok(())
//! }
//! # let mut fs = bloodline::effects::MemFs::new();
//! # fs.write("config.toml", b"port = 8080").unwrap();
//! # let mut log = Vec::new();
//! # backup_plain(&mut fs, &mut log).unwrap();
//! # assert_eq!(log.len(), 1);
//! ```
//!
//! The same body with the effect layer: the program names no service type, and
//! `run_with` supplies both capabilities from the handler.
//!
//! ```
//! # use bloodline::effects::{
//! #     run_with, FileSystem, FsError, Handler, LogEntry, MemHandler, Sink,
//! # };
//! fn backup_effectful<H: Handler>(h: &mut H) -> Result<(), FsError> {
//!     run_with(h, |fs, log| {
//!         let mut buf = [0u8; 64];
//!         let n = fs.get_mut().read("config.toml", &mut buf)?;
//!         fs.get_mut().write("config.bak", &buf[..n])?;
//!         log.emit(LogEntry::info("backed up config.toml"));
//!         Ok(())
//!     })
//! }
//! # let mut h = MemHandler::new();
//! # h.fs().write("config.toml", b"port = 8080").unwrap();
//! # backup_effectful(&mut h).unwrap();
//! # assert_eq!(h.log().len(), 1);
//! ```
//!
//! The trade is honest: the effectful version adds one trait bound, one
//! closure and a `Handler` implementation, and in exchange the program cannot
//! reach for a file or a logger it was not handed, and a test swaps `MemHandler`
//! for a real one without touching the body. For one function that is more
//! ceremony than it is worth; the README says so.

use core::fmt;

/// A capability: the permission to use a service.
///
/// Deliberately a plain wrapper around the service, so it is obvious that
/// holding one is the whole permission model. There is no registry and no
/// global to look a service up in.
#[derive(Debug, Default)]
pub struct Cap<S> {
    service: S,
}

impl<S> Cap<S> {
    /// Wraps `service` in a capability.
    pub const fn new(service: S) -> Self {
        Self { service }
    }

    /// The service behind the capability, shared.
    pub const fn get(&self) -> &S {
        &self.service
    }

    /// The service behind the capability, exclusively.
    pub fn get_mut(&mut self) -> &mut S {
        &mut self.service
    }

    /// Gives the service back.
    pub fn into_inner(self) -> S {
        self.service
    }
}

/// Why a file operation failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsError {
    /// No value at that path.
    NotFound,
    /// The path is not one this capability may touch.
    Denied,
    /// Anything else the underlying service reported.
    Failed,
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "not found",
            Self::Denied => "denied",
            Self::Failed => "failed",
        })
    }
}

#[cfg(feature = "std")]
impl std::error::Error for FsError {}

/// A reader-style service: something files come out of and go into.
///
/// The `&mut self` on [`write`](FileSystem::write) is what makes this a
/// capability rather than a global: only the holder can write, and the borrow
/// checker enforces that the holder has it exclusively.
pub trait FileSystem {
    /// Reads up to `buf.len()` bytes from `path` and returns how many were read.
    fn read(&self, path: &str, buf: &mut [u8]) -> Result<usize, FsError>;

    /// Replaces `path` with `data`.
    fn write(&mut self, path: &str, data: &[u8]) -> Result<(), FsError>;
}

/// Severity of a [`LogEntry`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Normal progress.
    Info,
    /// Something recoverable.
    Warn,
    /// Something failed.
    Error,
}

/// One logged event.
///
/// The message is a `&'static str` so this type stays `no_std`. An application
/// that needs formatted messages either has its own event type (the [`Sink`]
/// trait is generic) or stores an owned string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogEntry {
    /// How serious the event is.
    pub level: Level,
    /// What happened.
    pub message: &'static str,
}

impl LogEntry {
    /// An informational event.
    pub const fn info(message: &'static str) -> Self {
        Self {
            level: Level::Info,
            message,
        }
    }

    /// A warning.
    pub const fn warn(message: &'static str) -> Self {
        Self {
            level: Level::Warn,
            message,
        }
    }

    /// An error.
    pub const fn error(message: &'static str) -> Self {
        Self {
            level: Level::Error,
            message,
        }
    }
}

/// A writer-style service: a place events go.
///
/// Implemented for anything with `emit`, so a logging handler wraps whatever
/// sink the application already has.
pub trait Sink<E> {
    /// Accepts one event.
    fn emit(&mut self, event: E);
}

/// A sink that discards everything. Useful in tests and in production when
/// nobody is listening.
#[derive(Clone, Copy, Debug, Default)]
pub struct NullSink;

impl<E> Sink<E> for NullSink {
    #[inline]
    fn emit(&mut self, _event: E) {}
}

impl<E> Sink<E> for Vec<E> {
    #[inline]
    fn emit(&mut self, event: E) {
        self.push(event);
    }
}

/// Everything one program run is allowed to use.
///
/// A handler owns the services and lends them to the run. Implementors write
/// one method; the compiler then knows the concrete types, so `run_with`
/// inlines instead of dispatching.
pub trait Handler {
    /// The file service this handler supplies.
    type Fs: FileSystem;
    /// The event sink this handler supplies.
    type Log: Sink<LogEntry>;

    /// The capabilities, borrowed for the duration of a run.
    ///
    /// One method rather than two so the caller never needs two simultaneous
    /// borrows of the handler.
    fn parts(&mut self) -> (&mut Cap<Self::Fs>, &mut Self::Log);
}

/// Runs `program` with the capabilities of `handler`.
///
/// Monomorphised: `H` is a type parameter, so no virtual call happens at the
/// boundary and the program is compiled against the concrete services.
pub fn run_with<H, T>(handler: &mut H, program: impl FnOnce(&mut Cap<H::Fs>, &mut H::Log) -> T) -> T
where
    H: Handler,
{
    let (fs, log) = handler.parts();
    program(fs, log)
}

#[cfg(feature = "std")]
mod services {
    use super::{Cap, FileSystem, FsError, Handler, LogEntry, Sink};
    use std::collections::BTreeMap;
    use std::path::{Component, Path, PathBuf};

    /// A file system rooted at one directory.
    ///
    /// Paths are relative to the root and may not climb out of it, so a
    /// capability for `./data` cannot read `/etc/passwd`.
    #[derive(Debug)]
    pub struct SysFs {
        root: PathBuf,
    }

    impl SysFs {
        /// A capability scoped to `root`.
        pub fn new(root: impl Into<PathBuf>) -> Self {
            Self { root: root.into() }
        }

        fn resolve(&self, path: &str) -> Result<PathBuf, FsError> {
            let rel = Path::new(path);
            if rel.is_absolute()
                || rel.components().any(|c| {
                    matches!(
                        c,
                        Component::ParentDir | Component::RootDir | Component::Prefix(_)
                    )
                })
            {
                return Err(FsError::Denied);
            }
            Ok(self.root.join(rel))
        }
    }

    impl FileSystem for SysFs {
        fn read(&self, path: &str, buf: &mut [u8]) -> Result<usize, FsError> {
            use std::io::Read;
            let full = self.resolve(path)?;
            let mut file = std::fs::File::open(full).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => FsError::NotFound,
                std::io::ErrorKind::PermissionDenied => FsError::Denied,
                _ => FsError::Failed,
            })?;
            let mut filled = 0;
            while filled < buf.len() {
                match file.read(&mut buf[filled..]) {
                    Ok(0) => break,
                    Ok(n) => filled += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => return Err(FsError::Failed),
                }
            }
            Ok(filled)
        }

        fn write(&mut self, path: &str, data: &[u8]) -> Result<(), FsError> {
            let full = self.resolve(path)?;
            std::fs::write(full, data).map_err(|e| match e.kind() {
                std::io::ErrorKind::PermissionDenied => FsError::Denied,
                _ => FsError::Failed,
            })
        }
    }

    /// An in-memory file system, for tests and examples.
    #[derive(Debug, Default, Clone)]
    pub struct MemFs {
        files: BTreeMap<String, Vec<u8>>,
    }

    impl MemFs {
        /// An empty file system.
        pub fn new() -> Self {
            Self::default()
        }

        /// Every path currently stored.
        pub fn paths(&self) -> impl Iterator<Item = &str> {
            self.files.keys().map(String::as_str)
        }

        /// The stored bytes, or `None`.
        pub fn peek(&self, path: &str) -> Option<&[u8]> {
            self.files.get(path).map(Vec::as_slice)
        }
    }

    impl FileSystem for MemFs {
        fn read(&self, path: &str, buf: &mut [u8]) -> Result<usize, FsError> {
            let data = self.files.get(path).ok_or(FsError::NotFound)?;
            let n = data.len().min(buf.len());
            buf[..n].copy_from_slice(&data[..n]);
            Ok(n)
        }

        fn write(&mut self, path: &str, data: &[u8]) -> Result<(), FsError> {
            self.files.insert(path.to_owned(), data.to_vec());
            Ok(())
        }
    }

    /// A handler backed by [`SysFs`], with events collected in a `Vec`.
    #[derive(Debug)]
    pub struct SysHandler {
        fs: Cap<SysFs>,
        log: Vec<LogEntry>,
    }

    impl SysHandler {
        /// A handler whose file access is confined to `root`.
        pub fn new(root: impl Into<PathBuf>) -> Self {
            Self {
                fs: Cap::new(SysFs::new(root)),
                log: Vec::new(),
            }
        }

        /// The file capability, for setup before a run.
        pub fn fs(&mut self) -> &mut SysFs {
            self.fs.get_mut()
        }

        /// The events collected so far.
        pub fn log(&self) -> &[LogEntry] {
            &self.log
        }
    }

    impl Handler for SysHandler {
        type Fs = SysFs;
        type Log = Vec<LogEntry>;

        fn parts(&mut self) -> (&mut Cap<Self::Fs>, &mut Self::Log) {
            (&mut self.fs, &mut self.log)
        }
    }

    /// A handler backed by [`MemFs`], with events collected in a `Vec`.
    ///
    /// The same program runs against this and [`SysHandler`]; that swap is the
    /// whole point of the layer.
    #[derive(Debug, Default)]
    pub struct MemHandler {
        fs: Cap<MemFs>,
        log: Vec<LogEntry>,
    }

    impl MemHandler {
        /// An empty in-memory handler.
        pub fn new() -> Self {
            Self::default()
        }

        /// The file capability, for setup and inspection.
        pub fn fs(&mut self) -> &mut MemFs {
            self.fs.get_mut()
        }

        /// The events collected so far.
        pub fn log(&self) -> &[LogEntry] {
            &self.log
        }

        /// Replaces the sink contents with an empty log.
        pub fn clear_log(&mut self) {
            self.log.clear();
        }
    }

    impl Handler for MemHandler {
        type Fs = MemFs;
        type Log = Vec<LogEntry>;

        fn parts(&mut self) -> (&mut Cap<Self::Fs>, &mut Self::Log) {
            (&mut self.fs, &mut self.log)
        }
    }

    /// `FileSystem` for `&mut S`, so a borrowed service is still a service.
    impl<S: FileSystem + ?Sized> FileSystem for &mut S {
        fn read(&self, path: &str, buf: &mut [u8]) -> Result<usize, FsError> {
            (**self).read(path, buf)
        }

        fn write(&mut self, path: &str, data: &[u8]) -> Result<(), FsError> {
            (**self).write(path, data)
        }
    }

    /// `Sink` for `&mut S`.
    impl<E, S: Sink<E> + ?Sized> Sink<E> for &mut S {
        fn emit(&mut self, event: E) {
            (**self).emit(event);
        }
    }
}

#[cfg(feature = "std")]
pub use services::{MemFs, MemHandler, SysFs, SysHandler};

#[cfg(test)]
mod tests {
    use super::*;

    fn backup<H: Handler>(h: &mut H) -> Result<(), FsError> {
        run_with(h, |fs, log| {
            let mut buf = [0u8; 64];
            let n = fs.get_mut().read("config.toml", &mut buf)?;
            fs.get_mut().write("config.bak", &buf[..n])?;
            log.emit(LogEntry::info("backed up config.toml"));
            Ok(())
        })
    }

    #[test]
    fn one_program_two_handlers() {
        let mut mem = MemHandler::new();
        mem.fs().write("config.toml", b"port = 8080").unwrap();
        backup(&mut mem).unwrap();

        assert_eq!(mem.fs().peek("config.bak"), Some(&b"port = 8080"[..]));
        assert_eq!(mem.log(), &[LogEntry::info("backed up config.toml")]);
    }

    #[test]
    #[cfg(feature = "std")]
    fn same_program_on_a_real_directory() {
        let dir = std::env::temp_dir().join(format!("bloodline-effects-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.toml"), b"port = 8080").unwrap();

        let mut sys = SysHandler::new(&dir);
        backup(&mut sys).unwrap();

        assert_eq!(
            std::fs::read(dir.join("config.bak")).unwrap(),
            b"port = 8080"
        );
        assert_eq!(sys.log(), &[LogEntry::info("backed up config.toml")]);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_file_is_the_programs_error() {
        let mut mem = MemHandler::new();
        assert_eq!(backup(&mut mem), Err(FsError::NotFound));
        assert!(mem.log().is_empty(), "nothing is logged on failure");
    }

    #[test]
    fn sysfs_stays_inside_its_root() {
        let mut fs = SysFs::new(std::env::temp_dir());
        assert_eq!(
            fs.read("../etc/passwd", &mut [0u8; 8]),
            Err(FsError::Denied)
        );
        assert_eq!(fs.read("/etc/passwd", &mut [0u8; 8]), Err(FsError::Denied));
        assert_eq!(fs.write("../escape", b"x"), Err(FsError::Denied));
    }

    #[test]
    fn null_sink_keeps_working() {
        let mut sink = NullSink;
        sink.emit(LogEntry::warn("ignored"));
        let mut vec_sink = Vec::new();
        vec_sink.emit(LogEntry::info("kept"));
        assert_eq!(vec_sink.len(), 1);
    }

    #[test]
    fn capability_is_a_wrapper_and_nothing_more() {
        let mut cap = Cap::new(1u32);
        *cap.get_mut() += 1;
        assert_eq!(*cap.get(), 2);
        assert_eq!(cap.into_inner(), 2);
    }
}
