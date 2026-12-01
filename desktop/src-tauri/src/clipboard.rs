//! One thread owns the OS clipboard. The webview never receives a clipboard API.
//! Clipboard text is returned to the caller and is not written to the log.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

enum Job {
    Read(Sender<Result<String, String>>),
    Write(String, Sender<Result<(), String>>),
}

fn sender() -> &'static Mutex<Sender<Job>> {
    static TX: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || run(rx))
            .expect("clipboard thread");
        Mutex::new(tx)
    })
}

fn run(rx: Receiver<Job>) {
    let mut board = arboard::Clipboard::new().map_err(|err| err.to_string());
    while let Ok(job) = rx.recv() {
        if board.is_err() {
            board = arboard::Clipboard::new().map_err(|err| err.to_string());
        }
        match job {
            Job::Read(reply) => {
                let result = match board.as_mut() {
                    Ok(clip) => match clip.get_text() {
                        Ok(text) => Ok(text),
                        Err(err) => empty_or(err.to_string()),
                    },
                    Err(err) => Err(err.clone()),
                };
                let _ = reply.send(result);
            }
            Job::Write(text, reply) => {
                let result = match board.as_mut() {
                    Ok(clip) => clip.set_text(text).map_err(|err| err.to_string()),
                    Err(err) => Err(err.clone()),
                };
                let _ = reply.send(result);
            }
        }
    }
}

fn empty_or(error: String) -> Result<String, String> {
    let lower = error.to_ascii_lowercase();
    if lower.contains("empty")
        || lower.contains("no data")
        || lower.contains("were not available")
        || lower.contains("not found")
    {
        Ok(String::new())
    } else {
        Err(error)
    }
}

fn ask<T>(job: Job, rx: Receiver<T>) -> Result<T, String> {
    sender()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .send(job)
        .map_err(|_| "the clipboard thread stopped".to_string())?;
    rx.recv_timeout(Duration::from_secs(3))
        .map_err(|_| "the clipboard did not answer".to_string())
}

pub fn read_text() -> Result<String, String> {
    let (tx, rx) = mpsc::channel();
    ask(Job::Read(tx), rx)?
}

pub fn write_text(text: &str) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    ask(Job::Write(text.to_string(), tx), rx)?
}
