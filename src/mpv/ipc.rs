//! Lancement de mpv et canal de commandes.
//!
//! Dans les deux cas, le système arrête mpv si l'application disparaît, même
//! tuée de force : fermeture de la connexion sous Unix, Job Object sous Windows.

pub use platform::{IpcStream, ProcessGuard, launch};

use std::process::Child;

/// Un mpv lancé et joignable. `guard` doit vivre aussi longtemps que lui.
pub struct Launched {
    pub child: Child,
    pub stream: IpcStream,
    pub guard: ProcessGuard,
}

#[cfg(unix)]
mod platform {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::process::{Command, Stdio};

    use super::Launched;
    use crate::playback::BackendError;

    pub type IpcStream = UnixStream;

    /// La connexion suffit : mpv quitte dès qu'elle se ferme.
    pub struct ProcessGuard;

    /// Passe à mpv, sur son entrée standard, une extrémité d'une connexion privée.
    pub fn launch(mut command: Command) -> Result<Launched, BackendError> {
        let (stream, mpv_end) = UnixStream::pair()?;
        let child = command
            .arg("--input-ipc-client=fd://0")
            .stdin(Stdio::from(OwnedFd::from(mpv_end)))
            .spawn()?;
        // `command` garde une copie de `mpv_end` : sa destruction en sortie de
        // fonction permet de détecter l'arrêt de mpv.
        Ok(Launched {
            child,
            stream,
            guard: ProcessGuard,
        })
    }
}

#[cfg(windows)]
mod platform {
    use std::fs::{File, OpenOptions};
    use std::io::{self, Read, Write};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Pipes::{GetNamedPipeServerProcessId, PeekNamedPipe};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    use super::Launched;
    use crate::playback::BackendError;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);

    static PIPE_COUNTER: AtomicU64 = AtomicU64::new(0);

    pub struct IpcStream(File);

    impl IpcStream {
        pub fn try_clone(&self) -> io::Result<Self> {
            self.0.try_clone().map(Self)
        }

        fn bytes_available(&self) -> io::Result<usize> {
            let mut available = 0_u32;
            // SAFETY: le handle reste valide pendant l'appel grâce à `self`, et
            // les pointeurs nuls sont autorisés pour les sorties inutilisées.
            let ok = unsafe {
                PeekNamedPipe(
                    self.0.as_raw_handle(),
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

    /// Windows sérialise les E/S d'un pipe ouvert en mode synchrone : une lecture
    /// bloquée empêcherait toute écriture, donc toute commande. On ne lit que
    /// lorsque des octets sont déjà disponibles.
    impl Read for IpcStream {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            loop {
                let available = self.bytes_available()?;
                if available > 0 {
                    let len = buf.len().min(available);
                    return self.0.read(&mut buf[..len]);
                }
                thread::sleep(Duration::from_millis(15));
            }
        }
    }

    impl Write for IpcStream {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }

    /// Job Object dont le seul handle nous appartient : Windows le ferme avec
    /// notre processus, ce qui termine mpv et ses éventuels yt-dlp.
    pub struct ProcessGuard {
        job: Option<OwnedHandle>,
    }

    impl ProcessGuard {
        fn attach(child: &Child) -> Self {
            let job = kill_on_close_job(child)
                .inspect_err(|err| log::warn!("mpv pourrait survivre à un arrêt forcé : {err}"))
                .ok();
            Self { job }
        }

        /// Vrai si le pipe est servi par mpv ou par un processus qu'il a lancé (un
        /// raccourci Chocolatey, par exemple). Son nom étant prévisible, un autre
        /// programme pourrait sinon l'avoir créé avant mpv.
        fn owns_server_of(&self, stream: &IpcStream, child: &Child) -> io::Result<bool> {
            let mut server_pid = 0_u32;
            // SAFETY: le handle du pipe est valide et `server_pid` est accessible en
            // écriture pendant l'appel.
            if unsafe { GetNamedPipeServerProcessId(stream.0.as_raw_handle(), &mut server_pid) }
                == 0
            {
                return Err(io::Error::last_os_error());
            }
            if server_pid == child.id() {
                return Ok(true);
            }
            let Some(job) = &self.job else {
                return Ok(false);
            };

            // SAFETY: un handle non nul nous appartient et n'est confié qu'à
            // `OwnedHandle`.
            let server = unsafe {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, server_pid);
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                OwnedHandle::from_raw_handle(handle)
            };
            let mut in_job = 0;
            // SAFETY: les deux handles sont valides pendant l'appel.
            let ok =
                unsafe { IsProcessInJob(server.as_raw_handle(), job.as_raw_handle(), &mut in_job) };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(in_job != 0)
        }
    }

    fn kill_on_close_job(child: &Child) -> io::Result<OwnedHandle> {
        // SAFETY: attributs et nom nuls sont autorisés ; un handle non nul nous
        // appartient et n'est confié qu'à `OwnedHandle`.
        let job = unsafe {
            let handle = CreateJobObjectW(null(), null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            OwnedHandle::from_raw_handle(handle)
        };

        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: les deux handles sont valides et `info` a le type et la taille
        // attendus pour `JobObjectExtendedLimitInformation`.
        let ok = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of_val(&info) as u32,
            ) != 0
                && AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0
        };
        if ok {
            Ok(job)
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub fn launch(mut command: Command) -> Result<Launched, BackendError> {
        let pipe_name = format!(
            r"\\.\pipe\mytube-mpv-{}-{}",
            std::process::id(),
            PIPE_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let mut child = command
            .arg(format!("--input-ipc-server={pipe_name}"))
            .stdin(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        let guard = ProcessGuard::attach(&child);
        let stream = connect(&pipe_name, &mut child)?;
        if !matches!(guard.owns_server_of(&stream, &child), Ok(true)) {
            log::error!("le pipe {pipe_name} n'appartient pas à mpv");
            let _ = child.kill();
            let _ = child.wait();
            return Err(BackendError::UntrustedPeer);
        }
        Ok(Launched {
            child,
            stream,
            guard,
        })
    }

    fn connect(pipe_name: &str, child: &mut Child) -> Result<IpcStream, BackendError> {
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return Err(BackendError::ExitedEarly);
            }
            // `SECURITY_IDENTIFICATION` : le serveur ne peut pas agir en notre nom.
            let opened = OpenOptions::new()
                .read(true)
                .write(true)
                .security_qos_flags(SECURITY_IDENTIFICATION)
                .open(pipe_name);
            if let Ok(file) = opened {
                return Ok(IpcStream(file));
            }
            thread::sleep(Duration::from_millis(40));
        }
        let _ = child.kill();
        let _ = child.wait();
        Err(BackendError::ConnectTimeout)
    }
}
