//! What services print.
//!
//! Output goes to a file and to a limited buffer in memory, from which viewers read. A viewer that
//! is too slow misses lines. The service never waits for one.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::watch;
use ts_rs::TS;

use crate::infrastructure::files::create_private_dir;

const MAX_LINE_BYTES: usize = 16 * 1024;
const BUFFER_LINES: usize = 5_000;
const BUFFER_BYTES: usize = 4 * 1024 * 1024;
const RUNS_KEPT: usize = 5;
/// A run keeps at most two files of this size, the current and the previous one.
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const BATCH_INTERVAL: Duration = Duration::from_millis(50);
const BATCH_BYTES: usize = 64 * 1024;
const MAX_MATCHES: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LogBatch {
    /// The service was started again, so earlier lines belong to another run.
    pub reset: bool,
    /// Lines that the viewer missed before these.
    pub skipped: u32,
    /// The number of the first line, counted from 0 in each run.
    pub first: u32,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct LogMatches {
    /// The latest matching lines, in order.
    pub lines: Vec<String>,
    /// There were more matches than can be shown.
    pub truncated: bool,
}

/// The output of one service, across its runs.
pub struct ServiceLog {
    directory: PathBuf,
    content: Mutex<Content>,
    changed: watch::Sender<()>,
}

struct Content {
    /// Grows with each start, so that viewers notice a new run.
    run: u64,
    lines: VecDeque<String>,
    bytes: usize,
    /// The number of the first line that is still in `lines`.
    first: u32,
    file: Option<RunFile>,
}

struct RunFile {
    path: PathBuf,
    file: File,
    bytes: u64,
}

/// How far a viewer has read.
#[derive(Default)]
pub struct Cursor {
    run: Option<u64>,
    next: u32,
}

impl ServiceLog {
    /// Begins with the end of the latest run's output, which can be from an earlier session.
    pub fn open(directory: PathBuf) -> Self {
        let mut content = Content {
            run: 0,
            lines: VecDeque::new(),
            bytes: 0,
            first: 0,
            file: None,
        };
        if let Some(latest) = run_files(&directory).last() {
            match read_end(latest, BUFFER_BYTES as u64) {
                Ok(lines) => lines.into_iter().for_each(|line| content.push(line)),
                Err(error) => tracing::warn!(%error, "could not read an earlier log"),
            }
        }
        Self {
            directory,
            content: Mutex::new(content),
            changed: watch::Sender::new(()),
        }
    }

    fn content(&self) -> MutexGuard<'_, Content> {
        self.content.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts an empty log. Run IDs sort by time.
    pub fn begin_run(&self, run_id: &str) {
        let file = create_private_dir(&self.directory)
            .and_then(|()| RunFile::create(self.directory.join(format!("{run_id}.log"))))
            .inspect_err(|error| tracing::warn!(%error, "output is kept in memory only"))
            .ok();
        for old in run_files(&self.directory).iter().rev().skip(RUNS_KEPT) {
            let _ = fs::remove_file(old);
            let _ = fs::remove_file(previous_part(old));
        }
        let mut content = self.content();
        *content = Content {
            run: content.run + 1,
            lines: VecDeque::new(),
            bytes: 0,
            first: 0,
            file,
        };
        drop(content);
        self.changed.send_replace(());
    }

    pub fn append(&self, lines: Vec<String>) {
        if lines.is_empty() {
            return;
        }
        let mut content = self.content();
        if let Some(file) = &mut content.file
            && let Err(error) = file.write(&lines)
        {
            tracing::warn!(%error, "output is no longer written to a file");
            content.file = None;
        }
        lines.into_iter().for_each(|line| content.push(line));
        drop(content);
        self.changed.send_replace(());
    }

    /// Returns `None` if there is nothing new.
    fn read(&self, cursor: &mut Cursor) -> Option<LogBatch> {
        let content = self.content();
        let reset = cursor.run != Some(content.run);
        if reset {
            *cursor = Cursor {
                run: Some(content.run),
                next: content.first,
            };
        }
        let skipped = content.first.saturating_sub(cursor.next);
        let first = cursor.next + skipped;
        let mut bytes = 0;
        let lines: Vec<String> = content
            .lines
            .iter()
            .skip((first - content.first) as usize)
            .take_while(|line| {
                let fits = bytes < BATCH_BYTES;
                bytes += line.len();
                fits
            })
            .cloned()
            .collect();
        cursor.next = first + lines.len() as u32;
        (reset || !lines.is_empty()).then_some(LogBatch {
            reset,
            skipped,
            first,
            lines,
        })
    }

    /// Passes everything that is in the buffer to `send`, and then new lines as they arrive, until
    /// the task is aborted.
    pub async fn follow(&self, send: impl Fn(LogBatch)) {
        let mut changed = self.changed.subscribe();
        let mut cursor = Cursor::default();
        loop {
            changed.mark_unchanged();
            while let Some(batch) = self.read(&mut cursor) {
                send(batch);
                // Limits how often a viewer is updated, however fast the service prints.
                tokio::time::sleep(BATCH_INTERVAL).await;
            }
            if changed.changed().await.is_err() {
                return;
            }
        }
    }

    /// Finds lines of the latest run, ignoring case and colors. Reads files.
    pub fn search(&self, text: &str) -> io::Result<LogMatches> {
        let text = text.to_lowercase();
        let mut matches = LogMatches {
            lines: Vec::new(),
            truncated: false,
        };
        let mut found = VecDeque::new();
        let Some(latest) = run_files(&self.directory).pop() else {
            return Ok(matches);
        };
        for path in [previous_part(&latest), latest] {
            let file = match File::open(&path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            for line in BufReader::new(file).lines() {
                let line = line?;
                if without_escapes(&line).to_lowercase().contains(&text) {
                    if found.len() == MAX_MATCHES {
                        found.pop_front();
                        matches.truncated = true;
                    }
                    found.push_back(line);
                }
            }
        }
        matches.lines = found.into();
        Ok(matches)
    }
}

impl Content {
    fn push(&mut self, line: String) {
        self.bytes += line.len();
        self.lines.push_back(line);
        while self.lines.len() > BUFFER_LINES || self.bytes > BUFFER_BYTES {
            self.bytes -= self.lines.pop_front().map_or(0, |line| line.len());
            self.first += 1;
        }
    }
}

impl RunFile {
    fn create(path: PathBuf) -> io::Result<Self> {
        let file = File::options()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)?;
        Ok(Self {
            path,
            file,
            bytes: 0,
        })
    }

    fn write(&mut self, lines: &[String]) -> io::Result<()> {
        let mut text = lines.join("\n");
        text.push('\n');
        if self.bytes > 0 && self.bytes + text.len() as u64 > MAX_FILE_BYTES {
            fs::rename(&self.path, previous_part(&self.path))?;
            *self = Self::create(self.path.clone())?;
        }
        self.file.write_all(text.as_bytes())?;
        self.bytes += text.len() as u64;
        Ok(())
    }
}

/// The log files of a service, oldest first.
fn run_files(directory: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "log"))
        .collect();
    files.sort();
    files
}

