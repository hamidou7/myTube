use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};

static IPC_COUNTER: AtomicU64 = AtomicU64::new(0);

#[cfg(unix)]
pub struct IpcEndpoint {
    path: std::path::PathBuf,
}

#[cfg(unix)]
impl IpcEndpoint {
    pub fn unique() -> Self {
        let pid = std::process::id();
        let seq = IPC_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("mytube-mpv-{pid}-{seq}.sock"));
        let _ = std::fs::remove_file(&path);
        Self { path }
    }

    pub fn mpv_arg(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    pub fn connect(&self) -> io::Result<IpcStream> {
        let stream = std::os::unix::net::UnixStream::connect(&self.path)?;
        Ok(IpcStream { inner: stream })
    }

    pub fn cleanup(&self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
pub struct IpcStream {
    inner: std::os::unix::net::UnixStream,
}

#[cfg(unix)]
impl IpcStream {
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            inner: self.inner.try_clone()?,
        })
    }
}

#[cfg(unix)]
impl Read for IpcStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

#[cfg(unix)]
impl Write for IpcStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(windows)]
pub struct IpcEndpoint {
    pipe_name: String,
}

#[cfg(windows)]
impl IpcEndpoint {
    pub fn unique() -> Self {
        let pid = std::process::id();
        let seq = IPC_COUNTER.fetch_add(1, Ordering::Relaxed);
        Self {
            pipe_name: format!(r"\\.\pipe\mytube-mpv-{pid}-{seq}"),
        }
    }

    pub fn mpv_arg(&self) -> String {
        self.pipe_name.clone()
    }

    pub fn connect(&self) -> io::Result<IpcStream> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.pipe_name)?;
        Ok(IpcStream { inner: file })
    }

    pub fn cleanup(&self) {}
}

#[cfg(windows)]
pub struct IpcStream {
    inner: std::fs::File,
}

#[cfg(windows)]
impl IpcStream {
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            inner: self.inner.try_clone()?,
        })
    }
}

#[cfg(windows)]
impl Read for IpcStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

#[cfg(windows)]
impl Write for IpcStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
