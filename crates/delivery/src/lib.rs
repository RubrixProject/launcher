//! Distribution outside game processes. No simulation or graphics dependencies.
mod network;
mod runtime;
mod source;
mod store;
pub use network::{Room, Server, discover};
use package_format::{Blob, Game, Release, digest, hash};
pub use runtime::{Host, Play, Session};
pub use source::{Preview, Source};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
pub use store::{Library, Progress, Transfer, slot};
type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;
pub const DISCOVERY: u16 = 41770;
const TIMEOUT: Duration = Duration::from_secs(5);

fn local(path: &Path) -> Result<File> {
    let info = path.symlink_metadata()?;
    if !info.is_file() {
        return Err("Expected a regular file, not a link or directory.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if info.file_attributes() & 0x400 != 0 {
            return Err("Copy the package to a local folder first.".into());
        }
    }
    Ok(File::open(path)?)
}
fn bounded(path: &Path, n: usize) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    let f = local(path)?;
    if f.metadata()?.len() > n as u64 {
        return Err("File exceeds its size limit.".into());
    }
    f.take(n as u64 + 1).read_to_end(&mut b)?;
    if b.len() > n {
        return Err("File grew while reading.".into());
    }
    Ok(b)
}
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("writing");
    let mut f = File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)?;
    Ok(())
}
impl Library {
    pub fn standard(data: Option<PathBuf>) -> Result<Self> {
        let root = match data {
            Some(p) => std::path::absolute(p)?,
            None => PathBuf::from(
                std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME")).ok_or("No local profile")?,
            )
            .join("Rubrix/Player"),
        };
        Self::open(root, std::env::current_exe()?.with_file_name("runtimes"))
    }
}
