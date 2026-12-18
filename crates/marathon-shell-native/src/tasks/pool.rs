//! The warm runner pool: spare marathon-app-runners started ahead,
//! libraries loaded and Wayland connected, inside a neutral sandbox,
//! waiting on stdin for the app they become. A spare either sees the media
//! folders or not, and becomes only an app that needs the same.

use std::collections::HashMap;
use std::io::{Error, ErrorKind};
use std::os::fd::AsRawFd as _;
use std::os::unix::process::CommandExt as _;
use std::pin::Pin;
use std::process::{ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

use super::{Launch, Map, Tasks};
use crate::{bus_proxy, io, log, sandbox};

/// A spare alive this long had finished starting and was warm.
const HEALTHY: Duration = Duration::from_secs(30);
/// A replacement waits for the adopted app to finish starting: a spare
/// spends seconds of CPU loading Qt and Mesa. Its window mapping is that
/// finish, and the refill starts then ([`REFILL_SETTLE`] after); this is
/// for a window that never maps.
const REFILL_DELAY: Duration = Duration::from_secs(8);
/// After an app's window maps: its first frames are drawn. On the Q25 a
/// spare then warms in 0.7 s, where the fixed 8 s left an app of the same
/// kind launched in that time to start cold.
const REFILL_SETTLE: Duration = Duration::from_millis(500);
const RECENT: usize = 5;
/// Spares that die before getting warm this many times turn the pool off.
const MAX_FAILURES: u32 = 3;

/// The adoption line, whole or not at all: nonblocking, so a runner that
/// stopped reading can't hold the GUI thread, and with SIGPIPE held on this
/// thread, so one that died can't end the shell.
fn write_line(stdin: &ChildStdin, line: &[u8]) -> std::io::Result<()> {
    // Up to PIPE_BUF a pipe write is atomic: all of it, or EAGAIN.
    if line.len() > libc::PIPE_BUF {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "adoption line too long",
        ));
    }
    let fd = stdin.as_raw_fd();
    // SAFETY: fd is the live pipe `stdin` owns; fcntl keeps nothing.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    // SAFETY: as above, adding O_NONBLOCK to its own flags.
    if flags == -1 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } == -1 {
        return Err(Error::last_os_error());
    }
    // SAFETY: sigset_t is plain data, initialised by sigemptyset.
    let (mut pipe, mut old) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    // SAFETY: both sets are valid, writable sigset_t.
    unsafe {
        libc::sigemptyset(&raw mut pipe);
        libc::sigaddset(&raw mut pipe, libc::SIGPIPE);
        libc::pthread_sigmask(libc::SIG_BLOCK, &raw const pipe, &raw mut old);
    }
    let result = loop {
        // SAFETY: line is readable for its length; fd is live.
        let n = unsafe { libc::write(fd, line.as_ptr().cast(), line.len()) };
        if usize::try_from(n).ok() == Some(line.len()) {
            break Ok(());
        }
        let error = if n < 0 {
            Error::last_os_error()
        } else {
            Error::new(ErrorKind::WriteZero, "adoption line cut short")
        };
        if error.kind() != ErrorKind::Interrupted {
            break Err(error);
        }
    };
    if result
        .as_ref()
        .is_err_and(|e| e.kind() == ErrorKind::BrokenPipe)
    {
        let now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: takes the SIGPIPE this write raised, if one is pending.
        unsafe { libc::sigtimedwait(&raw const pipe, std::ptr::null_mut(), &raw const now) };
    }
    // SAFETY: old is the mask pthread_sigmask filled above.
    unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &raw const old, std::ptr::null_mut()) };
    result
}

struct Spare {
    stdin: Option<ChildStdin>,
    pid: i64,
    instance: String,
    started: Instant,
    policy: sandbox::Policy,
}

