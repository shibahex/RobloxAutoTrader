//! Starting and stopping the bot from the page. The bot runs as a child of
//! this program (`main.py --trade`, or the release's TradebotRBX binary), and
//! its output is kept so startup errors can be shown.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use shared::{BotState, BotStatus};

use crate::procs;

/// Lines of output kept.
const KEEP_LINES: usize = 300;
/// How long a stop waits for the bot to exit by itself before killing it.
const STOP_WAIT: Duration = Duration::from_secs(10);

pub struct Bot {
    dir: PathBuf,
    command: Result<Vec<String>, String>,
    run: Mutex<Run>,
    output: Arc<Mutex<VecDeque<String>>>,
}

#[derive(Default)]
struct Run {
    child: Option<Child>,
    since: i64,
    stopping: bool,
    exited: Option<(Option<i32>, i64)>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// How to run the bot in `dir`: given on the command line, the Python
/// source with its virtualenv, or a release binary.
pub(crate) fn find_command(dir: &Path, given: Option<String>) -> Result<Vec<String>, String> {
    if let Some(given) = given {
        let parts: Vec<String> = given.split_whitespace().map(str::to_string).collect();
        return if parts.is_empty() { Err("--bot-cmd is empty".into()) } else { Ok(parts) };
    }
    if dir.join("main.py").exists() {
        let venvs = if cfg!(windows) {
            [".venv/Scripts/python.exe", "venv/Scripts/python.exe"]
        } else {
            [".venv/bin/python", "venv/bin/python"]
        };
        let python = venvs
            .iter()
            .map(|v| dir.join(v))
            .find(|p| p.exists())
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| if cfg!(windows) { "python".into() } else { "python3".into() });
        return Ok(vec![python, "main.py".into(), "--trade".into()]);
    }
    for name in ["TradebotRBX.exe", "TradebotRBX"] {
        if dir.join(name).exists() {
            return Ok(vec![dir.join(name).display().to_string(), "--trade".into()]);
        }
    }
    Err(format!("Couldn't find the bot in {} (no main.py or TradebotRBX).", dir.display()))
}

/// Terminal colors and cursor codes out, so the page shows plain text.
pub(crate) fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                // Parameters, then one final letter
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() || c == '~' {
                        break;
                    }
                }
            }
            continue;
        }
        if c != '\r' {
            out.push(c);
        }
    }
    out
}

impl Bot {
    pub fn new(dir: PathBuf, given: Option<String>) -> Self {
        Bot {
            command: find_command(&dir, given),
            dir,
            run: Mutex::new(Run::default()),
            output: Arc::new(Mutex::new(VecDeque::new())),
        }
    }

    pub fn status(&self) -> BotStatus {
        let mut run = self.run.lock().expect("bot lock");
        Self::reap(&mut run);
        let state = match (&run.child, run.stopping, run.exited) {
            (Some(child), true, _) => BotState::Stopping { pid: child.id() },
            (Some(child), false, _) => BotState::Running { pid: child.id(), since: run.since },
            (None, _, Some((code, at))) => BotState::Exited { code, at },
            (None, _, None) => BotState::Stopped,
        };
        let running = run.child.is_some();
        drop(run);
        BotStatus {
            state,
            command: self.command.as_ref().ok().map(|c| c.join(" ")),
            problem: self.command.as_ref().err().cloned(),
            output: self.output.lock().map(|o| o.iter().cloned().collect()).unwrap_or_default(),
            elsewhere: if running { None } else { self.log_age() },
        }
    }

    /// Notes the exit of a bot that stopped by itself.
    fn reap(run: &mut Run) {
        if let Some(child) = run.child.as_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                if !run.stopping {
                    run.exited = Some((status.code(), now()));
                }
                run.child = None;
                run.stopping = false;
            }
        }
    }

    /// Seconds since the newest log file changed, if in the last 10 minutes.
    fn log_age(&self) -> Option<i64> {
        let newest = std::fs::read_dir(self.dir.join("logs"))
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|e| e.metadata().ok()?.modified().ok())
            .max()?;
        let age = SystemTime::now().duration_since(newest).ok()?.as_secs() as i64;
        (age < 600).then_some(age)
    }

    pub fn start(&self) -> Result<(), String> {
        let command = self.command.clone()?;
        let mut run = self.run.lock().map_err(|_| "busy")?;
        Self::reap(&mut run);
        if run.child.is_some() {
            return Err("The bot is already running.".into());
        }
        let mut child = Command::new(&command[0])
            .args(&command[1..])
            .current_dir(&self.dir)
            .env("PYTHONUNBUFFERED", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Couldn't start {}: {e}", command[0]))?;

        if let Ok(mut output) = self.output.lock() {
            output.clear();
        }
        for pipe in [
            child.stdout.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
            child.stderr.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let output = self.output.clone();
            std::thread::spawn(move || {
                // Not lines(): it stops at the first bytes that aren't UTF-8
                for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                    let line = plain(&String::from_utf8_lossy(&line));
                    if line.trim().is_empty() {
                        continue;
                    }
                    if let Ok(mut output) = output.lock() {
                        if output.len() == KEEP_LINES {
                            output.pop_front();
                        }
                        output.push_back(line);
                    }
                }
            });
        }
        run.child = Some(child);
        run.since = now();
        run.stopping = false;
        run.exited = None;
        Ok(())
    }

    /// Asks the bot to stop (Ctrl+C, so it says "Stopped" and exits cleanly),
    /// then kills it if it hasn't after STOP_WAIT. Blocking.
    pub fn stop(&self) -> Result<(), String> {
        {
            let mut run = self.run.lock().map_err(|_| "busy")?;
            Self::reap(&mut run);
            if run.child.is_none() {
                return Err("The bot isn't running.".into());
            }
            run.stopping = true;
            if let Some(child) = run.child.as_mut() {
                interrupt(child);
            }
        }
        let started = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let mut run = self.run.lock().map_err(|_| "busy")?;
            Self::reap(&mut run);
            let Some(child) = run.child.as_mut() else {
                return Ok(());
            };
            if started.elapsed() > STOP_WAIT {
                procs::kill_all(child);
                run.child = None;
                run.stopping = false;
                return Ok(());
            }
        }
    }

    /// The bot's command without --trade (for --sample-trades).
    pub fn base_command(&self) -> Result<Vec<String>, String> {
        let mut command = self.command.clone()?;
        if command.last().is_some_and(|a| a == "--trade") {
            command.pop();
        }
        Ok(command)
    }

    pub fn running(&self) -> bool {
        self.run
            .lock()
            .map(|mut r| {
                Self::reap(&mut r);
                r.child.is_some()
            })
            .unwrap_or(false)
    }
}

#[cfg(unix)]
fn interrupt(child: &mut Child) {
    // SAFETY: kill(2) with a pid we own and a standard signal
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGINT);
    }
}

#[cfg(not(unix))]
fn interrupt(child: &mut Child) {
    // Windows has no Ctrl+C for another process's console here: stop it now
    if !procs::kill_inner(child) {
        procs::kill_all(child);
    }
}
