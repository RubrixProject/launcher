//! Inspect small signed lists separately from consent to fetch a body.
use super::*;
use package_format::{LIMIT, length};

#[derive(Clone, Debug)]
pub enum Source {
    File(PathBuf),
    Folder(PathBuf),
    Web(String),
    Invite(SocketAddrV4, String),
}
#[derive(Clone, Debug)]
pub struct Preview {
    pub source: Source,
    pub release: Release,
    pub room: Option<Room>,
}
fn web(url: &str) -> Result<()> {
    let secure = url.starts_with("https://");
    let rest = url.split_once("://").ok_or("Expected https://")?.1;
    let (authority, path) = rest.split_once('/').ok_or("Include a game file or a folder ending in /.")?;
    let host = if let Some((host, port)) = authority.split_once(':') {
        if port.parse::<u16>()? == 0 {
            return Err("Missing server port.".into());
        }
        host
    } else {
        authority
    };
    if !(secure || url.starts_with("http://") && host == "127.0.0.1")
        || host.len() > 253
        || host.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        || !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~/".contains(&b))
        || path.split('/').any(|s| matches!(s, "." | ".."))
        || !(url.ends_with('/') || url.ends_with(".rbix"))
    {
        return Err("Use an HTTPS .rbix or folder link without credentials, queries or redirects.".into());
    }
    Ok(())
}
impl Source {
    pub fn parse(input: &str) -> Result<Self> {
        if input.len() > 2048 || input.is_empty() || input.chars().any(char::is_control) {
            return Err("Expected a short file name or Rubrix link.".into());
        }
        if let Some(join) = input.strip_prefix("rubrix://join/") {
            let (addr, pin) = join.split_once('/').ok_or("Incomplete invitation. Copy the full join link.")?;
            let addr: SocketAddrV4 = addr.parse()?;
            if !digest(pin)
                || addr.port() == 0
                || addr.ip().is_unspecified()
                || addr.ip().is_broadcast()
                || addr.ip().is_multicast()
            {
                return Err("Invalid session address or fingerprint.".into());
            }
            return Ok(Self::Invite(addr, pin.into()));
        }
        let url = input.strip_prefix("rubrix://install/").unwrap_or(input);
        if input.contains("://") {
            web(url)?;
            return Ok(Self::Web(url.into()));
        }
        if input.starts_with(r"\\") || input.starts_with("//") {
            return Err("Copy the game to a local folder before importing.".into());
        }
        let p = PathBuf::from(input);
        if p.is_dir() {
            Ok(Self::Folder(p))
        } else if p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("rbix")) {
            if p.file_name().is_some_and(|n| n == "manifest.rbix") && p.parent().is_some() {
                let file = local(&p)?;
                let mut header = [0; 12];
                (&file).read_exact(&mut header)?;
                if file.metadata()?.len() == length(&header)? as u64 {
                    return Ok(Self::Folder(p.parent().ok_or("Missing directory")?.into()));
                }
            }
            Ok(Self::File(p))
        } else {
            Err("Open a .rbix file, game folder or Rubrix link.".into())
        }
    }
    pub fn inspect(self) -> Result<Preview> {
        let mut room = None;
        let mut total = None;
        let release = match &self {
            Self::File(path) => {
                let mut f = local(path)?;
                total = Some(f.metadata()?.len());
                header(&mut f)?
            }
            Self::Folder(path) => {
                let release = Release::parse(&bounded(&path.join("manifest.rbix"), LIMIT)?)?;
                for b in &release.game.files {
                    let p = path.join(&b.0);
                    if local(&p).and_then(|f| Ok(f.metadata()?.len())).ok() != Some(b.1.into()) {
                        return Err(format!("Missing or incomplete file {}. Copy the entire game folder.", b.0).into());
                    }
                }
                release
            }
            Self::Web(url) if url.ends_with('/') => {
                let mut bytes = Vec::new();
                http(&format!("{url}manifest.rbix"), 0, None, None)?.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
                Release::parse(&bytes)?
            }
            Self::Web(url) => {
                let mut reader = http(url, 0, None, None)?;
                header(&mut reader)?
            }
            Self::Invite(addr, pin) => {
                let session = Room::fetch(*addr, pin)?;
                let release = session.manifest()?;
                room = Some(session);
                release
            }
        };
        if total.is_some_and(|n| n != release.total()) {
            return Err("Incomplete package or trailing data. Get another copy.".into());
        }
        Ok(Preview { source: self, release, room })
    }
}
fn header(r: &mut dyn Read) -> Result<Release> {
    let mut raw = vec![0; 12];
    r.read_exact(&mut raw)?;
    raw.resize(length(&raw)?, 0);
    r.read_exact(&mut raw[12..])?;
    Ok(Release::parse(&raw)?)
}

