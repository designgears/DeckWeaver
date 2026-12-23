//! Hands the core's log records to Python's `logging` from a thread of its own.
//!
//! Logging to Python takes its interpreter lock. The core logs from its worker threads, now and
//! then while holding a lock of its own, and Python calls into the core with the interpreter lock
//! held. Logging straight from a worker could therefore leave the two waiting for each other.

use log::{LevelFilter, Log, Metadata, Record};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

struct Queued {
    level: log::Level,
    target: String,
    message: String,
    module: Option<String>,
    file: Option<String>,
    line: Option<u32>,
}

struct QueuedLogger {
    python: Arc<pyo3_log::Logger>,
    records: Sender<Queued>,
}

impl Log for QueuedLogger {
    /// Answered from the levels already asked of Python, so this never takes its lock.
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.python.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let _ = self.records.send(Queued {
            level: record.level(),
            target: record.target().to_string(),
            message: record.args().to_string(),
            module: record.module_path().map(str::to_string),
            file: record.file().map(str::to_string),
            line: record.line(),
        });
    }

    fn flush(&self) {}
}

pub fn init() {
    let python = Arc::new(pyo3_log::Logger::default());
    let (records, queue) = channel::<Queued>();
    let logger = QueuedLogger {
        python: python.clone(),
        records,
    };
    if log::set_boxed_logger(Box::new(logger)).is_err() {
        return;
    }
    // What pyo3-log passes on at most.
    log::set_max_level(LevelFilter::Debug);
    std::thread::Builder::new()
        .name("deckweaver-log".into())
        .spawn(move || {
            for record in queue {
                python.log(
                    &Record::builder()
                        .level(record.level)
                        .target(&record.target)
                        .module_path(record.module.as_deref())
                        .file(record.file.as_deref())
                        .line(record.line)
                        .args(format_args!("{}", record.message))
                        .build(),
                );
            }
        })
        .expect("Failed to spawn log thread");
}
