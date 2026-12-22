// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! "install Notion": finds the disk image in Downloads, looks inside, and
//! asks you. Only a click on Approve in the Friday app installs it, and only
//! that exact file: its path, size, modification time and SHA-256 are kept
//! with the approval and compared again before anything is copied.
//!
//! All work happens on a private copy of the disk image, so a file swapped in
//! Downloads halfway through changes nothing. The new app is copied next to
//! its final place and moved in as one step, so a failed copy never leaves a
//! broken app. A replaced app goes to the Trash. The quarantine mark that
//! downloads carry is copied along with the app, so macOS still checks it the
//! first time you open it.

use crate::approvals::{Action, Gates};
use crate::dmg_match::{self, Match};
use crate::tasks::{Error, State, Store};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// How long the app waits for "ready to approve" before it hears that the
/// check is still going. Shorter than the app's own limit of 30 seconds.
pub const REPLY_WITHIN: Duration = Duration::from_secs(20);

const QUICK: Duration = Duration::from_secs(30);
/// Large images are checksummed and their signatures read in full.
const SLOW: Duration = Duration::from_secs(600);

const HDIUTIL: &str = "/usr/bin/hdiutil";
const CODESIGN: &str = "/usr/bin/codesign";

/// What a program said, both streams together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Said {
    pub ok: bool,
    pub text: String,
}

/// Runs a fixed program with these arguments. `None`: it did not start or
/// took too long. Tests put their own in between.
pub type Tool<'a> = &'a dyn Fn(&str, &[&str], Duration) -> Option<Said>;

/// Where apps come from and go to.
#[derive(Debug, Clone)]
pub struct Places {
    pub downloads: PathBuf,
    pub applications: PathBuf,
    /// Private folders for the disk image are made in here.
    pub temp: PathBuf,
}

impl Places {
    fn system() -> Places {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        Places {
            downloads: home.join("Downloads"),
            applications: "/Applications".into(),
            temp: std::env::temp_dir(),
        }
    }
}

/// One exact file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    pub path: PathBuf,
    pub bytes: u64,
    /// Seconds and nanoseconds.
    pub modified: (i64, i64),
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppInfo {
    /// "Notion.app"
    pub file: String,
    pub bundle_id: String,
    pub version: String,
    /// "Developer ID Application: Notion Labs, Incorporated (LBQJ96FQ8D)"
    pub signer: String,
    pub bytes: u64,
}

/// The copy that is already in Applications.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Existing {
    pub version: String,
    pub signer: String,
}

/// Everything you agree to when you approve. Any difference later is a refusal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub image: Stamp,
    pub app: AppInfo,
    pub replaces: Option<Existing>,
}

impl Offer {
    fn name(&self) -> &str {
        self.app.file.trim_end_matches(".app")
    }

    /// The text on the approval card.
    pub fn detail(&self) -> String {
        let mut lines = vec![
            format!(
                "{} {} ({})",
                self.name(),
                self.app.version,
                size(self.app.bytes)
            ),
            format!("Signed by {}", self.app.signer),
        ];
        lines.push(match &self.replaces {
            None => "New: it is not in Applications yet".into(),
            Some(old) => {
                let by = if old.signer == self.app.signer {
                    String::new()
                } else {
                    format!(", which was signed by someone else ({})", old.signer)
                };
                format!(
                    "Replaces version {}{by}. The old copy goes to the Trash",
                    old.version
                )
            }
        });
        lines.push(format!(
            "From {} ({})",
            self.image.path.display(),
            size(self.image.bytes)
        ));
        lines.push(format!("SHA-256 {}", self.image.sha256));
        lines.join("\n")
    }
}

/// "312.4 MB", counted like Finder does.
fn size(bytes: u64) -> String {
    let n = bytes as f64;
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{:.0} KB", n / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", n / 1e6),
        _ => format!("{:.2} GB", n / 1e9),
    }
}

/// Text from inside a download, safe to show: one line, and no invisible
/// characters that could make the approval read differently from what it is.
fn tidy(text: &str) -> String {
    let hidden = |c: &char| {
        c.is_control()
            || matches!(*c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let seen: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !hidden(c))
        .collect();
    seen.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tidy_short(text: &str) -> String {
    tidy(text).chars().take(100).collect()
}

// ---- Reading the Mac ----

/// Runs a program without a shell, a terminal or your environment's settings.
fn run_tool(program: &str, args: &[&str], limit: Duration) -> Option<Said> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        // A question (a licence, a password) reads the end of input and gives up.
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    // Read while it runs: a full pipe would stop the program.
    let drain = |stream: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut s) = stream {
                let _ = s.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let out = drain(child.stdout.take().map(|s| Box::new(s) as _));
    let err = drain(child.stderr.take().map(|s| Box::new(s) as _));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(30)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let text = out.join().unwrap_or_default() + &err.join().unwrap_or_default();
    Some(Said {
        ok: status.success(),
        text,
    })
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::CString;
    use std::io::Read;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    /// `CC_SHA256_CTX` from CommonCrypto, which is part of macOS.
    #[repr(C)]
    struct Context {
        count: [u32; 2],
        hash: [u32; 8],
        buffer: [u32; 16],
    }

    unsafe extern "C" {
        fn CC_SHA256_Init(c: *mut Context) -> i32;
        fn CC_SHA256_Update(c: *mut Context, data: *const u8, len: u32) -> i32;
        fn CC_SHA256_Final(out: *mut u8, c: *mut Context) -> i32;
    }

    pub fn sha256(path: &Path) -> std::io::Result<String> {
        let mut file = std::fs::File::open(path)?;
        let mut context = Context {
            count: [0; 2],
            hash: [0; 8],
            buffer: [0; 16],
        };
        let mut chunk = vec![0u8; 1 << 20];
        let mut out = [0u8; 32];
        // SAFETY: `context` has CommonCrypto's layout and outlives every call;
        // each length is at most the buffer's; the digest is 32 bytes.
        unsafe {
            CC_SHA256_Init(&mut context);
            loop {
                let n = file.read(&mut chunk)?;
                if n == 0 {
                    break;
                }
                CC_SHA256_Update(&mut context, chunk.as_ptr(), n as u32);
            }
            CC_SHA256_Final(out.as_mut_ptr(), &mut context);
        }
        Ok(out.iter().map(|b| format!("{b:02x}")).collect())
    }

    fn rename(from: &Path, to: &Path, how: libc::c_uint) -> std::io::Result<()> {
        let from = CString::new(from.as_os_str().as_bytes())?;
        let to = CString::new(to.as_os_str().as_bytes())?;
        // SAFETY: both are NUL-terminated strings that outlive the call.
        match unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), how) } {
            0 => Ok(()),
            _ => Err(std::io::Error::last_os_error()),
        }
    }

    /// Moves `from` to `to`, and fails if something is there.
    pub fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
        rename(from, to, libc::RENAME_EXCL)
    }

    /// Exchanges the two in one step: there is no moment without the app.
    pub fn swap(a: &Path, b: &Path) -> std::io::Result<()> {
        rename(a, b, libc::RENAME_SWAP)
    }
}

