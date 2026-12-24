//! Only programs under the trusted installation run. Signed content supplies
//! no executable names, working directory, switches, environment or cache paths.
use super::*;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::sync::mpsc::{self, Receiver};

#[derive(Clone, Debug)]
pub struct Host {
    pub bind: Ipv4Addr,
    pub port: u16,
    pub discovery: Option<u16>,
    pub capacity: u16,
    pub rooms: u16,
    /// Optional per-stream limit in bytes/sec, for operators and tests.
    pub speed: u64,
}
impl Default for Host {
    fn default() -> Self {
        Self { bind: Ipv4Addr::LOCALHOST, port: 0, discovery: Some(DISCOVERY), capacity: 8, rooms: 1, speed: 0 }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Play {
    pub room: u16,
    pub ticks: u64,
    pub away: bool,
    pub silent: bool,
    pub capture: Option<PathBuf>,
}
pub struct Session {
    pub server: Option<Server>,
    child: Child,
    rx: Receiver<Value>,
    diagnostic: Option<thread::JoinHandle<String>>,
    _lease: Option<File>,
    pub events: Vec<Value>,
    began: Instant,
}
impl Session {
    fn start(mut cmd: Command, lease: Option<File>) -> Result<Self> {
        let began = Instant::now();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start Rubrix Engine. Repair its installation. {e}"))?;
        let stdout = child.stdout.take().ok_or("Missing runtime output")?;
        let mut stderr = child.stderr.take().ok_or("Missing runtime diagnostics")?;
        let (tx, rx) = mpsc::sync_channel(64);
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                if !matches!(reader.by_ref().take(65536).read_until(b'\n', &mut line), Ok(1..)) {
                    break;
                }
                if !line.ends_with(b"\n") {
                    let _ = reader.skip_until(b'\n');
                    continue;
                }
                if let Ok(v) = serde_json::from_slice::<Value>(&line)
                    && v.get("log").is_none()
                    && v["event"] != "log"
                {
                    let _ = tx.try_send(v);
                }
            }
        });
        let diagnostic = Some(thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stderr.by_ref().take(2048).read_to_end(&mut bytes);
            let _ = io::copy(&mut stderr, &mut io::sink());
            String::from_utf8_lossy(&bytes).into_owned()
        }));
        Ok(Self { server: None, child, rx, diagnostic, _lease: lease, events: vec![], began })
    }
    fn drain(&mut self) {
        while let Ok(mut v) = self.rx.try_recv() {
            if let Some(fields) = v.as_object_mut() {
                fields.insert("observed_ms".into(), (self.began.elapsed().as_micros() as f64 / 1000.).into());
                if self.events.len() == 64 {
                    self.events.remove(0);
                }
                self.events.push(v);
            }
        }
    }
    pub fn ended(&mut self) -> Result<bool> {
        self.drain();
        let Some(status) = self.child.try_wait()? else { return Ok(false) };
        // The helper has closed both pipes. Collect its last status before reporting.
        for v in self.rx.recv_timeout(Duration::from_millis(50)).into_iter() {
            self.events.push(v);
        }
        self.drain();
        if !status.success() {
            let why = self.diagnostic.take().and_then(|d| d.join().ok()).unwrap_or_default();
            let text =
                self.events.iter().find(|v| v["event"] == "failed").and_then(|v| v["text"].as_str()).unwrap_or("");
            return Err(format!("Rubrix Engine stopped ({status}). {why} {text}").into());
        }
        Ok(true)
    }
    pub fn finish(&mut self, timeout: Duration, stop: Option<&AtomicBool>) -> Result<()> {
        let until = Instant::now() + timeout;
        while !self.ended()? {
            if Instant::now() >= until {
                return Err("Runtime timed out. Check the game and retry.".into());
            }
            if stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
                return Err("Stopped. Reopen to resume.".into());
            }
            thread::sleep(Duration::from_millis(5))
        }
        Ok(())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.server = None;
        drop(self.child.stdin.take());
        let until = Instant::now() + Duration::from_millis(500);
        while self.child.try_wait().ok().flatten().is_none() {
            if Instant::now() >= until {
                let _ = self.child.kill();
                let _ = self.child.wait();
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn program(root: &Path, name: &str) -> PathBuf {
    root.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}
impl Library {
    pub fn runtime(&self, r: &Release, screen: bool) -> Result<PathBuf> {
        let g = &r.game;
        let line = format!("{}-{}.{}-{}", g.engine, g.interface[0], g.interface[1], g.wire);
        let runtime = self.runtimes.join(&line);
        for name in ["game-host", "run-game", "session", "player"] {
            if !screen && name == "player" {
                continue;
            }
            if !program(&runtime, name).is_file() {
                return Err(format!("Missing {name} for Rubrix Engine {} (interface {}.{}, network {}). Install the trusted runtime folder {line} beside Launcher.",g.engine,g.interface[0],g.interface[1],g.wire).into());
            }
        }
        Ok(runtime)
    }
    fn command(&self, r: &Release, screen: bool, name: &str) -> Result<Command> {
        let runtime = self.runtime(r, screen)?;
        let mut cmd = Command::new(program(&runtime, name));
        let folder = self
            .root
            .join("runtime-cache")
            .join(runtime.file_name().ok_or("No runtime name")?)
            .join(if screen { "screen" } else { "host" });
        cmd.current_dir(&runtime).arg(self.objects().join(&r.game.files[0].0)).arg("--folder").arg(folder);
        Ok(cmd)
    }
    pub(crate) fn warm(&self, r: &Release, t: &Transfer) -> Result<Session> {
        let mut cmd = self.command(r, t.graphics, "run-game")?;
        cmd.arg("--warm");
        if t.graphics {
            let name = if t.joining { format!("{}-visitor-0", r.id) } else { r.id.clone() };
            cmd.arg("--host").arg(program(&self.runtime(r, true)?, "player")).arg("--prepare-for").arg(name);
        }
        Session::start(cmd, None)
    }
    fn game(&self, r: &Release, path: &Path, screen: bool, net: bool) -> Result<Command> {
        let mut cmd = self.command(r, screen, if net { "session" } else { "run-game" })?;
        cmd.arg("--content")
            .arg(path)
            .arg("--argument")
            .arg(&r.game.argument)
            .arg("--seed")
            .arg(r.game.seed.to_string())
            .arg("--attached");
        if !net {
            cmd.args(["--json", "--scenery", "none"]);
        }
        Ok(cmd)
    }
    pub(crate) fn validate(&self, r: &Release, pending: &Path, stop: &AtomicBool) -> Result<()> {
        let mut cmd = self.game(r, pending, false, false)?;
        cmd.args(["--fast", "--ticks", "1"]);
        Session::start(cmd, None)?.finish(Duration::from_secs(90), Some(stop))
    }
    pub fn play(&self, r: &Release, room: Option<&Room>, p: &Play) -> Result<Session> {
        let lease = self.lease(r, true)?;
        let screen = p.ticks == 0 || p.away || p.capture.is_some();
        let mut cmd = self.game(r, &self.path(r), screen, room.is_some())?;
        if let Some(room) = room {
            if hash(&r.bytes) != room.manifest_hash || p.room.max(1) > room.count {
                return Err("Wrong release or room for this invitation.".into());
            }
            cmd.arg("--join").arg(&room.invite).arg("--room").arg(p.room.max(1).to_string());
        }
        cmd.arg("--ticks").arg(p.ticks.to_string());
        if let Some(path) = &p.capture {
            if room.is_none() || p.ticks == 0 {
                return Err("Capture needs a timed room visit".into());
            }
            cmd.arg("--capture").arg(path);
        } else if p.away {
            if p.ticks == 0 {
                return Err("Use a tick limit outside the desktop".into());
            }
            cmd.args(["--away", "1280x720", "--rate", "60", "--silent"]);
        } else if screen {
            cmd.arg("--window");
            if p.silent {
                cmd.arg("--silent");
            }
        } else if room.is_none() {
            cmd.arg("--fast");
        }
        Session::start(cmd, Some(lease))
    }
    pub fn host(&self, r: &Release, h: &Host) -> Result<Session> {
        if !(1..=64).contains(&h.capacity) || !(1..=64).contains(&h.rooms) {
            return Err("Select 1–64 rooms and seats.".into());
        }
        let lease = self.lease(r, true)?;
        let mut cmd = self.game(r, &self.path(r), false, true)?;
        cmd.arg("--listen")
            .arg(format!("{}:{}", h.bind, h.port))
            .arg("--capacity")
            .arg(h.capacity.to_string())
            .arg("--rooms")
            .arg(h.rooms.to_string());
        let mut job = Session::start(cmd, Some(lease))?;
        let limit = Instant::now() + Duration::from_secs(90);
        loop {
            if job.ended()? {
                return Err("The host closed before it was ready.".into());
            }
            if let Some(invite) = job.events.iter().find_map(|v| v["invite"].as_str()) {
                job.server = Some(Server::open(self, r, h, invite)?);
                return Ok(job);
            }
            if Instant::now() > limit {
                return Err("Timed out opening a room.".into());
            }
            thread::sleep(Duration::from_millis(10))
        }
    }
}