#[derive(Default)]
pub(super) struct Pool {
    /// Plain, then storage.
    spares: [Option<Spare>; 2],
    /// Whether each of the last few launches the pool could serve needed
    /// storage, oldest first.
    recent: Vec<bool>,
    failures: u32,
    healthy_deaths: u32,
    retry_after: Option<Instant>,
    /// The one refill timer pending.
    refill_at: Option<Instant>,
    /// Spares told to leave (EOF on stdin), by pid: their sandbox's socket.
    retired: HashMap<i64, String>,
    /// Adopted runners' stdin, open while they run: EOF would be a drain
    /// request.
    adopted: HashMap<i64, ChildStdin>,
}

impl Pool {
    /// A spare started within [`REFILL_DELAY`] is still warming, and the
    /// refill after it is already set.
    fn warming(&self) -> bool {
        self.spares
            .iter()
            .flatten()
            .any(|s| s.started.elapsed() < REFILL_DELAY)
    }
}

/// The build's runner beside the shell, else the installed one.
pub(super) fn runner_path() -> String {
    let built = std::env::current_exe().ok().and_then(|exe| {
        exe.parent()
            .map(|d| d.join("../tools/marathon-app-runner/marathon-app-runner"))
    });
    built.filter(|p| p.exists()).map_or_else(
        || "marathon-app-runner".to_owned(),
        |p| p.to_string_lossy().into_owned(),
    )
}

fn slot(storage: bool) -> usize {
    usize::from(storage)
}

impl Tasks {
    /// With two spares, one of each shape; with one, the shape most of the
    /// last few launches needed, ties to the latest, storage before any.
    fn wanted_spares(&self) -> Vec<bool> {
        let count = self.device.runner_pool;
        if count <= 0 {
            return Vec::new();
        }
        if count >= 2 {
            return vec![true, false];
        }
        let recent = &self.pool.recent;
        let Some(&last) = recent.last() else {
            return vec![true];
        };
        let storage = recent.iter().filter(|s| **s).count();
        let plain = recent.len() - storage;
        vec![if storage == plain {
            last
        } else {
            storage > plain
        }]
    }

    /// One refill timer at a time: a later request waits for the pending
    /// one (which re-arms as needed), an earlier one replaces it.
    pub(super) fn refill_later(mut self: Pin<&mut Self>, after: Duration) {
        let at = Instant::now() + after;
        if self.pool.refill_at.is_some_and(|due| due <= at) {
            return;
        }
        self.as_mut().rust_mut().pool.refill_at = Some(at);
        let qt = self.qt_thread();
        io::spawn(async move {
            async_io::Timer::after(after).await;
            qt.queue(move |obj| obj.refill_due(at)).ok();
        });
    }

    fn refill_due(mut self: Pin<&mut Self>, at: Instant) {
        if self.pool.refill_at != Some(at) {
            return;
        }
        self.as_mut().rust_mut().pool.refill_at = None;
        self.refill_spares();
    }

    /// A window mapped: an empty spare slot is refilled shortly, unless a
    /// spare is still warming (one at a time).
    pub(super) fn refill_after_map(mut self: Pin<&mut Self>) {
        if self.pool.failures >= MAX_FAILURES {
            return;
        }
        let empty = self
            .wanted_spares()
            .iter()
            .any(|s| self.pool.spares[slot(*s)].is_none());
        if empty && !self.pool.warming() {
            self.as_mut().refill_later(REFILL_SETTLE);
        }
    }

    pub(super) fn refill_spares(mut self: Pin<&mut Self>) {
        if let Some(at) = self.pool.retry_after {
            let wait = at.saturating_duration_since(Instant::now());
            if !wait.is_zero() {
                return self.refill_later(wait);
            }
        }
        let wanted = self.wanted_spares();
        for (i, storage) in wanted.iter().enumerate() {
            if self.pool.spares[slot(*storage)].is_some() {
                continue;
            }
            // One at a time: a spare spends seconds of CPU warming up.
            if self.as_mut().spawn_spare(*storage) && i + 1 < wanted.len() {
                self.as_mut().refill_later(REFILL_DELAY);
            }
            return;
        }
    }

