//! The graphics owner is dropped on minimise. Only transfers, the library
//! and managed children outlive it. Both render paths call View::draw.
use crate::{App, draw};
use delivery::{Library, Result};
use egui::{Context, OutputCommand, RawInput};
use gpu::{Backend, Format, Gpu, Screen, Settings, Texture};
use panels::{
    Painter,
    input::{Ears, pointer},
};
use std::{
    io::Cursor,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use window::{
    Kind,
    tool::{self, Ask, Dress, Tool},
};

fn icons() -> Vec<(u32, Vec<u8>)> {
    let ico = include_bytes!("../art/rubrix-launcher.ico");
    let number =
        |i: usize| ico.get(i..i + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes).map(|v| v as usize);
    (0..usize::from(ico[4]))
        .filter_map(|n| {
            let at = number(18 + 16 * n)?;
            let size = number(14 + 16 * n)?;
            let mut reader = png::Decoder::new(Cursor::new(ico.get(at..at + size)?)).read_info().ok()?;
            let mut pixels = vec![0; reader.output_buffer_size()?];
            let info = reader.next_frame(&mut pixels).ok()?;
            Some((info.width, pixels))
        })
        .collect()
}
pub struct View {
    pub gpu: Gpu,
    ctx: Context,
    painter: Painter,
}
impl View {
    pub fn new(backend: Backend) -> Result<Self> {
        let gpu = Gpu::open(&Settings::new(backend))?;
        let painter = Painter::new(&gpu)?;
        Ok(Self { gpu, ctx: draw::context(), painter })
    }
    pub fn draw(
        &mut self,
        app: &mut App,
        target: &Texture,
        mut input: RawInput,
        scale: f32,
        tool: Option<&Tool>,
    ) -> Result<Duration> {
        self.painter.wait(&self.gpu)?;
        input.screen_rect = Some(draw::rect(0., 0., target.width() as f32 / scale, target.height() as f32 / scale));
        input.viewports.entry(input.viewport_id).or_default().native_pixels_per_point = Some(scale);
        let output = self.ctx.run_ui(input, |ui| app.frame(ui));
        let points = output.pixels_per_point;
        let parts = self.ctx.tessellate(output.shapes, points);
        self.painter.paint(&self.gpu, target, points, draw::INK, &parts, output.textures_delta)?;
        if let Some(window) = tool {
            window.set_pointer(pointer(output.platform_output.cursor_icon));
            window.set_writing(output.platform_output.ime.map(|v| {
                let r = v.cursor_rect;
                [r.left(), r.top(), r.width().max(1.), r.height()].map(|v| (v * scale) as f64)
            }));
            for cmd in output.platform_output.commands {
                if let OutputCommand::CopyText(text) = cmd {
                    window.copy(&text)?;
                }
            }
        }
        Ok(output
            .viewport_output
            .values()
            .map(|v| v.repaint_delay)
            .min()
            .unwrap_or(Duration::MAX)
            .min(Duration::from_secs(60)))
    }
}
pub fn run(lib: Library, initial: Option<String>, away: Option<(u32, u32, u64)>) -> Result<()> {
    let began = Instant::now();
    let dress = Dress {
        title: "Rubrix Launcher".into(),
        icons: icons(),
        bar: [[34, 31, 29], [34, 31, 29], [246, 241, 231]],
        least: (960, 620),
    };
    let tool = Tool::open(dress, away.map_or(Kind::Visible(None), |(w, h, _)| Kind::Away(w, h)))?;
    let wake = tool.waker();
    let mut app = App::new(lib, Arc::new(move || wake.wake()));
    if let Some(path) = initial {
        app.open(path);
    }
    let mut graphics: Option<(View, Screen)> = None;
    let mut ears = Ears::focused();
    let mut wait = Duration::ZERO;
    let (tx, rx) = mpsc::channel();
    let mut shown = false;
    let mut first = 0.;
    let mut events = vec![];
    while !app.quit {
        events.clear();
        let state = tool.events(wait, &mut events);
        if events.iter().any(|e| matches!(e, tool::Event::Close)) {
            break;
        }
        if state.size.0 == 0 || state.size.1 == 0 {
            if graphics.take().is_some() {
                app.drop_textures();
                sandbox::Memory::return_unused();
            }
            wait = Duration::from_secs(1);
            continue;
        }
        if graphics.is_none() {
            let view = View::new(Backend::Dx12).or_else(|_| View::new(Backend::Vulkan))?;
            let screen = Screen::with(&view.gpu, tool.handle(), state.size, Format::Plain)?;
            graphics = Some((view, screen));
        }
        let Some((view, screen)) = graphics.as_mut() else { continue };
        let scale = (state.scale as f32 * view.ctx.zoom_factor())
            .min(state.size.0 as f32 / 960.)
            .min(state.size.1 as f32 / 620.);
        let mut input =
            RawInput { time: Some(began.elapsed().as_secs_f64()), focused: state.focus, ..Default::default() };
        for event in &events {
            match event {
                tool::Event::FilesAbove(n) => app.above = *n > 0,
                tool::Event::Files(files) => {
                    app.above = false;
                    if let Some(p) = files.first() {
                        app.file(p.clone());
                    }
                }
                _ => ears.hear(&view.ctx, event, scale, &|| tool.copied(), &mut input.events),
            }
        }
        while let Ok(reply) = rx.try_recv() {
            match reply {
                Ok(paths) => {
                    if let Some(path) = Vec::into_iter(paths).next() {
                        app.file(path)
                    }
                }
                Err(why) => app.error = why,
            }
        }
        screen.resize(state.size);
        if let Some(next) = screen.next(&view.gpu)? {
            wait = view.draw(&mut app, next.texture(), input, scale, Some(&tool))?;
            next.show(&view.gpu)?;
            if !shown {
                tool.show();
                shown = true;
                first = began.elapsed().as_secs_f64() * 1000.;
                if away.is_some() {
                    use std::io::Write;
                    println!("{}", serde_json::json!({"presented":true}));
                    std::io::stdout().flush()?;
                }
            }
        } else {
            wait = Duration::from_millis(100);
        }
        if std::mem::take(&mut app.open_file) && away.is_none() {
            let question = Ask::Files {
                title: "Open a Rubrix game".into(),
                filters: vec![("Rubrix games".into(), vec!["rbix".into()])],
                several: false,
            };
            match tool.ask(&question) {
                Ok(dialog) => {
                    let tx = tx.clone();
                    let wake = tool.waker();
                    std::thread::spawn(move || {
                        let _ = tx.send(dialog.wait());
                        wake.wake();
                    });
                }
                Err(why) => app.error = why,
            }
        }
        if let Some((_, _, seconds)) = away {
            wait = wait.min(Duration::from_secs(seconds).saturating_sub(began.elapsed()));
            if began.elapsed() >= Duration::from_secs(seconds) {
                let m = sandbox::Memory::of_this_program()?;
                // Exercise precisely the same release path as a minimised window.
                drop(graphics.take());
                app.drop_textures();
                sandbox::Memory::return_unused();
                let after = sandbox::Memory::of_this_program()?;
                println!(
                    "{}",
                    serde_json::json!({"first_ms":first,"private":m.private,"resident":m.resident,"after_drop_private":after.private,"after_drop_resident":after.resident})
                );
                break;
            }
        }
    }
    Ok(())
}
