//! Bytes are captured once from a user-entered path. A retry never reopens it.
use super::Submission;
use anyhow::{bail, Context, Result};
use std::{io::Read, os::unix::fs::OpenOptionsExt, path::Path, sync::Arc};

const LIMIT: u64 = 4 * 1024 * 1024;
#[derive(Clone)]
pub struct File {
    pub name: String,
    pub data: Arc<[u8]>,
    target: String,
}
impl File {
    pub fn read(path: &str, target: &str) -> Result<Self> {
        let path = Path::new(path);
        if !path.is_absolute() || !path.symlink_metadata()?.is_file() {
            bail!("Choose an absolute path to a regular file");
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("Expected a UTF-8 filename")?
            .to_string();
        if name.chars().any(char::is_control) {
            bail!("Invalid filename");
        }
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.len() > LIMIT {
            bail!("Choose a regular file up to 4 MiB");
        }
        let mut data = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut data)?;
        if data.len() as u64 > LIMIT {
            bail!("File exceeds 4 MiB");
        }
        Ok(Self {
            name,
            data: data.into(),
            target: target.to_owned(),
        })
    }
}
fn quoted(name: &str) -> String {
    name.replace('%', "%25")
        .replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
        .replace('\\', "%5C")
}
pub(super) fn encode(form: &Submission, url: &url::Url) -> Result<(String, Vec<u8>)> {
    let file = form.file.as_ref().context("No confirmed upload")?;
    let field = form.upload_field.as_ref().context("Missing file field")?;
    if form.method != "POST"
        || file.target != url.as_str()
        || field.is_empty()
        || field.len() > 1024
    {
        bail!("Upload destination changed");
    }
    let mut random = [0; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let boundary = format!("metis-{:032x}", u128::from_ne_bytes(random));
    let mut body = Vec::new();
    for (key, value) in &form.fields {
        body.extend(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{value}\r\n",
                quoted(key)
            )
            .bytes(),
        );
    }
    body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",quoted(field),quoted(&file.name)).bytes());
    body.extend_from_slice(&file.data);
    body.extend(format!("\r\n--{boundary}--\r\n").bytes());
    Ok((format!("multipart/form-data; boundary={boundary}"), body))
}