    fn spawn_spare(mut self: Pin<&mut Self>, storage: bool) -> bool {
        if self.pool.spares[slot(storage)].is_some() {
            return false;
        }
        let Ok(policy) = sandbox::Policy::current() else {
            return false;
        };
        if !policy.sandboxed() {
            return false;
        }
        if self.pool.failures >= MAX_FAILURES {
            return false;
        }
        let instance = super::launch_uuid();
        let mut runner = self.runner("", &[], storage);
        let Some(socket) = self.as_mut().open_sandbox_socket("", &instance) else {
            return false;
        };
        runner.wayland_socket = socket;
        match bus_proxy::start_spare(&instance) {
            Ok(proxy) => {
                runner.bus_dir = bus_proxy::dir(&instance).to_string_lossy().into_owned();
                self.as_mut()
                    .rust_mut()
                    .bus_proxies
                    .insert(instance.clone(), vec![proxy]);
            }
            Err(e) => {
                log::warn("tasks", format_args!("spare runner's bus proxy: {e}"));
                self.as_mut().close_sandbox(&instance);
                return false;
            }
        }
        let command = sandbox::argv(&runner, &runner_path(), &policy);
        let Some((program, args)) = command.split_first() else {
            return false;
        };
        // Shell-only start-up shortcuts (see WaylandCompositor::launchApp).
        let mut command = Command::new(program);
        command
            .args(args)
            .env_remove("QT_NO_BUILTIN_SELECTORS")
            .env_remove("GST_REGISTRY_UPDATE")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        // The sandbox must not inherit the shell's descriptors: a GPU
        // driver dup()s the compositor's DRM render client without
        // O_CLOEXEC, and its buffer handles are guessable.
        // SAFETY: only an async-signal-safe syscall runs between fork and exec.
        unsafe {
            command.pre_exec(|| {
                // Marked rather than closed: std's own exec-error pipe stays open until exec.
                if libc::syscall(
                    libc::SYS_close_range,
                    3,
                    u32::MAX,
                    libc::CLOSE_RANGE_CLOEXEC,
                ) == 0
                {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            });
        }
        let child = command.spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(e) => {
                log::warn("tasks", format_args!("spare runner: {e}"));
                self.as_mut().close_sandbox(&instance);
                return false;
            }
        };
        let pid = i64::from(child.id());
        let stdin = child.stdin.take();
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let code = child.wait().map_or(-1, |s| s.code().unwrap_or(-1));
            qt.queue(move |obj| obj.spare_exited(storage, pid, code))
                .ok();
        });
        self.as_mut().rust_mut().pool.spares[slot(storage)] = Some(Spare {
            stdin,
            pid,
            instance,
            started: Instant::now(),
            policy,
        });
        true
    }

    /// Only a spare that never got warm counts against the pool; one taken
    /// later (oomd reaping the idlest process) backs the refill off.
    fn spare_exited(mut self: Pin<&mut Self>, storage: bool, pid: i64, code: i32) {
        let current = self.pool.spares[slot(storage)]
            .as_ref()
            .is_some_and(|s| s.pid == pid);
        if current {
            let Some(spare) = self.as_mut().rust_mut().pool.spares[slot(storage)].take() else {
                return;
            };
            let lived = spare.started.elapsed();
            let healthy = lived >= HEALTHY;
            log::warn(
                "tasks",
                format_args!(
                    "spare runner died unadopted, exit {code} after {} ms ({})",
                    lived.as_millis(),
                    if healthy { "healthy" } else { "early" }
                ),
            );
            self.as_mut().close_sandbox(&spare.instance);
            let mut delay = Duration::from_secs(5);
            let mut rust = self.as_mut().rust_mut();
            if healthy {
                rust.pool.healthy_deaths += 1;
                delay =
                    Duration::from_secs((5u64 << (rust.pool.healthy_deaths - 1).min(5)).min(300));
                rust.pool.retry_after = Some(Instant::now() + delay);
            } else {
                rust.pool.failures += 1;
                if rust.pool.failures == MAX_FAILURES {
                    log::warn("tasks", "runner pool off after repeated spare failures");
                }
            }
            self.as_mut().refill_later(delay);
        } else if let Some(instance) = self.as_mut().rust_mut().pool.retired.remove(&pid) {
            self.as_mut().close_sandbox(&instance);
            self.as_mut().refill_later(REFILL_DELAY);
        } else {
            self.app_closed(pid);
        }
    }

    /// A spare of a shape no longer wanted leaves: EOF on its stdin is its
    /// drain request.
    fn note_launch_shape(mut self: Pin<&mut Self>, storage: bool) {
        let mut rust = self.as_mut().rust_mut();
        rust.pool.recent.push(storage);
        if rust.pool.recent.len() > RECENT {
            rust.pool.recent.remove(0);
        }
        let wanted = self.wanted_spares();
        for shape in [false, true] {
            if wanted.contains(&shape) {
                continue;
            }
            let mut rust = self.as_mut().rust_mut();
            if let Some(spare) = rust.pool.spares[slot(shape)].take() {
                rust.pool.retired.insert(spare.pid, spare.instance);
            }
        }
    }

    /// Hands a warm spare the app: its id, route and grants, as one JSON
    /// line on its stdin. Registered first, so the cgroup and the CPU boost
    /// apply while it adopts.
    pub(super) fn adopt_spare(
        mut self: Pin<&mut Self>,
        storage: bool,
        mut launch: Launch,
        permissions: &[String],
        env: &Map,
        policy: &sandbox::Policy,
    ) -> bool {
        self.as_mut().note_launch_shape(storage);
        let Some(spare) = self.pool.spares[slot(storage)].as_ref() else {
            return false;
        };
        if spare.policy != *policy {
            return false;
        }
        let (pid, instance) = (spare.pid, spare.instance.clone());
        if let Err(e) = self
            .as_mut()
            .start_bus_proxy(&launch.app_id, permissions, &instance)
        {
            log::warn(
                "tasks",
                format_args!("no bus proxy for {}: {e}", launch.app_id),
            );
            return false;
        }
        let mut grants = serde_json::Map::new();
        grants.insert(
            "MARATHON_USER_SCALE".into(),
            format!("{:.3}", self.device.user_scale).into(),
        );
        // The language may have changed since the spare started; empty unsets.
        for key in ["LANG", "LANGUAGE"] {
            grants.insert(key.into(), std::env::var(key).unwrap_or_default().into());
        }
        // Every connection from now on goes through the app's proxy; the
        // spare's own keeps only dconf's warm-up connection.
        grants.insert(
            "DBUS_SESSION_BUS_ADDRESS".into(),
            sandbox::session_bus_address().into(),
        );
        for (key, value) in env {
            let key = key.to_string();
            if key.starts_with("MARATHON_PERM_") {
                grants.insert(
                    key,
                    value
                        .value::<QString>()
                        .map_or_default(|v| v.to_string())
                        .into(),
                );
            }
        }
        let (route, params) = self.pending_route.clone().unwrap_or_default();
        let message = serde_json::json!({ "appId": launch.app_id, "route": route, "routeParams": params, "env": grants });
        launch.pid = pid;
        launch.sandbox_instance.clone_from(&instance);
        let app_id = launch.app_id.clone();
        // Used once, whatever happens next.
        let Some(spare) = self.as_mut().rust_mut().pool.spares[slot(storage)].take() else {
            return false;
        };
        self.as_mut().rust_mut().active_by_pid.insert(pid, launch);
        self.as_mut().register_pid(pid, &app_id);
        let line = format!("{message}\n");
        let written = spare.stdin.as_ref().map_or_else(
            || Err(Error::new(ErrorKind::BrokenPipe, "no stdin")),
            |stdin| write_line(stdin, line.as_bytes()),
        );
        if let Err(e) = written {
            log::warn(
                "tasks",
                format_args!("pool adopt write failed for {app_id}: {e}"),
            );
            // Undone, for a cold start: the spare drains on its stdin's
            // EOF, and its exit closes its sandbox.
            self.as_mut().rust_mut().active_by_pid.remove(&pid);
            self.as_mut().forget_registered_pid(&app_id, pid);
            self.as_mut().rust_mut().pool.retired.insert(pid, instance);
            self.as_mut().refill_later(REFILL_DELAY);
            return false;
        }
        self.as_mut()
            .sandbox_app_assigned(&QString::from(&instance), &QString::from(&app_id));
        let mut rust = self.as_mut().rust_mut();
        if let Some(stdin) = spare.stdin {
            rust.pool.adopted.insert(pid, stdin);
        }
        rust.pending_route = None;
        self.as_mut().refill_later(REFILL_DELAY);
        true
    }

    /// An adopted runner exited: its stdin closes.
    pub(super) fn release_adopted(mut self: Pin<&mut Self>, pid: i64) {
        self.as_mut().rust_mut().pool.adopted.remove(&pid);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    fn spare(started: Instant) -> Spare {
        Spare {
            stdin: None,
            pid: 1,
            instance: String::new(),
            started,
            policy: sandbox::Policy::Unconfined,
        }
    }

    fn runner(program: &str, args: &[&str]) -> std::process::Child {
        Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn the_line_arrives_whole() {
        let mut cat = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = cat.stdin.take().unwrap();
        write_line(&stdin, b"{\"appId\":\"notes\"}\n").unwrap();
        drop(stdin);
        let out = cat.wait_with_output().unwrap();
        assert_eq!(out.stdout, b"{\"appId\":\"notes\"}\n");
    }

    #[test]
    fn a_line_past_pipe_buf_is_refused_unsent() {
        let mut sleeper = runner("cat", &[]);
        let stdin = sleeper.stdin.take().unwrap();
        let long = vec![b'x'; libc::PIPE_BUF + 1];
        assert_eq!(
            write_line(&stdin, &long).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
        drop(stdin);
        sleeper.wait().unwrap();
    }

    #[test]
    fn a_runner_that_stopped_reading_does_not_block() {
        let mut sleeper = runner("sleep", &["30"]);
        let stdin = sleeper.stdin.take().unwrap();
        let chunk = vec![b'x'; libc::PIPE_BUF];
        let started = Instant::now();
        let error = loop {
            if let Err(e) = write_line(&stdin, &chunk) {
                break e;
            }
            assert!(started.elapsed() < Duration::from_secs(5));
        };
        assert_eq!(error.kind(), ErrorKind::WouldBlock);
        sleeper.kill().unwrap();
        sleeper.wait().unwrap();
    }

    #[test]
    fn a_runner_that_died_is_an_error_not_a_sigpipe() {
        let mut gone = runner("true", &[]);
        let stdin = gone.stdin.take().unwrap();
        gone.wait().unwrap();
        // The shell's own disposition: SIGPIPE ends the process.
        // SAFETY: restores the default handler; no handler runs Rust code.
        let previous = unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
        let result = write_line(&stdin, b"{}\n");
        // SAFETY: puts back the handler the test harness had.
        unsafe { libc::signal(libc::SIGPIPE, previous) };
        assert_eq!(result.unwrap_err().kind(), ErrorKind::BrokenPipe);
    }

    #[test]
    fn a_young_spare_is_warming() {
        let mut pool = Pool::default();
        assert!(!pool.warming());
        pool.spares[0] = Some(spare(Instant::now().checked_sub(REFILL_DELAY).unwrap()));
        assert!(!pool.warming());
        pool.spares[1] = Some(spare(Instant::now()));
        assert!(pool.warming());
    }
}