fn http(url: &str, offset: u64, end: Option<u64>, expected: Option<u64>) -> Result<Box<dyn Read>> {
    web_object(url)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(120)))
        .timeout_connect(Some(TIMEOUT))
        .timeout_recv_response(Some(TIMEOUT))
        .timeout_per_read(Some(TIMEOUT))
        .build()
        .into();
    let mut get = agent.get(url).header("Accept-Encoding", "identity");
    if let Some(end) = end {
        get = get.header("Range", format!("bytes={offset}-{}", end - 1));
    }
    let response = get.call()?;
    let status = response.status().as_u16();
    let length =
        response.headers().get("Content-Length").and_then(|s| s.to_str().ok()).and_then(|s| s.parse::<u64>().ok());
    if length.is_some_and(|n| n > 291 << 20) {
        return Err("Web package too large.".into());
    }
    if let Some(total) = expected {
        if status == 200 && length != Some(total) {
            return Err("Web object has the wrong size. Use a static file with Content-Length.".into());
        }
        if status == 206 && length.is_some_and(|n| n != total - offset) {
            return Err("Wrong response size.".into());
        }
    }
    if status == 206 && end.is_some() {
        let range = response.headers().get("Content-Range").and_then(|s| s.to_str().ok()).unwrap_or_default();
        if range != format!("bytes {offset}-{}/{}", end.unwrap_or_default() - 1, expected.unwrap_or_default()) {
            return Err("Website returned a different byte range.".into());
        }
    } else if status != 200 {
        return Err(format!("Website returned HTTP {status}. Use a direct link.").into());
    }
    let mut reader = response.into_body().into_reader();
    if status == 200
        && offset > 0
        && (offset > 291 << 20 || io::copy(&mut reader.by_ref().take(offset), &mut io::sink())? != offset)
    {
        return Err("Truncated web package.".into());
    }
    Ok(Box::new(reader))
}
fn web_object(url: &str) -> Result<()> {
    if let Some((base, name)) = url.rsplit_once('/')
        && digest(name)
    {
        return web(&format!("{base}/"));
    }
    web(url)
}
impl Preview {
    /// Only read a local preview before consent. Never fetch network bodies here.
    pub fn local_cover(&self) -> Result<Vec<u8>> {
        if !matches!(self.source, Source::File(_) | Source::Folder(_)) {
            return Err("Cover available after download.".into());
        }
        let i = self.release.game.files.len() - 1;
        let mut data = vec![0; package_format::COVER];
        self.reader(i, 0)?.read_exact(&mut data)?;
        self.release.game.files[i].check(&data)?;
        Ok(data)
    }
    pub(crate) fn reader(&self, index: usize, resume: u64) -> Result<Box<dyn Read>> {
        let list = &self.release.game.files;
        let blob = &list[index];
        let offset = self.release.bytes.len() as u64 + list[..index].iter().map(|b| u64::from(b.1)).sum::<u64>();
        let len = u64::from(blob.1);
        match &self.source {
            Source::File(p) => {
                let mut f = local(p)?;
                f.seek(SeekFrom::Start(offset + resume))?;
                Ok(Box::new(f))
            }
            Source::Folder(p) => {
                let mut f = local(&p.join(&blob.0))?;
                f.seek(SeekFrom::Start(resume))?;
                Ok(Box::new(f))
            }
            Source::Web(url) if url.ends_with('/') => http(&format!("{url}{}", blob.0), resume, Some(len), Some(len)),
            Source::Web(url) => http(url, offset + resume, Some(self.release.total()), Some(self.release.total())),
            Source::Invite(..) => self.room.as_ref().ok_or("No session")?.reader(blob, resume),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_links_we_can_explain() {
        for s in [
            "rubrix://install/https://example.org/a.rbix",
            "https://example.org/folder/",
            "http://127.0.0.1:42/game.rbix",
        ] {
            assert!(Source::parse(s).is_ok(), "{s}")
        }
        for s in [
            "rubrix://join/127.0.0.1:2/x",
            "file:///test.rbix",
            "https://a@b/a.rbix",
            "https://a/../b.rbix",
            "rubrix://install/http://outside/game.rbix",
            "rubrix://install/ftp://a/game.rbix",
            "https://a/b?x.rbix",
            "https://a/%00.rbix",
            "https://a/x\r\n.rbix",
            "https://a/a.dll",
            r"\\host\file.rbix",
        ] {
            assert!(Source::parse(s).is_err(), "{s}")
        }
    }
}
