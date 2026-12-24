//! Rubrix Launcher. One event loop and one application for the desktop and
//! offscreen UI tests. Transfers and server startup run on bounded workers.
mod draw;
mod screens;
pub mod shell;
use delivery::{Host, Library, Play, Preview, Progress, Result, Session, Source, Transfer, discover, slot};
use egui::{Context, TextureHandle};
use package_format::Release;
use std::{
    net::Ipv4Addr,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

#[derive(PartialEq, Eq, Copy, Clone, Debug)]
pub enum Page {
    Library,
    Network,
    Downloads,
    Settings,
    Add,
    Review,
    Host,
    Remove,
}
enum Update {
    Review(Box<Preview>),
    Installed(Box<Release>, Option<Session>),
    Hosted(Session),
    Playing(Session),
    Found(Vec<(String, String)>),
    Done(String),
}
struct Job {
    label: String,
    result: Receiver<Result<Update>>,
    progress: Option<(Transfer, Arc<Mutex<Progress>>)>,
}
pub struct App {
    lib: Library,
    pub page: Page,
    games: Vec<Release>,
    selected: usize,
    preview: Option<Box<Preview>>,
    query: String,
    link: String,
    results: Vec<(String, String)>,
    searched: bool,
    host: Host,
    room: u16,
    job: Option<Job>,
    progress: Progress,
    playing: Option<Session>,
    serving: Option<Session>,
    hosted: Option<Release>,
    notice: String,
    pub error: String,
    history: Vec<String>,
    retry: String,
    cover: Option<(String, TextureHandle)>,
    pub open_file: bool,
    pub quit: bool,
    pub above: bool,
    pub local_test: bool,
    pub hits: std::collections::BTreeMap<String, egui::Rect>,
    pub silent: bool,
    storage: (u64, u64),
    budget: u64,
    wake: Arc<dyn Fn() + Send + Sync>,
}
impl App {
    pub fn new(lib: Library, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let silent = lib.root.join("silent").exists();
        let mut app = Self {
            lib,
            page: Page::Library,
            games: Vec::new(),
            selected: 0,
            preview: None,
            query: String::new(),
            link: String::new(),
            results: vec![],
            searched: false,
            host: Host { bind: Ipv4Addr::UNSPECIFIED, ..Host::default() },
            room: 1,
            job: None,
            progress: Progress::default(),
            playing: None,
            serving: None,
            hosted: None,
            notice: String::new(),
            error: String::new(),
            history: vec![],
            retry: String::new(),
            cover: None,
            open_file: false,
            quit: false,
            above: false,
            local_test: false,
            hits: Default::default(),
            silent,
            storage: (0, 0),
            budget: 0,
            wake,
        };
        app.reload();
        app
    }
    fn reload(&mut self) {
        let selected = self.games.get(self.selected).map(slot);
        match self.lib.catalogue() {
            Ok((list, warning)) => {
                self.games = list;
                if let Some(reason) = warning {
                    self.error = reason;
                }
            }
            Err(e) => self.error = e.to_string(),
        }
        self.selected = self.games.iter().position(|g| Some(slot(g)) == selected).unwrap_or(0);
        self.storage = self.lib.storage().unwrap_or_default();
        self.budget = self.lib.budget();
        self.cover = None;
    }
    fn navigate(&mut self, p: Page) {
        self.notice.clear();
        self.error.clear();
        self.page = p;
        if matches!(p, Page::Library | Page::Settings) {
            self.reload();
        }
    }
    fn start(&mut self, label: &str, work: impl FnOnce(Library) -> Result<Update> + Send + 'static) {
        if self.job.is_some() {
            self.error = "Wait for the current task or pause the download.".into();
            return;
        }
        let lib = self.lib.clone();
        let wake = self.wake.clone();
        let (send, result) = mpsc::sync_channel(1);
        self.notice.clear();
        self.error.clear();
        self.job = Some(Job { label: label.into(), result, progress: None });
        thread::spawn(move || {
            let _ = send.send(work(lib));
            wake();
        });
    }
    pub fn open(&mut self, path: String) {
        self.link = path;
        if self.link.contains("://") {
            self.navigate(Page::Add);
        } else {
            self.inspect();
        }
    }
    fn inspect(&mut self) {
        let text = self.link.trim().to_owned();
        self.start("Reading game information", move |_| Ok(Update::Review(Box::new(Source::parse(&text)?.inspect()?))));
    }
    fn scan(&mut self) {
        let host = if self.local_test { Ipv4Addr::LOCALHOST } else { Ipv4Addr::BROADCAST };
        let port = self.host.discovery.unwrap_or(delivery::DISCOVERY);
        self.start("Looking for local games", move |_| {
            Ok(Update::Found(discover(std::net::SocketAddrV4::new(host, port))?))
        });
    }
    fn options(&self) -> Play {
        Play {
            room: self.room,
            silent: self.silent,
            away: self.local_test,
            ticks: if self.local_test { 120 } else { 0 },
            ..Play::default()
        }
    }
    fn install(&mut self) {
        if self.job.is_some() {
            return;
        }
        let Some(p) = self.preview.clone() else { return };
        if p.room.is_some() && self.playing.is_some() {
            self.error = "Close your game before joining another.".into();
            return;
        }
        let task = Transfer { joining: p.room.is_some(), graphics: p.room.is_some(), ..Default::default() };
        let token = task.clone();
        let rx = Arc::new(Mutex::new(Progress::default()));
        let tx = rx.clone();
        self.retry = self.link.clone();
        self.progress = Progress { total: p.release.game.bytes(), stage: "Preparing", ..Progress::default() };
        self.navigate(Page::Downloads);
        let options = self.options();
        let name = p.release.game.title.clone();
        self.start(&name, move |lib| {
            lib.install(&p, &token, |progress| {
                if let Ok(mut latest) = tx.lock() {
                    *latest = progress;
                }
            })?;
            let session = p.room.as_ref().map(|room| lib.play(&p.release, Some(room), &options)).transpose()?;
            Ok(Update::Installed(Box::new(p.release), session))
        });
        if let Some(job) = &mut self.job {
            job.progress = Some((task, rx));
        }
    }
    fn launch(&mut self, r: &Release) {
        if self.playing.is_some() {
            self.error = "A game is already running. Close it before playing another.".into();
            return;
        }
        match self.lib.play(r, None, &self.options()) {
            Ok(job) => {
                self.playing = Some(job);
                self.notice = "Game running".into();
                self.error.clear();
            }
            Err(e) => self.error = e.to_string(),
        }
    }
    fn begin_host(&mut self, r: Release) {
        let host = self.host.clone();
        self.hosted = Some(r.clone());
        self.start("Starting the local server", move |lib| Ok(Update::Hosted(lib.host(&r, &host)?)))
    }
    fn poll(&mut self, ctx: &Context) {
        if let Some(job) = &mut self.job {
            ctx.request_repaint_after(Duration::from_millis(40));
            if let Some((_, rx)) = &job.progress
                && let Ok(p) = rx.lock()
            {
                self.progress = *p;
            }
            let result = match job.result.try_recv() {
                Ok(v) => Some(v),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err("Task ended. Please try again.".into())),
                Err(_) => None,
            };
            if let Some(result) = result {
                self.job = None;
                match result {
                    Ok(Update::Review(p)) => {
                        self.room = 1;
                        self.preview = Some(p);
                        self.navigate(Page::Review)
                    }
                    Ok(Update::Installed(r, session)) => {
                        self.retry.clear();
                        let text = format!("{}   ·   Release {} installed", r.game.title, r.game.version);
                        self.history.insert(0, text.clone());
                        self.history.truncate(20);
                        self.navigate(Page::Library);
                        self.query.clear();
                        self.selected = self.games.iter().position(|g| slot(g) == slot(&r)).unwrap_or(0);
                        if session.is_some() {
                            self.playing = session;
                        }
                        self.notice = text;
                    }
                    Ok(Update::Playing(game)) => {
                        self.playing = Some(game);
                        self.notice = "Game running".into();
                    }
                    Ok(Update::Hosted(session)) => {
                        self.serving = Some(session);
                        self.navigate(Page::Host);
                    }
                    Ok(Update::Found(list)) => {
                        self.results = list;
                        self.searched = true;
                    }
                    Ok(Update::Done(text)) => {
                        self.reload();
                        self.notice = text;
                    }
                    Err(e) => {
                        self.error = e.to_string();
                        self.reload();
                    }
                }
            }
        }
        for (job, is_host) in [(&mut self.playing, false), (&mut self.serving, true)] {
            if let Some(game) = job {
                ctx.request_repaint_after(Duration::from_millis(350));
                match game.ended() {
                    Ok(false) => continue,
                    Ok(true) => self.notice = if is_host { "Server closed" } else { "Game closed" }.into(),
                    Err(e) => self.error = e.to_string(),
                }
                *job = None;
                if is_host {
                    self.hosted = None;
                }
            }
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn drop_textures(&mut self) {
        self.cover = None
    }
    pub fn file(&mut self, path: PathBuf) {
        self.open(path.display().to_string())
    }
    pub fn testing(&mut self, port: u16) {
        self.local_test = true;
        self.host.bind = Ipv4Addr::LOCALHOST;
        self.host.discovery = Some(port);
    }
    pub fn discovery(&self) -> Option<u16> {
        self.serving.as_ref()?.server.as_ref()?.discovery
    }
    pub fn throttle(&mut self, speed: u64) {
        self.host.speed = speed;
    }
    pub fn loaded(&self) -> bool {
        !self.games.is_empty()
    }
    pub fn link(&self) -> Option<&str> {
        self.serving.as_ref()?.server.as_ref().map(|s| s.link.as_str())
    }
}
impl Drop for App {
    fn drop(&mut self) {
        if let Some(Job { progress: Some((t, _)), .. }) = &self.job {
            t.cancel()
        }
    }
}