/// Core also builds for the Linux server, where there are no Mac apps.
#[cfg(not(target_os = "macos"))]
mod mac {
    use std::io::{Error, ErrorKind, Result};
    use std::path::Path;

    pub fn sha256(_: &Path) -> Result<String> {
        Err(Error::from(ErrorKind::Unsupported))
    }
    pub fn move_new(_: &Path, _: &Path) -> Result<()> {
        Err(Error::from(ErrorKind::Unsupported))
    }
    pub fn swap(_: &Path, _: &Path) -> Result<()> {
        Err(Error::from(ErrorKind::Unsupported))
    }
}

fn private_dir(parent: &Path, prefix: &str) -> std::io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = parent.join(format!("{prefix}{}-{nanos}", std::process::id()));
    // Fails if it exists, so nobody can prepare it for us.
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    Ok(dir)
}

/// The name of the one disk image that fits, or what to tell you.
fn find(places: &Places, asked: &str) -> Result<PathBuf, String> {
    let entries = std::fs::read_dir(&places.downloads).map_err(|_| {
        "I cannot read your Downloads folder. Allow it for fridayd in System Settings, under Privacy & Security, Files & Folders.".to_string()
    })?;
    let files: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.') && n.to_lowercase().ends_with(".dmg"))
        // A name with hidden characters could show as another one.
        .filter(|n| !n.contains(char::is_control) && tidy(n).len() == n.trim().len())
        .collect();
    match dmg_match::choose(&files, asked) {
        Match::One(file) => Ok(places.downloads.join(file)),
        Match::Several(files) => {
            let shown: Vec<String> = files.iter().take(6).map(|f| format!("• {f}")).collect();
            Err(format!(
                "{} disk images fit. Say \"install\" and the file's name:\n{}",
                files.len(),
                shown.join("\n")
            ))
        }
        Match::None => Err(format!(
            "There is no disk image for {asked} in your Downloads folder."
        )),
    }
}

/// A private copy of the disk image, mounted. Dropping it ejects the image
/// and removes the copy, whatever happened in between.
struct Opened<'a> {
    tool: Tool<'a>,
    dir: PathBuf,
    stamp: Stamp,
}

