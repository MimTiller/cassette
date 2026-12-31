//! The sound of a Windows computer, of one program or of all but one, on
//! standard output: 32 bit floats, stereo, 48 kHz, until that is closed.
//!
//!     rwnd-sound only <pid>      a program and what it started
//!     rwnd-sound without <pid>   everything but that
//!     rwnd-sound window <hwnd>   the program a window belongs to
//!     rwnd-sound list            who plays: a line of "<pid>\t<path>" each
//!
//! Windows records a process tree, or all but one, since Windows 10 2004
//! ("process loopback"). The first line on standard error is "ready", or why
//! not.

#[cfg(not(windows))]
fn main() {
    eprintln!("this is for Windows");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    if let Err(why) = win::run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{why}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod win {
    use std::io::Write;
    use std::mem::ManuallyDrop;
    use std::sync::mpsc;

    use windows::core::{implement, Interface, Result, HRESULT, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, WAIT_OBJECT_0};
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, BLOB, CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::*;
    use windows::Win32::System::Variant::VT_BLOB;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    const RATE: u32 = 48_000;
    const CHANNELS: u16 = 2;
    const FRAME: usize = 4 * CHANNELS as usize;
    /// `WAVE_FORMAT_IEEE_FLOAT`.
    const FLOAT: u16 = 3;
    /// How long a buffer of the system's is, in its units of 100 ns.
    const BUFFER: i64 = 200_000;

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct Done(mpsc::Sender<()>);

    impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
        fn ActivateCompleted(&self, _: windows::core::Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
            let _ = self.0.send(());
            Ok(())
        }
    }

    pub fn run(args: &[String]) -> std::result::Result<(), String> {
        let said = |e: windows::core::Error| format!("{} ({:#010x})", e.message(), e.code().0);
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(said)? };
        let number = || args.get(1).and_then(|n| n.parse::<u64>().ok()).ok_or_else(|| "a number is missing".to_string());
        match args.first().map(String::as_str) {
            Some("list") => list().map_err(said),
            Some("only") => record(number()? as u32, true).map_err(said),
            Some("without") => record(number()? as u32, false).map_err(said),
            Some("window") => {
                let mut pid = 0;
                unsafe { GetWindowThreadProcessId(HWND(number()? as usize as *mut _), Some(&mut pid)) };
                if pid == 0 {
                    return Err("there is no such window".to_string());
                }
                record(pid, true).map_err(said)
            }
            _ => Err("only <pid> | without <pid> | window <hwnd> | list".to_string()),
        }
    }

    fn record(pid: u32, only: bool) -> Result<()> {
        unsafe {
            let client = activate(pid, only)?;
            let format = WAVEFORMATEX {
                wFormatTag: FLOAT,
                nChannels: CHANNELS,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * FRAME as u32,
                nBlockAlign: FRAME as u16,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                BUFFER,
                0,
                &format,
                None,
            )?;
            let ready = CreateEventW(None, false, false, None)?;
            client.SetEventHandle(ready)?;
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            eprintln!("ready");
            let mut out = std::io::stdout().lock();
            let mut silence = Vec::new();
            loop {
                if WaitForSingleObject(ready, 1_000) != WAIT_OBJECT_0 {
                    // Nothing plays. An empty write tells whether anybody still reads.
                    if out.write_all(&[0; FRAME]).and_then(|()| out.flush()).is_err() {
                        return Ok(());
                    }
                    continue;
                }
                while capture.GetNextPacketSize()? > 0 {
                    let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                    capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let bytes = frames as usize * FRAME;
                    let wrote = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        silence.resize(bytes, 0);
                        out.write_all(&silence[..bytes])
                    } else {
                        out.write_all(std::slice::from_raw_parts(data, bytes))
                    };
                    capture.ReleaseBuffer(frames)?;
                    if wrote.and_then(|()| out.flush()).is_err() {
                        return Ok(());
                    }
                }
            }
        }
    }

    unsafe fn activate(pid: u32, only: bool) -> Result<IAudioClient> {
        let mut what = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: if only {
                        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
                    } else {
                        PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE
                    },
                },
            },
        };
        // Not dropped as a PROPVARIANT, which would free what it points at.
        let asked = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB {
                            cbSize: std::mem::size_of_val(&what) as u32,
                            pBlobData: std::ptr::from_mut(&mut what).cast(),
                        },
                    },
                }),
            },
        });
        let (tell, told) = mpsc::channel();
        let done: IActivateAudioInterfaceCompletionHandler = Done(tell).into();
        let going = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*asked),
            &done,
        )?;
        let _ = told.recv();
        let (mut how, mut client) = (HRESULT(0), None);
        going.GetActivateResult(&mut how, &mut client)?;
        how.ok()?;
        client.ok_or_else(windows::core::Error::from_thread)?.cast()
    }

    /// The programs with a sound session on the default output.
    fn list() -> Result<()> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let output = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let manager: IAudioSessionManager2 = output.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for at in 0..sessions.GetCount()? {
                let session: IAudioSessionControl2 = sessions.GetSession(at)?.cast()?;
                let pid = session.GetProcessId().unwrap_or(0);
                if pid == 0 || session.GetState()? == AudioSessionStateExpired {
                    continue;
                }
                let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
                let mut path = [0u16; 1024];
                let mut len = path.len() as u32;
                if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len).is_ok() {
                    println!("{pid}\t{}", String::from_utf16_lossy(&path[..len as usize]));
                }
                let _ = CloseHandle(process);
            }
        }
        Ok(())
    }
}
