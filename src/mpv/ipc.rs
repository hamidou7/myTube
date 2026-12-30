use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};

static IPC_COUNTER: AtomicU64 = AtomicU64::new(0);

#[cfg(unix)]
type InnerStream = std::os::unix::net::UnixStream;

#[cfg(windows)]
type InnerStream = std::fs::File;

pub struct IpcStream {
    inner: InnerStream,
}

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

/// Windows sérialise les E/S d'un pipe ouvert en mode synchrone : une lecture
/// bloquée empêcherait toute écriture, donc toute commande. On ne lit que
/// lorsque des octets sont déjà disponibles.
#[cfg(windows)]
impl Read for IpcStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            let available = pipe::bytes_available(&self.inner)?;
            if available > 0 {
                let len = buf.len().min(available);
                return self.inner.read(&mut buf[..len]);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }
}

#[cfg(windows)]
mod pipe {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null_mut;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PeekNamedPipe(
            pipe: *mut c_void,
            buffer: *mut c_void,
            buffer_size: u32,
            bytes_read: *mut u32,
            total_bytes_available: *mut u32,
            bytes_left_this_message: *mut u32,
        ) -> i32;
    }

    pub fn bytes_available(pipe: &File) -> io::Result<usize> {
        let mut available = 0_u32;
        // SAFETY: le handle reste valide pendant l'appel grâce à `pipe`, et les
        // pointeurs nuls sont autorisés pour les sorties inutilisées.
        let ok = unsafe {
            PeekNamedPipe(
                pipe.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut available,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(available as usize)
    }
}

impl Write for IpcStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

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
        let inner = std::os::unix::net::UnixStream::connect(&self.path)?;
        Ok(IpcStream { inner })
    }

    pub fn cleanup(&self) {
        let _ = std::fs::remove_file(&self.path);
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
        let inner = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.pipe_name)?;
        Ok(IpcStream { inner })
    }

    pub fn cleanup(&self) {}
}