impl<'a> Opened<'a> {
    /// `expected`: refuse before mounting unless it is this very file.
    fn open(
        tool: Tool<'a>,
        temp: &Path,
        dmg: &Path,
        expected: Option<&Stamp>,
    ) -> Result<Opened<'a>, String> {
        let unreadable = |_| "I cannot read that disk image.".to_string();
        let meta = std::fs::symlink_metadata(dmg).map_err(|_| "The disk image is gone.")?;
        if !meta.is_file() {
            return Err("That disk image is not a regular file.".into());
        }
        let mut opened = Opened {
            tool,
            dir: private_dir(temp, "friday-install-").map_err(unreadable)?,
            stamp: Stamp {
                path: dmg.to_path_buf(),
                bytes: meta.len(),
                modified: (meta.mtime(), meta.mtime_nsec()),
                sha256: String::new(),
            },
        };
        std::fs::create_dir(opened.mount()).map_err(unreadable)?;
        // On the same disk this is an instant clone that takes no space.
        let copied = std::fs::copy(dmg, opened.image()).map_err(unreadable)?;
        opened.stamp.sha256 = mac::sha256(&opened.image()).map_err(unreadable)?;
        if copied != opened.stamp.bytes || expected.is_some_and(|e| *e != opened.stamp) {
            return Err("The disk image has changed since I checked it, so I did not install it. Ask me again to check the new one.".into());
        }
        opened.attach()?;
        Ok(opened)
    }

    fn image(&self) -> PathBuf {
        self.dir.join("image.dmg")
    }

    fn mount(&self) -> PathBuf {
        self.dir.join("volume")
    }

    fn attach(&self) -> Result<(), String> {
        let image = self.image().display().to_string();
        let mount = self.mount().display().to_string();
        let ask = |args: &[&str]| (self.tool)(HDIUTIL, args, QUICK).filter(|s| s.ok);
        let unreadable = "macOS cannot open that disk image. It may be damaged.";
        // Both would stop at a question that only you can answer.
        let locked = ask(&["isencrypted", &image]).ok_or(unreadable)?;
        if locked.text.contains("encrypted: YES") {
            return Err("That disk image needs a password. Open it yourself in Finder.".into());
        }
        let about = ask(&["imageinfo", "-plist", &image]).ok_or(unreadable)?;
        if has_licence(&about.text) {
            return Err("That disk image asks you to accept a licence first. Open it yourself in Finder to read it.".into());
        }
        let args = [
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-mountpoint",
            &mount,
            &image,
        ];
        match (self.tool)(HDIUTIL, &args, SLOW) {
            Some(said) if said.ok => Ok(()),
            Some(_) => Err(unreadable.into()),
            None => Err("Opening the disk image took too long.".into()),
        }
    }

    /// The one app at the top of the disk image.
    fn app(&self) -> Result<PathBuf, String> {
        let entries =
            std::fs::read_dir(self.mount()).map_err(|_| "I cannot read that disk image.")?;
        let mut apps = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let lower = name.to_lowercase();
            if name.starts_with('.') {
                continue;
            }
            if lower.ends_with(".pkg") || lower.ends_with(".mpkg") {
                return Err(format!(
                    "That disk image holds an installer package ({}). I do not run those; open it yourself in Finder.",
                    tidy_short(&name)
                ));
            }
            // Not a link: that could point anywhere on this Mac.
            if lower.ends_with(".app") && entry.file_type().is_ok_and(|t| t.is_dir()) {
                apps.push(entry.path());
            }
        }
        match apps.len() {
            0 => Err("There is no app in that disk image.".into()),
            1 => Ok(apps.remove(0)),
            n => Err(format!(
                "There are {n} apps in that disk image. Open it yourself in Finder and pick one."
            )),
        }
    }
}

impl Drop for Opened<'_> {
    fn drop(&mut self) {
        let mount = self.mount().display().to_string();
        // Not mounted (yet) is an error too, and then there is nothing to do.
        let ejected = (self.tool)(HDIUTIL, &["detach", &mount], QUICK).is_some_and(|s| s.ok);
        if !ejected {
            (self.tool)(HDIUTIL, &["detach", "-force", &mount], QUICK);
        }
        // Never recursive: a volume that stayed mounted must not be touched.
        let _ = std::fs::remove_file(self.image());
        let _ = std::fs::remove_dir(self.mount());
        let _ = std::fs::remove_dir(&self.dir);
    }
}

/// `hdiutil imageinfo -plist` says whether opening shows a licence.
fn has_licence(plist: &str) -> bool {
    plist
        .split_once("<key>Software License Agreement</key>")
        .is_some_and(|(_, rest)| rest.trim_start().starts_with("<true/>"))
}

/// The certificate's name in `codesign -dvv`. `None` when unsigned or ad hoc,
/// which anyone can do.
fn signer(description: &str) -> Option<String> {
    if description
        .lines()
        .any(|l| l.trim() == "Signature=adhoc" || l.contains("not signed at all"))
    {
        return None;
    }
    description
        .lines()
        .find_map(|l| l.strip_prefix("Authority="))
        .map(tidy_short)
        .filter(|s| !s.is_empty())
}

fn info(tool: Tool, app: &Path, key: &str) -> Option<String> {
    let plist = app.join("Contents/Info.plist").display().to_string();
    let args = ["-extract", key, "raw", "-o", "-", &plist];
    tool("/usr/bin/plutil", &args, QUICK)
        .filter(|s| s.ok)
        .map(|s| tidy_short(&s.text))
        .filter(|s| !s.is_empty())
}

fn version(tool: Tool, app: &Path) -> String {
    info(tool, app, "CFBundleShortVersionString")
        .or_else(|| info(tool, app, "CFBundleVersion"))
        .unwrap_or_else(|| "(unknown version)".into())
}

fn signer_of(tool: Tool, app: &Path) -> Option<String> {
    tool(
        CODESIGN,
        &["-d", "--verbose=2", &app.display().to_string()],
        QUICK,
    )
    .filter(|s| s.ok)
    .and_then(|s| signer(&s.text))
}

fn signature_holds(tool: Tool, app: &Path) -> bool {
    let app = app.display().to_string();
    tool(CODESIGN, &["--verify", "--deep", "--strict", &app], SLOW).is_some_and(|s| s.ok)
}

/// Bytes in all files of a folder; links are not followed.
fn folder_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|e| Some((e.path(), std::fs::symlink_metadata(e.path()).ok()?)))
        .map(|(path, meta)| {
            if meta.is_dir() {
                folder_bytes(&path)
            } else {
                meta.len()
            }
        })
        .sum()
}