fn previous_part(file: &Path) -> PathBuf {
    file.with_extension("previous")
}

fn read_end(path: &Path, limit: u64) -> io::Result<Vec<String>> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(limit);
    file.seek(SeekFrom::Start(start))?;
    let mut text = Vec::new();
    file.take(limit).read_to_end(&mut text)?;
    let text = String::from_utf8_lossy(&text);
    // The first line is incomplete unless reading began at the start of the file.
    let lines = text.lines().skip(usize::from(start > 0));
    Ok(lines.map(str::to_owned).collect())
}

/// Removes terminal escape sequences, such as colors.
fn without_escapes(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        if character != '\u{1b}' {
            text.push(character);
        } else if characters.next() == Some('[') {
            characters.find(|end| ('@'..='~').contains(end));
        }
    }
    text
}

/// Turns chunks of output into lines.
#[derive(Default)]
pub struct LineSplitter {
    partial: Vec<u8>,
}

impl LineSplitter {
    pub fn push(&mut self, mut chunk: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        while let Some(end) = chunk.iter().position(|byte| *byte == b'\n') {
            self.partial.extend_from_slice(&chunk[..end]);
            chunk = &chunk[end + 1..];
            self.split_long(&mut lines);
            lines.push(to_line(&self.partial));
            self.partial.clear();
        }
        self.partial.extend_from_slice(chunk);
        self.split_long(&mut lines);
        lines
    }

