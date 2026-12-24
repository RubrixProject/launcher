//! Atomic publication of signed lists. Objects and partial files are disposable
//! until a list names them. A crashed writer releases its OS file lock.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct Library {
    pub root: PathBuf,
    pub runtimes: PathBuf,
}
pub fn slot(release: &Release) -> String {
    format!("{}-{}", release.id, release.game.version)
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub fetched: u64,
    pub resumed: u64,
    pub stage: &'static str,
}
#[derive(Clone, Default)]
pub struct Transfer {
    pub stop: Arc<AtomicBool>,
    /// Also prepare the graphics for an immediate windowed join.
    pub joining: bool,
    pub graphics: bool,
}
impl Transfer {
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed)
    }
    fn check(&self) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            Err("Installation paused. Reopen the same game to resume.".into())
        } else {
            Ok(())
        }
    }
}
impl Library {
    pub fn open(root: PathBuf, runtimes: PathBuf) -> Result<Self> {
        let lib = Self { root, runtimes };
        fs::create_dir_all(lib.objects())?;
        if let Ok(_lock) = lib.lock() {
            lib.trim(lib.budget())?;
        }
        Ok(lib)
    }
    pub fn objects(&self) -> PathBuf {
        self.root.join("objects")
    }
    fn lock(&self) -> Result<File> {
        let file = File::options().create(true).truncate(false).write(true).open(self.root.join("install.lock"))?;
        file.try_lock().map_err(|_| "Another installation is active. Try again when it finishes.")?;
        Ok(file)
    }
    pub(crate) fn path(&self, r: &Release) -> PathBuf {
        self.objects().join(format!("{}.game", slot(r)))
    }
    pub fn budget(&self) -> u64 {
        bounded(&self.root.join("cache-limit"), 20)
            .ok()
            .and_then(|b| std::str::from_utf8(&b).ok()?.parse().ok())
            .unwrap_or(512 << 20)
            .min(4096 << 20)
    }
    pub fn set_budget(&self, n: u64) -> Result<()> {
        let _lock = self.lock()?;
        atomic(&self.root.join("cache-limit"), n.to_string().as_bytes())?;
        self.trim(self.budget())
    }
    pub fn list(&self) -> Result<Vec<Release>> {
        let (games, warning) = self.catalogue()?;
        if let Some(reason) = warning {
            return Err(reason.into());
        }
        Ok(games)
    }
    /// Keep healthy games playable if one installed list is damaged. Collection
    /// uses the strict version above and leaves all objects alone in that case.
    pub fn catalogue(&self) -> Result<(Vec<Release>, Option<String>)> {
        let mut warning = None;
        let mut out = Vec::new();
        for entry in fs::read_dir(self.objects())? {
            let path = entry?.path();
            if !path.extension().is_some_and(|s| s == "game") {
                continue;
            }
            let release = bounded(&path, package_format::LIMIT).and_then(|bytes| Ok(Release::parse(&bytes)?));
            match release {
                Ok(r) if self.path(&r) == path => out.push(r),
                _ => {
                    warning = Some(format!(
                        "One game has a damaged installation ({}). Open the original package to repair it.",
                        path.file_stem().unwrap_or_default().to_string_lossy()
                    ))
                }
            }
        }
        out.sort_by(|a, b| a.game.title.cmp(&b.game.title).then(b.game.version.cmp(&a.game.version)));
        Ok((out, warning))
    }
    pub fn select(&self, which: &str) -> Result<Release> {
        let (list, _) = self.catalogue()?;
        list.iter()
            .find(|r| slot(r) == which || r.id == which || r.game.slug == which)
            .cloned()
            .ok_or("Game is not installed. Use Library to choose a version.".into())
    }
    pub fn cover(&self, r: &Release) -> Result<Vec<u8>> {
        let b = r.game.files.last().ok_or("Missing cover.")?;
        let data = bounded(&self.objects().join(&b.0), package_format::COVER)?;
        b.check(&data)?;
        Ok(data)
    }
    pub fn missing(&self, r: &Release) -> u64 {
        r.game
            .files
            .iter()
            .filter(|b| !self.objects().join(&b.0).metadata().is_ok_and(|m| m.len() == u64::from(b.1)))
            .map(|b| u64::from(b.1))
            .sum()
    }
    pub fn storage(&self) -> Result<(u64, u64)> {
        let live = self.live()?;
        let (mut games, mut cache) = (0, 0);
        for f in fs::read_dir(self.objects())? {
            let f = f?;
            let n = f.metadata()?.len();
            if f.path().extension().is_some_and(|e| e == "game")
                || live.contains(&f.file_name().to_string_lossy().to_string())
            {
                games += n
            } else {
                cache += n
            }
        }
        Ok((games, cache))
    }
    fn live(&self) -> Result<BTreeSet<String>> {
        Ok(self.list()?.into_iter().flat_map(|r| r.game.files.into_iter().map(|b| b.0)).collect())
    }
    fn trim(&self, budget: u64) -> Result<()> {
        let Ok(live) = self.live() else { return Ok(()) };
        let mut garbage = Vec::new();
        for f in fs::read_dir(self.objects())? {
            let f = f?;
            let name = f.file_name().to_string_lossy().into_owned();
            if live.contains(&name) {
                continue;
            }
            if name.ends_with(".writing") || name.ends_with(".pending") {
                fs::remove_file(f.path())?;
            } else if digest(name.trim_end_matches(".part")) {
                let meta = f.metadata()?;
                garbage.push((meta.modified()?, meta.len(), f.path()));
            }
        }
        garbage.sort();
        let mut bytes = 0;
        for (_, n, p) in garbage.into_iter().rev() {
            if n == 0 || bytes + n > budget {
                fs::remove_file(p)?;
            } else {
                bytes += n;
            }
        }
        Ok(())
    }
    pub fn clear(&self) -> Result<()> {
        let _lock = self.lock()?;
        self.trim(0)?;
        let base = self.root.join("runtime-cache");
        if base.is_dir() {
            for version in fs::read_dir(base)? {
                for kind in ["screen", "host"] {
                    let code = version.as_ref().map_err(|e| e.to_string())?.path().join(kind).join("code");
                    if code.is_dir() {
                        for f in fs::read_dir(code)? {
                            let p = f?.path();
                            if p.extension().is_some_and(|s| s == "code" || s == "done") {
                                fs::remove_file(p)?;
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
    pub fn remove(&self, r: &Release) -> Result<()> {
        let _lock = self.lock()?;
        let lease = self.lease(r, false)?;
        fs::remove_file(self.path(r))?;
        drop(lease);
        self.trim(0)
    }
    pub(crate) fn lease(&self, r: &Release, shared: bool) -> Result<File> {
        let file = local(&self.path(r))?;
        if shared { file.try_lock_shared() } else { file.try_lock() }
            .map_err(|_| "Close the running game or server first.")?;
        Ok(file)
    }
    pub fn install(&self, p: &Preview, t: &Transfer, mut notify: impl FnMut(Progress)) -> Result<Progress> {
        let _lock = self.lock()?;
        let result = self.install_locked(p, t, &mut notify);
        self.trim(self.budget())?;
        result
    }
    fn install_locked(&self, p: &Preview, t: &Transfer, notify: &mut impl FnMut(Progress)) -> Result<Progress> {
        let r = &p.release;
        self.runtime(r, false)?;
        let path = self.path(r);
        let same = path.exists() && bounded(&path, package_format::LIMIT).is_ok_and(|bytes| bytes == r.bytes);
        if !same
            && path.exists()
            && bounded(&path, package_format::LIMIT).ok().is_some_and(|b| Release::parse(&b).is_ok())
        {
            return Err(
                "The creator already used this release number for different content. Request a newer version.".into()
            );
        }
        let mut progress = Progress { total: r.game.bytes(), stage: "Checking files", ..Progress::default() };
        let mut stream = None;
        let mut warm = None;
        let mut repaired = false;
        for (i, b) in r.game.files.iter().enumerate() {
            t.check()?;
            let file = self.objects().join(&b.0);
            let len = u64::from(b.1);
            let cached = valid(&file, b, i).is_ok();
            if cached {
                // Refuse a damaged local copy even if we already have the original.
                if matches!(p.source, Source::File(_) | Source::Folder(_)) {
                    let mut reader = p.reader(i, 0)?;
                    let mut h = blake3::Hasher::new();
                    if io::copy(&mut reader.by_ref().take(len), &mut h)? != len || h.finalize().to_hex().as_str() != b.0
                    {
                        return Err("The file you opened is damaged. Keep the existing installation.".into());
                    }
                }
                stream = None;
                progress.done += len;
                notify(progress);
            } else {
                repaired = true;
                let part = file.with_extension("part");
                let mut n = part.metadata().map_or(0, |m| m.len());
                if n > len {
                    fs::remove_file(&part)?;
                    n = 0;
                }
                progress.stage = match i {
                    0 => "Game module",
                    n if n + 1 == r.game.files.len() => "Cover artwork",
                    _ => "Scene and assets",
                };
                progress.resumed += n;
                progress.done += n;
                notify(progress);
                if n < len {
                    let packed_web = matches!(&p.source,Source::Web(url) if !url.ends_with('/'));
                    let mut reader = match stream.take() {
                        Some(s) if n == 0 => s,
                        _ => p.reader(i, n)?,
                    };
                    let mut out = File::options().create(true).append(true).open(&part)?;
                    let mut buf = [0; 65536];
                    let began = Instant::now();
                    while n < len {
                        t.check()?;
                        if began.elapsed() > Duration::from_secs(180) {
                            return Err("Download timed out. Reopen to resume.".into());
                        }
                        let size = buf.len().min((len - n) as usize);
                        let got = reader.read(&mut buf[..size])?;
                        if got == 0 {
                            return Err("Interrupted download. Reopen the same game to resume.".into());
                        }
                        out.write_all(&buf[..got])
                            .map_err(|e| format!("Could not store the game. Check free space and retry. {e}"))?;
                        n += got as u64;
                        progress.done += got as u64;
                        progress.fetched += got as u64;
                        notify(progress);
                    }
                    out.sync_all()?;
                    if packed_web {
                        stream = Some(reader);
                    }
                } else {
                    stream = None;
                }
                if let Err(why) = valid(&part, b, i) {
                    fs::remove_file(part)?;
                    return Err(why);
                }
                fs::rename(&part, &file)?;
            }
            if i == 0 && (!same || !cached || t.graphics) {
                warm = Some(self.warm(r, t)?);
            }
        }
        progress.stage = "Preparing Rubrix Engine";
        notify(progress);
        if let Some(mut job) = warm {
            job.finish(Duration::from_secs(90), Some(&t.stop))?;
        }
        t.check()?;
        if !same || repaired {
            let pending = path.with_extension("pending");
            atomic(&pending, &r.bytes)?;
            self.validate(r, &pending, &t.stop)?;
            t.check()?;
            fs::rename(pending, path)?;
        }
        progress.stage = "Installed";
        notify(progress);
        Ok(progress)
    }
}
fn valid(path: &Path, b: &Blob, index: usize) -> Result<()> {
    let mut f = local(path)?;
    if f.metadata()?.len() != u64::from(b.1) {
        return Err("Incomplete content.".into());
    }
    let mut h = blake3::Hasher::new();
    if index < 2 {
        let mut prefix = [0; 8];
        f.read_exact(&mut prefix)?;
        Game::check_kind(index, &prefix)?;
        h.update(&prefix);
    }
    io::copy(&mut f.take(u64::from(b.1) + 1), &mut h)?;
    if h.finalize().to_hex().as_str() != b.0 {
        return Err("Content verification failed. Get a fresh copy and try again.".into());
    }
    Ok(())
}