/// Reads the app, and refuses one that macOS itself would not trust.
fn check_app(tool: Tool, app: &Path) -> Result<AppInfo, String> {
    let file = app
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| tidy(n) == *n && n.ends_with(".app") && n.len() > 4)
        .ok_or(
            "The app in that disk image has a name I cannot show safely, so I will not install it.",
        )?
        .to_string();
    let name = file.trim_end_matches(".app");
    let signer = signer_of(tool, app).ok_or_else(|| {
        format!("{name} is not signed by a developer, so I will not install it. Nobody can tell who made it.")
    })?;
    if !signature_holds(tool, app) {
        return Err(format!(
            "The signature of {name} does not match its contents. It is damaged or was changed, so I will not install it."
        ));
    }
    let path = app.display().to_string();
    let assess = ["--assess", "--type", "execute", "-vv", &path];
    let verdict = tool("/usr/sbin/spctl", &assess, SLOW).unwrap_or_default();
    // With Gatekeeper off, spctl accepts everything.
    if verdict.text.contains("override=security disabled") {
        return Err(format!(
            "Gatekeeper is turned off on this Mac, so I cannot check {name} and will not install it."
        ));
    }
    if !verdict.ok {
        return Err(format!(
            "macOS Gatekeeper does not accept {name}, so I will not install it."
        ));
    }
    let bundle_id = info(tool, app, "CFBundleIdentifier")
        .ok_or_else(|| format!("{name} does not say what it is, so I will not install it."))?;
    if let Some(blocked) = blocked(&format!("{name} {bundle_id}")) {
        return Err(blocked);
    }
    Ok(AppInfo {
        bundle_id,
        version: version(tool, app),
        signer,
        bytes: folder_bytes(app),
        file,
    })
}

/// The copy that would be replaced, if there is one.
fn existing(tool: Tool, places: &Places, new: &AppInfo) -> Result<Option<Existing>, String> {
    let old = places.applications.join(&new.file);
    let Ok(meta) = std::fs::symlink_metadata(&old) else {
        return Ok(None);
    };
    if !meta.is_dir() || info(tool, &old, "CFBundleIdentifier").as_ref() != Some(&new.bundle_id) {
        return Err(format!(
            "There is already something else called {} in Applications, so I will not replace it.",
            new.file
        ));
    }
    Ok(Some(Existing {
        version: version(tool, &old),
        signer: signer_of(tool, &old).unwrap_or_else(|| "nobody".into()),
    }))
}

fn refuse_if_running(tool: Tool, places: &Places, file: &str) -> Result<(), String> {
    let name = file.trim_end_matches(".app");
    let inside = format!("{}/", places.applications.join(file).display());
    let list = tool("/bin/ps", &["-axww", "-o", "comm="], QUICK)
        .filter(|s| s.ok)
        .ok_or("I cannot see which apps are running, so I did not install anything.")?;
    if list.text.lines().any(|l| l.contains(&inside)) {
        return Err(format!("{name} is running. Quit it, then ask me again."));
    }
    Ok(())
}

fn blocked(text: &str) -> Option<String> {
    let text = text.to_lowercase();
    ["Instagram", "Snapchat"]
        .iter()
        .find(|b| text.contains(&b.to_lowercase()))
        .map(|b| format!("{b} is blocked by Friday's privacy rules."))
}

fn look(tool: Tool, places: &Places, image: &Opened) -> Result<(PathBuf, Offer), String> {
    let path = image.app()?;
    let app = check_app(tool, &path)?;
    let replaces = existing(tool, places, &app)?;
    refuse_if_running(tool, places, &app.file)?;
    let image = image.stamp.clone();
    Ok((
        path,
        Offer {
            image,
            app,
            replaces,
        },
    ))
}

// ---- Asking you ----

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS app_installs (
    task_id INTEGER PRIMARY KEY,
    offer   TEXT NOT NULL
)";

fn save(store: &Store, task: i64, offer: &Offer) -> Result<(), Error> {
    store.conn().execute_batch(SCHEMA)?;
    store.conn().execute(
        "INSERT INTO app_installs (task_id, offer) VALUES (?1, ?2)",
        params![task, json!(offer).to_string()],
    )?;
    Ok(())
}

fn load(store: &Store, task: i64) -> Result<Option<Offer>, Error> {
    store.conn().execute_batch(SCHEMA)?;
    let text: Option<String> = store
        .conn()
        .query_row(
            "SELECT offer FROM app_installs WHERE task_id = ?1",
            [task],
            |r| r.get(0),
        )
        .optional()?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
}