    /// What is left when the output ends without a line break.
    pub fn finish(self) -> Vec<String> {
        if self.partial.is_empty() {
            Vec::new()
        } else {
            vec![to_line(&self.partial)]
        }
    }

    fn split_long(&mut self, lines: &mut Vec<String>) {
        while self.partial.len() > MAX_LINE_BYTES {
            // Not in the middle of a character: those bytes all begin with the bits 10.
            let end = (MAX_LINE_BYTES - 3..=MAX_LINE_BYTES)
                .rev()
                .find(|end| self.partial[*end] & 0b1100_0000 != 0b1000_0000)
                .unwrap_or(MAX_LINE_BYTES);
            lines.push(to_line(&self.partial[..end]));
            self.partial.drain(..end);
        }
    }
}

/// A carriage return starts the line again, as progress displays do. Only the final text counts.
fn to_line(bytes: &[u8]) -> String {
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    let start = bytes.iter().rposition(|byte| *byte == b'\r');
    String::from_utf8_lossy(&bytes[start.map_or(0, |at| at + 1)..]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log() -> (tempfile::TempDir, ServiceLog) {
        let directory = tempfile::tempdir().unwrap();
        let log = ServiceLog::open(directory.path().join("service"));
        (directory, log)
    }

    fn numbered(range: std::ops::Range<usize>) -> Vec<String> {
        range.map(|number| format!("line {number}")).collect()
    }

    #[test]
    fn chunks_become_lines() {
        let mut splitter = LineSplitter::default();
        assert_eq!(splitter.push(b"one\r\ntw"), ["one"]);
        assert_eq!(
            splitter.push(b"o\n\n10%\r100%\nbad \xff"),
            ["two", "", "100%"]
        );
        assert_eq!(splitter.finish(), ["bad \u{fffd}"]);
        assert!(LineSplitter::default().finish().is_empty());
    }

    #[test]
    fn long_lines_are_split_between_characters() {
        let text = format!("a{}", "é".repeat(MAX_LINE_BYTES));
        let mut splitter = LineSplitter::default();
        let mut lines = splitter.push(text.as_bytes());
        lines.extend(splitter.push(b"\n"));
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|line| line.len() <= MAX_LINE_BYTES));
        assert_eq!(lines.concat(), text);
    }

    #[test]
    fn a_viewer_gets_everything_once_and_notices_a_new_run() {
        let (_directory, log) = log();
        let mut cursor = Cursor::default();
        log.begin_run("1");
        log.append(numbered(0..2));
        let batch = log.read(&mut cursor).unwrap();
        assert!(batch.reset);
        assert_eq!((batch.first, batch.lines), (0, numbered(0..2)));
        assert_eq!(log.read(&mut cursor), None);

        log.append(numbered(2..3));
        let batch = log.read(&mut cursor).unwrap();
        assert_eq!((batch.reset, batch.first, batch.lines.len()), (false, 2, 1));

        // A new run is reported even before it prints anything.
        log.begin_run("2");
        let batch = log.read(&mut cursor).unwrap();
        assert!(batch.reset && batch.lines.is_empty());
    }

    #[test]
    fn a_slow_viewer_skips_lines_and_is_told_how_many() {
        let (_directory, log) = log();
        let mut cursor = Cursor::default();
        log.begin_run("1");
        log.append(numbered(0..10));
        log.read(&mut cursor);
        log.append(numbered(10..BUFFER_LINES + 25));
        let batch = log.read(&mut cursor).unwrap();
        assert_eq!((batch.skipped, batch.first), (15, 25));
        assert_eq!(batch.lines[0], "line 25");
    }

    #[test]
    fn large_output_arrives_in_limited_batches() {
        let (_directory, log) = log();
        log.begin_run("1");
        let line = "x".repeat(1024);
        log.append(vec![line; 200]);
        let mut cursor = Cursor::default();
        let sizes: Vec<_> = std::iter::from_fn(|| log.read(&mut cursor))
            .map(|batch| batch.lines.len())
            .collect();
        assert_eq!(sizes, [64, 64, 64, 8]);
        assert!(log.content().bytes <= BUFFER_BYTES);
    }

    #[test]
    fn the_latest_run_can_be_read_after_a_restart() {
        let (directory, log) = log();
        log.begin_run("1");
        log.append(vec!["old".into()]);
        log.begin_run("2");
        log.append(numbered(0..3));
        drop(log);
        let log = ServiceLog::open(directory.path().join("service"));
        let batch = log.read(&mut Cursor::default()).unwrap();
        assert_eq!(batch.lines, numbered(0..3));
    }

    #[test]
    fn only_the_latest_runs_are_kept() {
        let (_directory, log) = log();
        for run in 0..RUNS_KEPT + 2 {
            log.begin_run(&run.to_string());
        }
        let names: Vec<_> = run_files(&log.directory)
            .iter()
            .map(|path| path.file_stem().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["2", "3", "4", "5", "6"]);
    }

    #[test]
    fn a_large_log_continues_in_a_second_file() {
        let (_directory, log) = log();
        log.begin_run("1");
        log.append(vec!["first needle".into()]);
        log.content().file.as_mut().unwrap().bytes = MAX_FILE_BYTES;
        log.append(vec!["second Needle".into()]);
        log.content().file.as_mut().unwrap().bytes = MAX_FILE_BYTES;
        log.append(vec!["third needle".into()]);
        assert_eq!(
            log.search("needle").unwrap().lines,
            ["second Needle", "third needle"]
        );
    }

    #[test]
    fn search_ignores_case_and_colors_and_is_limited() {
        let (_directory, log) = log();
        assert!(log.search("x").unwrap().lines.is_empty());
        log.begin_run("1");
        log.append(vec!["\u{1b}[31mErr\u{1b}[0mor: x".into(), "fine".into()]);
        assert_eq!(log.search("ERROR").unwrap().lines.len(), 1);
        assert!(log.search("31m").unwrap().lines.is_empty());

        log.append(numbered(0..MAX_MATCHES + 1));
        let matches = log.search("line").unwrap();
        assert!(matches.truncated);
        assert_eq!(matches.lines.len(), MAX_MATCHES);
        assert_eq!(matches.lines[0], "line 1");
    }

    #[test]
    fn followers_receive_old_and_new_lines() {
        let (_directory, log) = log();
        log.begin_run("1");
        log.append(numbered(0..1));
        let (sender, receiver) = std::sync::mpsc::channel();
        tauri::async_runtime::block_on(async {
            let follow = log.follow(move |batch| sender.send(batch.lines).unwrap());
            let append = async {
                tokio::time::sleep(BATCH_INTERVAL * 3).await;
                log.append(numbered(1..2));
            };
            let both = async { tokio::join!(follow, append) };
            let _ = tokio::time::timeout(BATCH_INTERVAL * 10, both).await;
        });
        assert_eq!(receiver.try_iter().flatten().count(), 2);
    }
}
