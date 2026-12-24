//! Exercise actual controls, two libraries, a room and a silent client.
//! tour PACKAGE RUNTIME_PARENT FRESH_DIR [WIDTH HEIGHT] [warp|vulkan|dx12]
use delivery::{Library, Result};
use egui::{Event, RawInput};
use gpu::{Backend, Format, Texture, TextureSpec};
use launcher::{App, Page, shell::View};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
struct Tour {
    app: App,
    view: View,
    target: Texture,
    start: Instant,
    output: PathBuf,
}
impl Tour {
    fn new(home: &Path, runtimes: &Path, output: &Path, w: u32, h: u32, backend: Backend) -> Result<Self> {
        let mut app = App::new(Library::open(home.into(), runtimes.into())?, Arc::new(|| {}));
        app.testing(0);
        if app.loaded() {
            return Err("Use a fresh directory".into());
        }
        let view = View::new(backend)?;
        let target = view.gpu.texture(&TextureSpec::new("launcher", Format::Plain, w, h).target())?;
        Ok(Self { app, view, target, start: Instant::now(), output: output.into() })
    }
    fn frame(&mut self, events: Vec<Event>) -> Result<()> {
        let input =
            RawInput { events, time: Some(self.start.elapsed().as_secs_f64()), focused: true, ..Default::default() };
        self.view.draw(&mut self.app, &self.target, input, 1., None)?;
        if !self.app.error.is_empty() {
            return Err(self.app.error.clone().into());
        }
        Ok(())
    }
    fn click(&mut self, name: &str) -> Result<()> {
        self.frame(vec![])?;
        let pos = self.app.hits.get(name).ok_or_else(|| format!("Missing {name} on {:?}", self.app.page))?.center();
        self.frame(vec![Event::PointerMoved(pos)])?;
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }])?;
        }
        self.frame(vec![Event::PointerGone])
    }
    fn wait(&mut self) -> Result<()> {
        let start = Instant::now();
        while self.app.busy() {
            if start.elapsed() > Duration::from_secs(60) {
                return Err("Worker timed out".into());
            }
            std::thread::sleep(Duration::from_millis(12));
            self.frame(vec![])?;
        }
        Ok(())
    }
    fn shot(&mut self, name: &str) -> Result<()> {
        self.frame(vec![])?;
        self.frame(vec![])?;
        let pixels = self.view.gpu.read_texture(&self.target)?;
        let file = std::fs::File::create(self.output.join(format!("{name}.png")))?;
        let mut encoder = png::Encoder::new(file, self.target.width(), self.target.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header()?.write_image_data(&pixels)?;
        println!("{}", serde_json::json!({"screen":name,"page":format!("{:?}",self.app.page)}));
        Ok(())
    }
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let package = args.next().ok_or("Expected package")?;
    let runtimes = std::path::absolute(args.next().ok_or("Expected runtimes folder")?)?;
    let output = std::path::absolute(args.next().ok_or("Expected output folder")?)?;
    let w = args.next().unwrap_or("1280".into()).parse()?;
    let h = args.next().unwrap_or("720".into()).parse()?;
    let backend = match args.next().as_deref() {
        Some("warp") => Backend::Warp,
        Some("vulkan") => Backend::Vulkan,
        _ => Backend::Dx12,
    };
    let mut a = Tour::new(&output.join("A"), &runtimes, &output, w, h, backend)?;
    a.shot("empty")?;
    a.click("Add game")?;
    a.shot("add")?;
    a.app.open(package);
    a.wait()?;
    a.shot("review")?;
    a.click("Install")?;
    a.wait()?;
    if !a.app.loaded() {
        return Err("No installed game".into());
    }
    a.click("Library")?;
    a.shot("library")?;
    a.click("Settings")?;
    a.shot("settings")?;
    a.click("Library")?;
    a.click("Host")?;
    a.shot("host")?;
    a.app.throttle(900000);
    a.click("Start server")?;
    a.wait()?;
    a.shot("hosting")?;
    a.click("Join game")?;
    a.wait()?;
    let mut b = Tour::new(&output.join("B"), &runtimes, &output, w, h, backend)?;
    b.app.testing(a.app.discovery().ok_or("Discovery failed")?);
    b.click("Local network")?;
    b.wait()?;
    b.shot("network")?;
    b.click("Inspect")?;
    b.wait()?;
    b.shot("join")?;
    b.click("Install and join")?;
    std::thread::sleep(Duration::from_millis(680));
    b.shot("progress")?;
    b.wait()?;
    if !b.app.loaded() || b.app.page != Page::Library {
        return Err("Join failed".into());
    }
    b.shot("joined")?;
    a.frame(vec![])?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        b.frame(vec![])?;
        std::thread::sleep(Duration::from_millis(30));
    }
    // Optionally exercise a larger collection with real additional releases.
    let mut extra = false;
    for file in args {
        b.app.open(file);
        b.wait()?;
        let primary = if b.app.hits.contains_key("Install release") { "Install release" } else { "Install" };
        b.click(primary)?;
        b.wait()?;
        extra = true;
    }
    if extra {
        b.click("Library")?;
        b.shot("collection")?;
    }
    a.click("Stop server")?;
    a.click("Uninstall")?;
    a.shot("remove")?;
    a.click("Uninstall")?;
    a.wait()?;
    if a.app.loaded() {
        return Err("Uninstall failed".into());
    }
    Ok(())
}