/// Whether this task installs an app, which only the Friday app may approve.
pub fn is_install(store: &Store, task: i64) -> Result<bool, Error> {
    store.conn().execute_batch(SCHEMA)?;
    let n: i64 = store.conn().query_row(
        "SELECT COUNT(*) FROM app_installs WHERE task_id = ?1",
        [task],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// The task already waiting for your answer about this same, unchanged file.
fn already_asked(store: &Store, dmg: &Path) -> Option<(i64, Offer)> {
    let meta = std::fs::symlink_metadata(dmg).ok()?;
    let waiting = Gates::new(store).ok()?.pending().ok()?;
    waiting.iter().find_map(|a| {
        let offer = load(store, a.task_id).ok()??;
        let same = offer.image.path == dmg
            && offer.image.bytes == meta.len()
            && offer.image.modified == (meta.mtime(), meta.mtime_nsec());
        same.then_some((a.task_id, offer))
    })
}

/// Looks inside the disk image and files the question. Installs nothing.
pub fn propose(
    store: &Store,
    tool: Tool,
    places: &Places,
    asked: &str,
    now: i64,
) -> Result<String, String> {
    if let Some(no) = blocked(asked) {
        return Err(no);
    }
    let dmg = find(places, asked)?;
    let ready = |offer: &Offer| {
        format!(
            "{} {} is ready to install. Approve it in the dashboard, under Friday Core.",
            offer.name(),
            offer.app.version
        )
    };
    if let Some((_, offer)) = already_asked(store, &dmg) {
        return Ok(ready(&offer));
    }
    let text = |e: Error| e.to_string();
    let task = store.add(&format!("install {asked}"), now).map_err(text)?;
    store
        .transition(task.id, State::Planning, None, now)
        .map_err(text)?;
    let looked = Opened::open(tool, &places.temp, &dmg, None)
        .and_then(|image| look(tool, places, &image).map(|(_, offer)| offer));
    let offer = match looked {
        Ok(offer) => offer,
        Err(why) => {
            let _ = store.transition(task.id, State::Failed, Some(&why), now);
            return Err(why);
        }
    };
    // Recorded first: from its first moment the question is one for the app only.
    save(store, task.id, &offer).map_err(text)?;
    Gates::new(store)
        .and_then(|g| g.check(task.id, &Action::Install(offer.detail()), now))
        .map_err(text)?
        .ok_or("The install gate did not ask, so I stopped.")?;
    Ok(ready(&offer))
}

/// `install_app(app)`: replies when the question is ready, or after `wait`
/// that it is still checking. The check itself goes on.
pub fn request(args: &Value, wait: Option<Duration>) -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Err("Installing apps only works on a Mac.".into());
    }
    let asked = args["app"].as_str().map(tidy).unwrap_or_default();
    let asked = dmg_match::app_words(&asked);
    if asked.is_empty() || asked.chars().count() > 200 {
        return Err("Which app should I install?".into());
    }
    let (done, answer) = mpsc::channel();
    std::thread::spawn(move || {
        let result = open_store().and_then(|store| {
            let now = crate::limits::now();
            propose(&store, &run_tool, &Places::system(), &asked, now)
        });
        let _ = done.send(result);
    });
    let stopped = || Err("The check stopped unexpectedly. Nothing was installed.".to_string());
    match wait {
        None => answer.recv().unwrap_or_else(|_| stopped()),
        Some(wait) => match answer.recv_timeout(wait) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Ok("I am still checking the disk image. When it is ready, you can approve it in the dashboard, under Friday Core.".into()),
            Err(mpsc::RecvTimeoutError::Disconnected) => stopped(),
        },
    }
}

fn open_store() -> Result<Store, String> {
    let path = std::env::var_os("FRIDAY_DB")
        .map(PathBuf::from)
        .unwrap_or_else(crate::tasks::default_db_path);
    Store::open(&path).map_err(|e| e.to_string())
}

// ---- After you approved ----

/// `{"op": "approve", "id": 3}` from the Friday app, when task 3 installs an
/// app: records your answer and calls `start`. `None` for everything else.
pub fn answer_approve(
    store: &Store,
    message: &[u8],
    now: i64,
    start: &dyn Fn(i64),
) -> Option<Value> {
    let message: Value = serde_json::from_slice(message).ok()?;
    if message["op"] != "approve" {
        return None;
    }
    let id = message["id"].as_i64()?;
    if !is_install(store, id).unwrap_or(false) {
        return None;
    }
    let approved = Gates::new(store)
        .and_then(|g| g.approve_in_app(id, now))
        .and_then(|_| store.get(id));
    Some(match approved {
        Ok(task) => {
            start(id);
            json!({"ok": true, "result": task})
        }
        Err(e) => json!({"ok": false, "error": e.to_string()}),
    })
}

/// Installs in the background; the task shows how it went.
pub fn start(task: i64) {
    std::thread::spawn(move || {
        let Ok(store) = open_store() else { return };
        let result = install(
            &store,
            &run_tool,
            &Places::system(),
            task,
            &crate::limits::now,
        );
        let _ = crate::audit::AuditLog::new(crate::audit::default_dir(), Vec::new()).record(
            crate::audit::Entry {
                ts: crate::limits::now(),
                task_id: Some(task),
                actor: "friday".into(),
                action: "app_installed".into(),
                detail: if result.is_ok() { "ok" } else { "failed" }.into(),
            },
        );
    });
}

/// Uses up the approval of exactly this offer. An approval works once.
fn take_approval(store: &Store, task: i64, offer: &Offer) -> Result<(), String> {
    Gates::new(store).map_err(|e| e.to_string())?;
    let changed = store
        .conn()
        .execute(
            "UPDATE approvals SET state = 'used' WHERE task_id = ?1 AND kind = 'install' AND detail = ?2 AND state = 'approved'",
            params![task, offer.detail()],
        )
        .map_err(|e| e.to_string())?;
    if changed == 1 {
        Ok(())
    } else {
        Err("You have not approved this install.".into())
    }
}

/// Installs what `task` offered, if you approved it and nothing has changed.
pub fn install(
    store: &Store,
    tool: Tool,
    places: &Places,
    task: i64,
    now: &dyn Fn() -> i64,
) -> Result<String, String> {
    // One at a time, so two installs never see each other half done.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let offer = load(store, task)
        .map_err(|e| e.to_string())?
        .ok_or("That task does not install anything.")?;
    take_approval(store, task, &offer)?;
    let wanted = || {
        store
            .get(task)
            .is_ok_and(|t| t.state == State::Running)
            .then_some(())
            .ok_or("Cancelled. Nothing was installed.".to_string())
    };
    let result = copy_and_swap(tool, places, &offer, &wanted);
    match &result {
        Ok(done) => {
            let _ = store.transition(task, State::Checking, None, now());
            let _ = store.transition(task, State::Done, Some(done), now());
        }
        Err(why) => {
            let _ = store.transition(task, State::Failed, Some(why), now());
        }
    }
    result
}

/// The folder in Applications where the new copy is prepared.
struct Staging {
    dir: PathBuf,
    /// The replaced app is in here: then nothing in it may be deleted.
    holds_old: bool,
}

