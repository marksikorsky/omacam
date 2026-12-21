//! Komodo has a capped torch LED. It is not a synchronized flash.
//! The short pulse runs in a separate process so a stalled preview or
//! a camera crash cannot keep the light on indefinitely.
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, Write};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const HELPER: &str = "--komodo-fill-once";
const LED: &str = "/sys/class/leds/white:torch";
const BOARD: &str = "/sys/firmware/devicetree/base/compatible";

fn matches_board(path: &Path) -> bool {
    fs::read(path).is_ok_and(|v| v.split(|&b| b == 0).any(|x| x == b"google,zumapro-komodo"))
}

pub fn available() -> bool {
    matches_board(Path::new(BOARD))
        && Path::new(LED).join("brightness").exists()
        && fs::canonicalize(Path::new(LED).join("device/driver"))
            .is_ok_and(|p| p == Path::new("/sys/bus/i2c/drivers/lm3644"))
}

fn level(f: &File) -> io::Result<u32> {
    let mut b = [0; 24];
    let n = f.read_at(&mut b, 0)?;
    std::str::from_utf8(&b[..n])
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .ok_or_else(|| io::Error::other("unknown torch level"))
}

fn set(f: &File, value: &[u8]) -> io::Result<()> {
    if f.write_at(value, 0)? != value.len() {
        return Err(io::Error::other("short brightness write"));
    }
    Ok(())
}

fn pulse(path: &Path, hold: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let f = OpenOptions::new().read(true).write(true).open(path)?;
    if level(&f)? != 0 {
        return Err(io::Error::other("torch already in use"));
    }
    // The lowest nonzero setting. Never change max_brightness or current limits.
    set(&f, b"1\n")?;
    let result = match level(&f) {
        Ok(1) => hold(),
        _ => Err(io::Error::other("torch unavailable")),
    };
    // Preserve an explicit change from the quick-settings tile.
    if !matches!(level(&f), Ok(n) if n != 1) {
        set(&f, b"0\n")?;
    }
    result
}

pub fn run_helper() -> io::Result<()> {
    if !available() {
        return Err(io::Error::other("expected Komodo LM3644"));
    }
    pulse(&Path::new(LED).join("brightness"), || {
        writeln!(io::stdout().lock(), "ready")?;
        std::thread::sleep(Duration::from_millis(1250));
        Ok(())
    })
}

pub async fn start() -> bool {
    let (tx, rx) = async_channel::bounded(1);
    let job =
        std::thread::Builder::new()
            .name("fill-light".into())
            .spawn(move || -> io::Result<()> {
                let mut child = Command::new(std::env::current_exe()?)
                    .arg(HELPER)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .spawn()?;
                if let Some(pipe) = child.stdout.take() {
                    let mut line = String::new();
                    if io::BufReader::new(pipe).read_line(&mut line).is_ok() && line == "ready\n" {
                        let _ = tx.send_blocking(Instant::now());
                    }
                }
                if !child.wait()?.success() {
                    tracing::warn!("Komodo fill light failed");
                }
                Ok(())
            });
    if job.is_err() {
        return false;
    }
    let Ok(on) = rx.recv().await else {
        return false;
    };
    gtk4::glib::timeout_future(Duration::from_millis(200)).await;
    on.elapsed() < Duration::from_millis(800)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulse_checks_board_and_cleans_up_after_errors() {
        let p = std::env::temp_dir().join(format!("omacam-fill-{}", std::process::id()));
        let mut tmp = File::create_new(&p).unwrap();
        tmp.write_all(b"google,zumapro-komodo-test\0").unwrap();
        assert!(!matches_board(&p));
        fs::write(&p, b"google,zumapro-komodo\0google,zumapro\0").unwrap();
        assert!(matches_board(&p));
        fs::write(&p, b"0\n").unwrap();
        pulse(&p, || {
            assert_eq!(fs::read(&p)?, b"1\n");
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"0\n");
        assert!(pulse(&p, || Err(io::Error::other("reader closed"))).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"0\n");
        pulse(&p, || fs::write(&p, b"2\n")).unwrap();
        assert!(pulse(&p, || panic!("busy torch")).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"2\n");
        fs::remove_file(p).unwrap();
    }
}
