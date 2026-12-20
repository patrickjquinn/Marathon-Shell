//! A looping sound decoded once and streamed to one `pacat`, so a repeat
//! starts on the next sample: the file up to its `LOOPEND` tag, then from
//! `LOOPSTART` to there, again and again (tags in frames; without them the
//! whole file). An alarm's tags skip its quiet build.

use std::fs::File;
use std::io::{self, BufReader, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use lewton::inside_ogg::OggStreamReader;

/// Interleaved signed 16-bit little-endian frames.
pub struct Pcm {
    rate: u32,
    channels: u8,
    bytes: Vec<u8>,
    /// What repeats, in bytes.
    loop_start: usize,
    loop_end: usize,
}

impl Pcm {
    /// `None` for a file that is not Ogg Vorbis, or is empty.
    pub fn decode(path: &str) -> Option<Self> {
        let mut ogg = OggStreamReader::new(BufReader::new(File::open(path).ok()?)).ok()?;
        let channels = ogg.ident_hdr.audio_channels;
        let frame = usize::from(channels) * 2;
        let tag = |name: &str| {
            ogg.comment_hdr
                .comment_list
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                .and_then(|frames| frames.checked_mul(frame))
        };
        let (start, end) = (tag("LOOPSTART"), tag("LOOPEND"));
        let mut bytes = Vec::new();
        while let Some(packet) = ogg.read_dec_packet_itl().ok()? {
            bytes.extend(packet.iter().flat_map(|s| s.to_le_bytes()));
        }
        if bytes.len() < frame {
            return None;
        }
        let loop_end = end.filter(|&e| e <= bytes.len()).unwrap_or(bytes.len());
        let loop_start = start.filter(|&s| s < loop_end).unwrap_or(0);
        Some(Self {
            rate: ogg.ident_hdr.audio_sample_rate,
            channels,
            bytes,
            loop_start,
            loop_end,
        })
    }

    /// `pacat`'s arguments for these frames on stdin.
    pub fn format(&self) -> [String; 3] {
        [
            "--format=s16le".to_owned(),
            format!("--rate={}", self.rate),
            format!("--channels={}", self.channels),
        ]
    }

    /// Writes the sound up to its loop's end, then its loop for ever;
    /// returns the error that ends it.
    pub fn feed(&self, out: &mut impl Write) -> io::Error {
        let mut next = &self.bytes[..self.loop_end];
        loop {
            if let Err(e) = out.write_all(next) {
                return e;
            }
            next = &self.bytes[self.loop_start..self.loop_end];
        }
    }
}

/// A stream socket as the player's stdin: a write after it quit fails
/// with `EPIPE` and raises no SIGPIPE, which would end the shell.
struct Socket(UnixStream);

impl Write for Socket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // SAFETY: buf is readable for its length; the socket is ours and live.
        let n = unsafe {
            libc::send(
                self.0.as_raw_fd(),
                buf.as_ptr().cast(),
                buf.len(),
                libc::MSG_NOSIGNAL,
            )
        };
        usize::try_from(n).map_err(|_negative| io::Error::last_os_error())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A player process, and the sound to stream to it if it loops.
pub struct Player {
    child: Child,
    feed: Option<(Socket, Arc<Pcm>)>,
}

impl Player {
    /// `command` with `pcm` streamed to its stdin.
    pub fn streaming(command: &mut Command, pcm: Arc<Pcm>) -> io::Result<Self> {
        let (ours, theirs) = UnixStream::pair()?;
        let child = command.stdin(Stdio::from(OwnedFd::from(theirs))).spawn()?;
        Ok(Self {
            child,
            feed: Some((Socket(ours), pcm)),
        })
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Blocks until the player ends; whether it ended well.
    pub fn wait(mut self) -> bool {
        if let Some((mut socket, pcm)) = self.feed.take() {
            pcm.feed(&mut socket);
        }
        self.child.wait().is_ok_and(|s| s.success())
    }
}

impl From<Child> for Player {
    fn from(child: Child) -> Self {
        Self { child, feed: None }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::{Pcm, Player};
    use std::io::{self, Write};
    use std::process::Command;
    use std::sync::Arc;

    const SOUNDS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../shell/resources/sounds");

    fn pcm(bytes: &[u8], loop_start: usize, loop_end: usize) -> Pcm {
        Pcm {
            rate: 48_000,
            channels: 1,
            bytes: bytes.to_vec(),
            loop_start,
            loop_end,
        }
    }

    /// Takes `room` bytes, then fails as a closed pipe does.
    struct Capped(Vec<u8>, usize);

    impl Write for Capped {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let n = buf.len().min(self.1 - self.0.len());
            if n == 0 {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            self.0.extend_from_slice(&buf[..n]);
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn fed(pcm: &Pcm, room: usize) -> Vec<u8> {
        let mut out = Capped(Vec::new(), room);
        assert_eq!(pcm.feed(&mut out).kind(), io::ErrorKind::BrokenPipe);
        out.0
    }

    #[test]
    fn a_whole_loop_repeats_end_to_end() {
        assert_eq!(fed(&pcm(b"abcd", 0, 4), 10), b"abcdabcdab");
    }

    #[test]
    fn after_the_first_pass_only_the_loop_repeats() {
        assert_eq!(fed(&pcm(b"rise-full", 5, 9), 17), b"rise-fullfullfull");
    }

    #[test]
    fn what_runs_on_past_the_loop_is_never_played() {
        assert_eq!(fed(&pcm(b"rise-full~~", 5, 9), 17), b"rise-fullfullfull");
    }

    /// Frames of the first channel, as samples.
    fn samples(bytes: &[u8]) -> Vec<i32> {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|f| i32::from(i16::from_le_bytes([f[0], f[1]])))
            .collect()
    }

    /// Three passes of `name`'s stream: no silence at either seam, and no
    /// step across one larger than the sound's own steps around it.
    fn seamless(name: &str) -> Pcm {
        let pcm = Pcm::decode(&format!("{SOUNDS}/{name}")).unwrap();
        assert_eq!((pcm.rate, pcm.channels), (48_000, 2));
        let first = pcm.loop_end;
        let cycle = first - pcm.loop_start;
        let stream = samples(&fed(&pcm, first + 2 * cycle));
        let window = 2400;
        for seam in [first / 4, (first + cycle) / 4] {
            let around = &stream[seam - window..seam + window];
            let silent = around
                .windows(48)
                .filter(|w| w.iter().all(|s| s.abs() < 2))
                .count();
            assert_eq!(silent, 0, "{name}: silence at the seam at frame {seam}");
            let step = |w: &[i32]| (w[1] - w[0]).abs();
            let largest = stream[seam - window..seam]
                .windows(2)
                .chain(stream[seam..seam + window].windows(2))
                .map(step)
                .max()
                .unwrap_or(0);
            let across = step(&stream[seam - 1..=seam]);
            assert!(
                across <= largest,
                "{name}: step {across} at frame {seam}, around it at most {largest}"
            );
        }
        pcm
    }

    #[test]
    fn ringtones_and_timers_loop_whole_without_a_gap() {
        for name in [
            "ringtones/ridgeline.ogg",
            "ringtones/switchboard.ogg",
            "timers/hourglass.ogg",
            "timers/finish-line.ogg",
        ] {
            let pcm = seamless(name);
            assert_eq!(
                (pcm.loop_start, pcm.loop_end),
                (0, pcm.bytes.len()),
                "{name}"
            );
        }
    }

    #[test]
    fn alarms_loop_their_full_intensity_part_without_a_gap() {
        for name in [
            "first-light",
            "carillon",
            "daybreak",
            "lighthouse",
            "pacer",
            "reveille",
        ] {
            let pcm = seamless(&format!("alarms/{name}.ogg"));
            assert!(pcm.loop_start > 0, "{name} has no LOOPSTART");
            assert!(pcm.loop_end < pcm.bytes.len(), "{name} has no LOOPEND");
            let level = |b: &[u8]| {
                let s = samples(b);
                #[allow(clippy::cast_precision_loss, reason = "a mean")]
                let ms = s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / s.len() as f64;
                ms.sqrt()
            };
            let (opening, repeat) = (
                level(&pcm.bytes[..pcm.bytes.len() / 8 / 4 * 4]),
                level(&pcm.bytes[pcm.loop_start..pcm.loop_end]),
            );
            assert!(
                repeat > opening * 1.2,
                "{name}: the loop ({repeat:.0}) is no louder than the opening ({opening:.0})"
            );
        }
    }

    #[test]
    fn other_files_are_not_streamed() {
        assert!(Pcm::decode("/nonexistent.ogg").is_none());
        assert!(Pcm::decode(file!()).is_none());
    }

    #[test]
    fn the_player_gets_the_stream_and_its_exit_cannot_end_the_process() {
        let pcm = Arc::new(Pcm::decode(&format!("{SOUNDS}/alarms/reveille.ogg")).unwrap());
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("stream");
        let room = pcm.bytes.len() * 2;
        // SAFETY: restores the shell's disposition, SIGPIPE ending the process.
        let previous = unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
        let player = Player::streaming(
            Command::new("sh")
                .arg("-c")
                .arg(format!("head -c {room} > '{}'", out.display())),
            Arc::clone(&pcm),
        )
        .unwrap();
        assert!(player.wait());
        // SAFETY: puts back the test harness's disposition.
        unsafe { libc::signal(libc::SIGPIPE, previous) };
        assert_eq!(std::fs::read(out).unwrap(), fed(&pcm, room));
    }
}