impl Drop for Staging {
    fn drop(&mut self) {
        if self.holds_old {
            let _ = std::fs::remove_dir(&self.dir); // Only works when empty.
        } else {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

fn copy_and_swap(
    tool: Tool,
    places: &Places,
    offer: &Offer,
    wanted: &dyn Fn() -> Result<(), String>,
) -> Result<String, String> {
    let name = offer.name();
    let not_allowed = |e: std::io::Error| match e.raw_os_error() {
        Some(libc::EPERM | libc::EACCES) => format!(
            "macOS did not let me change Applications, so {name} was not installed. Allow fridayd in System Settings, under Privacy & Security, App Management."
        ),
        Some(libc::ENOSPC) => format!("There is not enough free space to install {name}."),
        _ => format!("{name} was not installed: {e}."),
    };
    let image = Opened::open(tool, &places.temp, &offer.image.path, Some(&offer.image))?;
    let (source, found) = look(tool, places, &image)?;
    if found != *offer {
        return Err(format!(
            "Something changed since you approved {name}, so I did not install it. Ask me again."
        ));
    }

    let mut staging = Staging {
        dir: private_dir(&places.applications, ".friday-install-").map_err(not_allowed)?,
        holds_old: false,
    };
    let staged = staging.dir.join(&offer.app.file);
    let paths = [source.display().to_string(), staged.display().to_string()];
    let copied = tool("/usr/bin/ditto", &[&paths[0], &paths[1]], SLOW).is_some_and(|s| s.ok);
    if !copied || !signature_holds(tool, &staged) {
        return Err(format!(
            "Copying {name} failed, so it was not installed. Check that there is enough free space."
        ));
    }

    // Copying takes a while: look once more just before the step that counts.
    refuse_if_running(tool, places, &offer.app.file)?;
    wanted()?;
    let place = places.applications.join(&offer.app.file);
    let Some(old) = &offer.replaces else {
        mac::move_new(&staged, &place).map_err(not_allowed)?;
        return Ok(format!(
            "Installed {name} {} in Applications.",
            offer.app.version
        ));
    };
    if existing(tool, places, &offer.app)?.as_ref() != Some(old) {
        return Err(format!(
            "The installed {name} changed since you approved this, so I left it alone. Ask me again."
        ));
    }
    staging.holds_old = true;
    if let Err(e) = mac::swap(&staged, &place) {
        staging.holds_old = false;
        return Err(not_allowed(e));
    }
    let trashed = tool("/usr/bin/trash", &["-s", &paths[1]], QUICK).is_some_and(|s| s.ok)
        && std::fs::symlink_metadata(&staged).is_err();
    if !trashed {
        if mac::swap(&staged, &place).is_ok() {
            staging.holds_old = false;
            return Err(format!(
                "I could not move the old {name} to the Trash, so I put it back. The new one was not installed."
            ));
        }
        return Err(format!(
            "The new {name} is installed, but I could not move the old one to the Trash. It is in {}.",
            staging.dir.display()
        ));
    }
    Ok(format!(
        "Installed {name} {} in Applications. The old version {} is in the Trash.",
        offer.app.version, old.version
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_macos_prints() {
        let signed = "Identifier=a.b\nAuthority=Developer ID Application: Me (T1)\nAuthority=Apple Root CA\n";
        assert_eq!(
            signer(signed).as_deref(),
            Some("Developer ID Application: Me (T1)")
        );
        assert_eq!(signer("Signature=adhoc\nAuthority=x\n"), None);
        assert_eq!(signer("a.app: code object is not signed at all\n"), None);
        assert!(has_licence(
            "<key>Software License Agreement</key>\n\t<true/>"
        ));
        assert!(!has_licence(
            "<key>Software License Agreement</key>\n<false/><true/>"
        ));
        assert_eq!(size(312_400_000), "312.4 MB");
        // Nothing in a download can add lines to the approval or hide in it.
        assert_eq!(
            tidy("1.0\nSigned by \u{202e}Apple\u{200b}"),
            "1.0 Signed by Apple"
        );
    }

    #[test]
    fn asks_for_a_name_and_keeps_blocked_apps_out() {
        let store = Store::in_memory().unwrap();
        let places = Places {
            downloads: "/nonexistent".into(),
            applications: "/nonexistent".into(),
            temp: "/nonexistent".into(),
        };
        let tool = |_: &str, _: &[&str], _: Duration| -> Option<Said> { panic!("runs nothing") };
        let ask = |app: &str| propose(&store, &tool, &places, app, 1).unwrap_err();
        assert!(ask("Instagram").contains("blocked"));
        assert!(ask("Notion").contains("Downloads"));
        assert!(store.list().unwrap().is_empty());
    }

    /// Real disk images and copies in a temporary folder. Only the verdicts on
    /// signatures, the list of running apps and the Trash are made up.
    #[cfg(target_os = "macos")]
    mod with_images {
        use super::*;
        use std::cell::{Cell, RefCell};
        use std::fs;

        const PLIST: &str = r#"<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>ID</string><key>CFBundleShortVersionString</key><string>VERSION</string></dict></plist>"#;

        struct World {
            root: PathBuf,
            places: Places,
            store: Store,
            signed: Cell<bool>,
            gatekeeper: RefCell<Said>,
            running: RefCell<String>,
            trash_works: Cell<bool>,
        }

        impl Drop for World {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.root);
            }
        }

        fn app(dir: &Path, id: &str, version: &str) {
            fs::create_dir_all(dir.join("Contents")).unwrap();
            let plist = PLIST.replace("ID", id).replace("VERSION", version);
            fs::write(dir.join("Contents/Info.plist"), plist).unwrap();
        }

        impl World {
            fn new() -> World {
                let root = private_dir(&std::env::temp_dir(), "friday-test-").unwrap();
                let at = |n: &str| {
                    fs::create_dir(root.join(n)).unwrap();
                    root.join(n)
                };
                let places = Places {
                    downloads: at("Downloads"),
                    applications: at("Applications"),
                    temp: at("temp"),
                };
                at("trash");
                World {
                    places,
                    root,
                    store: Store::in_memory().unwrap(),
                    signed: Cell::new(true),
                    gatekeeper: RefCell::new(Said {
                        ok: true,
                        text: "source=Notarized Developer ID".into(),
                    }),
                    running: RefCell::default(),
                    trash_works: Cell::new(true),
                }
            }

            fn tool(&self, program: &str, args: &[&str], limit: Duration) -> Option<Said> {
                let said = |ok, text: &str| {
                    Some(Said {
                        ok,
                        text: text.into(),
                    })
                };
                match program {
                    CODESIGN if args[0] == "-d" && !self.signed.get() => {
                        said(true, "Signature=adhoc")
                    }
                    CODESIGN => said(true, "Authority=Developer ID Application: Me (T1)"),
                    "/usr/sbin/spctl" => Some(self.gatekeeper.borrow().clone()),
                    "/bin/ps" => said(true, &self.running.borrow()),
                    "/usr/bin/trash" => {
                        if self.trash_works.get() {
                            let from = Path::new(args[1]);
                            let to = self.root.join("trash").join(from.file_name().unwrap());
                            fs::rename(from, to).unwrap();
                        }
                        said(self.trash_works.get(), "")
                    }
                    HDIUTIL | "/usr/bin/ditto" | "/usr/bin/plutil" => {
                        run_tool(program, args, limit)
                    }
                    other => panic!("must not run {other}"),
                }
            }

            /// A disk image in Downloads with whatever `fill` puts in it.
            fn image(&self, name: &str, fill: &dyn Fn(&Path)) -> PathBuf {
                let source = private_dir(&self.root, "source-").unwrap();
                fill(&source);
                let dmg = self.places.downloads.join(name);
                let (from, to) = (source.display().to_string(), dmg.display().to_string());
                let args = [
                    "create",
                    "-quiet",
                    "-ov",
                    "-fs",
                    "HFS+",
                    "-srcfolder",
                    &from,
                    "-volname",
                    "Demo",
                    &to,
                ];
                assert!(run_tool(HDIUTIL, &args, SLOW).unwrap().ok);
                dmg
            }

            fn demo(&self, version: &str) -> PathBuf {
                self.image("Demo-1.dmg", &|d| {
                    app(&d.join("Demo.app"), "a.demo", version);
                    std::os::unix::fs::symlink("/Applications", d.join("Applications")).unwrap();
                })
            }

            fn propose(&self) -> Result<String, String> {
                let tool = |p: &str, a: &[&str], l: Duration| self.tool(p, a, l);
                propose(&self.store, &tool, &self.places, "demo", 1)
            }

            fn install(&self, task: i64) -> Result<String, String> {
                let tool = |p: &str, a: &[&str], l: Duration| self.tool(p, a, l);
                install(&self.store, &tool, &self.places, task, &|| 2)
            }

            fn approve(&self, task: i64) {
                let gates = Gates::new(&self.store).unwrap();
                gates.approve_in_app(task, 2).unwrap();
            }

            fn installed(&self) -> Option<String> {
                let plist = self
                    .places
                    .applications
                    .join("Demo.app/Contents/Info.plist");
                fs::read_to_string(plist).ok()
            }

            /// No mounted copy, no half-made app.
            fn is_clean(&self) {
                assert_eq!(fs::read_dir(&self.places.temp).unwrap().count(), 0);
                let apps = fs::read_dir(&self.places.applications).unwrap();
                assert!(apps.flatten().all(|e| e.file_name() == "Demo.app"));
            }
        }

        #[test]
        fn installs_only_after_approval_in_the_app_and_only_once() {
            let w = World::new();
            let dmg = w.demo("1.2");
            let mark = "0081;65000000;Safari;";
            let path = dmg.display().to_string();
            let xattr = |args: &[&str]| run_tool("/usr/bin/xattr", args, QUICK).unwrap();
            assert!(xattr(&["-w", "com.apple.quarantine", mark, &path]).ok);
            assert!(w.propose().unwrap().contains("Demo 1.2 is ready"));
            let detail = Gates::new(&w.store).unwrap().pending().unwrap()[0]
                .detail
                .clone();
            for part in ["Demo 1.2 (", "Me (T1)", "New:", "Demo-1.dmg", "SHA-256 "] {
                assert!(detail.contains(part), "{part}: {detail}");
            }
            // Asking twice does not make two questions.
            w.propose().unwrap();
            assert_eq!(w.store.list().unwrap().len(), 1);

            assert!(w.install(1).unwrap_err().contains("not approved"));
            let outside = Gates::new(&w.store).unwrap().approve(1, 2);
            assert!(matches!(outside, Err(Error::OnlyInApp(1))));
            assert_eq!(w.installed(), None);

            let started = Cell::new(0);
            let click = json!({"op": "approve", "id": 1}).to_string();
            let start = |id| started.set(id);
            let reply = answer_approve(&w.store, click.as_bytes(), 2, &start).unwrap();
            assert_eq!((&reply["ok"], started.get()), (&json!(true), 1));
            assert!(w.install(1).unwrap().contains("Installed Demo 1.2"));
            assert!(w.installed().unwrap().contains("1.2"));
            assert_eq!(w.store.get(1).unwrap().state, State::Done);
            let copy = w.places.applications.join("Demo.app").display().to_string();
            assert!(xattr(&["-p", "com.apple.quarantine", &copy]).ok);
            assert!(w.install(1).unwrap_err().contains("not approved"));
            w.is_clean();
        }

        #[test]
        fn a_file_swapped_after_approval_is_refused() {
            let w = World::new();
            w.demo("1.2");
            w.propose().unwrap();
            w.approve(1);
            w.demo("6.6");
            assert!(w.install(1).unwrap_err().contains("has changed"));
            assert_eq!(w.installed(), None);
            assert_eq!(w.store.get(1).unwrap().state, State::Failed);
            w.is_clean();
        }

        #[test]
        fn same_size_and_time_but_other_bytes_is_refused() {
            let w = World::new();
            let dmg = w.demo("1.2");
            w.propose().unwrap();
            w.approve(1);
            let time = fs::metadata(&dmg).unwrap().modified().unwrap();
            let mut bytes = fs::read(&dmg).unwrap();
            bytes[100] ^= 1;
            fs::write(&dmg, bytes).unwrap();
            let file = fs::File::options().write(true).open(&dmg).unwrap();
            file.set_modified(time).unwrap();
            assert!(w.install(1).unwrap_err().contains("has changed"));
            assert_eq!(w.installed(), None);
        }

        #[test]
        fn the_old_copy_goes_to_the_trash_or_stays() {
            let w = World::new();
            app(&w.places.applications.join("Demo.app"), "a.demo", "1.0");
            w.demo("1.2");
            w.propose().unwrap();
            let detail = Gates::new(&w.store).unwrap().pending().unwrap()[0]
                .detail
                .clone();
            assert!(detail.contains("Replaces version 1.0"), "{detail}");
            w.approve(1);
            w.trash_works.set(false);
            assert!(w.install(1).unwrap_err().contains("put it back"));
            assert!(w.installed().unwrap().contains("1.0"));
            w.is_clean();

            w.trash_works.set(true);
            w.propose().unwrap();
            w.approve(2);
            *w.running.borrow_mut() = format!(
                "{}/Demo.app/Contents/MacOS/Demo",
                w.places.applications.display()
            );
            assert!(w.install(2).unwrap_err().contains("is running"));
            assert!(w.propose().unwrap_err().contains("is running"));
            w.running.borrow_mut().clear();

            w.propose().unwrap();
            w.approve(4);
            assert!(w.install(4).unwrap().contains("in the Trash"));
            assert!(w.installed().unwrap().contains("1.2"));
            let old = fs::read_to_string(w.root.join("trash/Demo.app/Contents/Info.plist"));
            assert!(old.unwrap().contains("1.0"));
            w.is_clean();
        }

        #[test]
        fn untrusted_apps_are_never_offered() {
            let w = World::new();
            w.demo("1.2");
            w.signed.set(false);
            assert!(w.propose().unwrap_err().contains("not signed"));
            w.signed.set(true);
            w.gatekeeper.borrow_mut().text = "override=security disabled".into();
            assert!(w.propose().unwrap_err().contains("turned off"));
            *w.gatekeeper.borrow_mut() = Said::default();
            assert!(
                w.propose()
                    .unwrap_err()
                    .contains("Gatekeeper does not accept")
            );
            *w.gatekeeper.borrow_mut() = Said {
                ok: true,
                text: String::new(),
            };
            app(&w.places.applications.join("Demo.app"), "other.app", "1.0");
            assert!(w.propose().unwrap_err().contains("something else"));
            assert!(Gates::new(&w.store).unwrap().pending().unwrap().is_empty());
            w.is_clean();
        }

        #[test]
        fn packages_empty_and_crowded_images_are_left_to_you() {
            let w = World::new();
            w.image("demo.dmg", &|d| {
                app(&d.join("Demo.app"), "a.demo", "1");
                fs::write(d.join("Demo.pkg"), "x").unwrap();
            });
            assert!(w.propose().unwrap_err().contains("installer package"));
            w.image("demo.dmg", &|d| {
                fs::write(d.join("readme"), "x").unwrap();
                std::os::unix::fs::symlink("/System/Applications/Chess.app", d.join("Demo.app"))
                    .unwrap();
            });
            assert!(w.propose().unwrap_err().contains("no app"));
            w.image("demo.dmg", &|d| {
                app(&d.join("Demo.app"), "a.demo", "1");
                app(&d.join("Other.app"), "a.other", "1");
            });
            assert!(w.propose().unwrap_err().contains("2 apps"));
            fs::write(w.places.downloads.join("demo.dmg"), "not an image").unwrap();
            assert!(w.propose().unwrap_err().contains("damaged"));
            w.is_clean();
        }

        /// The real checks, on an app that nobody signed.
        #[test]
        fn macos_itself_refuses_an_unsigned_app() {
            let w = World::new();
            w.demo("1.2");
            let tool = |p: &str, a: &[&str], l: Duration| match p {
                "/usr/bin/trash" => panic!("nothing to trash"),
                _ => run_tool(p, a, l),
            };
            let why = propose(&w.store, &tool, &w.places, "demo", 1).unwrap_err();
            assert!(why.contains("not signed"), "{why}");
            assert_eq!(
                mac::sha256(Path::new("/dev/null")).unwrap(),
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
            );
        }
    }
}
