use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

thread_local! {
    // Legacy logging APIs have no context parameter. An explicitly entered reporter
    // bridges those calls without installing a process-wide logger or crossing threads.
    static ACTIVE: RefCell<Option<Reporter>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLocation {
    pub file: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImplementationSite {
    pub file: String,
    pub line: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Note,
    Debug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCategory {
    Input,
    Unsupported,
    Io,
    CodeGeneration,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub category: DiagnosticCategory,
    pub message: String,
    pub stage: Option<String>,
    pub source: Option<SourceLocation>,
    pub implementation_site: Option<ImplementationSite>,
    pub causes: Vec<String>,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn error(
        code: impl Into<String>,
        category: DiagnosticCategory,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: Severity::Error,
            category,
            message: message.into(),
            stage: None,
            source: None,
            implementation_site: None,
            causes: Vec::new(),
            notes: Vec::new(),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(source) = &self.source {
            write!(f, "{}:{}:{}: ", source.file, source.line, source.column)?;
        }
        write!(f, "{}: {}", self.code, self.message)?;
        for cause in &self.causes {
            write!(f, "\n  caused by: {cause}")?;
        }
        for note in &self.notes {
            write!(f, "\n  note: {note}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompilationMetadata {
    pub compiler: String,
    pub compiler_version: String,
    pub compiler_revision: Option<String>,
    pub backend: String,
    pub target: String,
    pub input: String,
    pub job_id: Option<String>,
    pub attempt_id: Option<String>,
    pub options: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventContext {
    pub stage: Option<String>,
    pub function: Option<String>,
    pub node_id: Option<usize>,
    pub source: Option<SourceLocation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MetricValue {
    Count(usize),
    Flag(bool),
    Text(String),
    Unavailable,
}

pub type Metrics = BTreeMap<String, MetricValue>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Succeeded,
    Failed,
    Crashed,
    Aborted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompilerEvent {
    CompilationStarted {
        metadata: CompilationMetadata,
    },
    CompilationFinished {
        outcome: Outcome,
    },
    StageStarted,
    StageFinished {
        outcome: Outcome,
        duration_ms: f64,
    },
    Diagnostic {
        diagnostic: Diagnostic,
    },
    Message {
        severity: Severity,
        message: String,
        implementation_site: Option<ImplementationSite>,
    },
    Optimization {
        name: String,
        algorithm: Option<String>,
        decision: String,
        reason: Option<String>,
        metrics: Metrics,
    },
    Artifact {
        role: String,
        path: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventRecord {
    pub schema_version: u32,
    pub compilation_id: String,
    pub sequence: u64,
    pub elapsed_ms: f64,
    pub context: EventContext,
    pub event: CompilerEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompilationSummary {
    pub schema_version: u32,
    pub compilation_id: String,
    pub outcome: Outcome,
    pub metadata: CompilationMetadata,
    pub event_count: u64,
    pub errors: usize,
    pub warnings: usize,
    pub elapsed_ms: f64,
    pub report_directory: Option<PathBuf>,
    pub reporting_errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ReportingOptions {
    pub directory: Option<PathBuf>,
    pub trace: bool,
    pub console: bool,
}

impl Default for ReportingOptions {
    fn default() -> Self {
        Self {
            directory: None,
            trace: false,
            console: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ReportingError(pub String);

impl fmt::Display for ReportingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReportingError {}

struct State {
    writer: Option<Box<dyn Write + Send>>,
    sequence: u64,
    errors: usize,
    warnings: usize,
    reporting_errors: Vec<String>,
    legacy_errors: Vec<String>,
    finished: bool,
}

struct Shared {
    id: String,
    metadata: CompilationMetadata,
    options: ReportingOptions,
    directory: Option<PathBuf>,
    started: Instant,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct Reporter {
    shared: Arc<Shared>,
    context: EventContext,
}

impl fmt::Debug for Reporter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reporter")
            .field("compilation_id", &self.shared.id)
            .field("context", &self.context)
            .finish()
    }
}

pub struct CompilationSession {
    reporter: Reporter,
}

impl CompilationSession {
    pub fn new(
        metadata: CompilationMetadata,
        options: ReportingOptions,
    ) -> Result<Self, ReportingError> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| ReportingError(format!("Cannot timestamp compilation: {error}")))?;
        let id = format!(
            "{}-{}-{}",
            timestamp.as_nanos(),
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        );
        let directory = match &options.directory {
            Some(root) => {
                let root = if root.is_absolute() {
                    root.clone()
                } else {
                    std::env::current_dir()
                        .map_err(|error| ReportingError(format!("Cannot resolve diagnostics directory: {error}")))?
                        .join(root)
                };
                Some(root.join(&id))
            }
            None => None,
        };
        let writer = if let Some(directory) = &directory {
            fs::create_dir_all(directory).map_err(|error| {
                ReportingError(format!("Cannot create report '{}': {error}", directory.display()))
            })?;
            let path = directory.join("events.jsonl");
            let file = File::options().write(true).create_new(true).open(&path).map_err(|error| {
                ReportingError(format!("Cannot create event stream '{}': {error}", path.display()))
            })?;
            Some(Box::new(BufWriter::new(file)) as Box<dyn Write + Send>)
        } else {
            None
        };
        let reporter = Reporter {
            shared: Arc::new(Shared {
                id,
                metadata: metadata.clone(),
                options,
                directory,
                started: Instant::now(),
                state: Mutex::new(State {
                    writer,
                    sequence: 0,
                    errors: 0,
                    warnings: 0,
                    reporting_errors: Vec::new(),
                    legacy_errors: Vec::new(),
                    finished: false,
                }),
            }),
            context: EventContext::default(),
        };
        reporter.emit(CompilerEvent::CompilationStarted { metadata });
        reporter.check()?;
        Ok(Self { reporter })
    }

    pub fn reporter(&self) -> Reporter {
        self.reporter.clone()
    }

    pub fn finish(&self, outcome: Outcome) -> Result<CompilationSummary, ReportingError> {
        let shared = &self.reporter.shared;
        {
            let mut state = shared.state.lock().expect("compilation reporter mutex poisoned");
            if state.finished {
                return Err(ReportingError("Compilation report was already finalized".to_string()));
            }
            if shared.options.console && state.errors == 0 {
                for message in std::mem::take(&mut state.legacy_errors) {
                    if let Err(error) = writeln!(io::stderr().lock(), "Error: {message}") {
                        state.reporting_errors.push(format!("Cannot write diagnostic: {error}"));
                    }
                }
            }
        }
        let outcome = {
            let state = shared.state.lock().expect("compilation reporter mutex poisoned");
            if state.reporting_errors.is_empty() { outcome } else { Outcome::Failed }
        };
        self.reporter.emit(CompilerEvent::CompilationFinished { outcome });
        let mut state = shared.state.lock().expect("compilation reporter mutex poisoned");
        if let Some(mut writer) = state.writer.take() {
            if let Err(error) = writer.flush() {
                state.reporting_errors.push(format!("Cannot flush event stream: {error}"));
            }
        }
        state.finished = true;
        let mut summary = CompilationSummary {
            schema_version: SCHEMA_VERSION,
            compilation_id: shared.id.clone(),
            outcome: if state.reporting_errors.is_empty() { outcome } else { Outcome::Failed },
            metadata: shared.metadata.clone(),
            event_count: state.sequence,
            errors: state.errors,
            warnings: state.warnings,
            elapsed_ms: shared.started.elapsed().as_secs_f64() * 1000.0,
            report_directory: shared.directory.clone(),
            reporting_errors: state.reporting_errors.clone(),
        };
        if let Some(directory) = &shared.directory {
            let path = directory.join("summary.json");
            let result = File::create(&path).and_then(|mut file| {
                serde_json::to_writer_pretty(&mut file, &summary).map_err(io::Error::other)?;
                file.write_all(b"\n")?;
                file.flush()
            });
            if let Err(error) = result {
                summary.reporting_errors.push(format!("Cannot write summary '{}': {error}", path.display()));
            }
        }
        if !summary.reporting_errors.is_empty() {
            return Err(ReportingError(summary.reporting_errors.join("\n")));
        }
        Ok(summary)
    }
}

impl Drop for CompilationSession {
    fn drop(&mut self) {
        if !self.reporter.shared.state.lock().expect("compilation reporter mutex poisoned").finished {
            let outcome = if std::thread::panicking() { Outcome::Crashed } else { Outcome::Aborted };
            if let Err(error) = self.finish(outcome) {
                eprintln!("Failed to finalize compilation report: {error}");
            }
        }
    }
}

pub struct ReporterGuard {
    previous: Option<Reporter>,
    _thread_bound: PhantomData<Rc<()>>,
}

impl Drop for ReporterGuard {
    fn drop(&mut self) {
        ACTIVE.with(|active| {
            *active.borrow_mut() = self.previous.take();
        });
    }
}

pub fn current_reporter() -> Option<Reporter> {
    ACTIVE.with(|active| active.borrow().clone())
}

impl Reporter {
    pub fn enter(&self) -> ReporterGuard {
        let previous = ACTIVE.with(|active| active.replace(Some(self.clone())));
        ReporterGuard { previous, _thread_bound: PhantomData }
    }

    pub fn in_stage(&self, stage: impl Into<String>) -> Self {
        let mut reporter = self.clone();
        reporter.context.stage = Some(stage.into());
        reporter
    }

    pub fn in_function(&self, function: impl Into<String>, node_id: Option<usize>) -> Self {
        let mut reporter = self.clone();
        reporter.context.function = Some(function.into());
        reporter.context.node_id = node_id;
        reporter
    }

    pub fn at_source(&self, source: Option<SourceLocation>) -> Self {
        let mut reporter = self.clone();
        reporter.context.source = source;
        reporter
    }

    pub fn trace_enabled(&self) -> bool {
        self.shared.options.trace
    }

    pub fn directory(&self) -> Option<&Path> {
        self.shared.directory.as_deref()
    }

    pub fn diagnostic(&self, mut diagnostic: Diagnostic) {
        let details = std::mem::take(
            &mut self.shared.state.lock().expect("compilation reporter mutex poisoned").legacy_errors,
        );
        diagnostic.notes.extend(details.into_iter().map(|message| format!("Earlier compiler error detail: {message}")));
        let reporter = match &diagnostic.stage {
            Some(stage) => self.in_stage(stage),
            None => self.clone(),
        };
        reporter.at_source(diagnostic.source.clone()).emit(CompilerEvent::Diagnostic { diagnostic });
    }

    pub fn optimization(
        &self,
        name: impl Into<String>,
        algorithm: Option<String>,
        decision: impl Into<String>,
        reason: Option<String>,
        metrics: Metrics,
    ) {
        self.emit(CompilerEvent::Optimization {
            name: name.into(),
            algorithm,
            decision: decision.into(),
            reason,
            metrics,
        });
    }

    pub fn artifact(&self, role: impl Into<String>, path: impl Into<PathBuf>) {
        self.emit(CompilerEvent::Artifact { role: role.into(), path: path.into() });
    }

    pub fn snapshot(&self, file_name: &str, content: &str) {
        if !self.trace_enabled() {
            return;
        }
        let Some(directory) = self.directory() else { return };
        if Path::new(file_name).file_name().and_then(|name| name.to_str()) != Some(file_name) {
            self.reporting_failure(format!("Invalid snapshot filename '{file_name}'"));
            return;
        }
        let path = directory.join(file_name);
        match fs::write(&path, content) {
            Ok(()) => self.artifact("debug_snapshot", path),
            Err(error) => self.reporting_failure(format!("Cannot write snapshot '{}': {error}", path.display())),
        }
    }

    pub fn run_stage<T, E>(&self, stage: &str, action: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let reporter = self.in_stage(stage);
        let _entered = reporter.enter();
        reporter.emit(CompilerEvent::StageStarted);
        let mut guard = StageGuard { reporter, started: Instant::now(), completed: false };
        let result = action();
        guard.completed = true;
        guard.reporter.emit(CompilerEvent::StageFinished {
            outcome: if result.is_ok() { Outcome::Succeeded } else { Outcome::Failed },
            duration_ms: guard.started.elapsed().as_secs_f64() * 1000.0,
        });
        result
    }

    pub fn check(&self) -> Result<(), ReportingError> {
        let state = self.shared.state.lock().expect("compilation reporter mutex poisoned");
        if state.reporting_errors.is_empty() {
            Ok(())
        } else {
            Err(ReportingError(state.reporting_errors.join("\n")))
        }
    }

    fn reporting_failure(&self, message: String) {
        self.shared.state.lock().expect("compilation reporter mutex poisoned").reporting_errors.push(message);
    }

    fn emit(&self, event: CompilerEvent) {
        let mut state = self.shared.state.lock().expect("compilation reporter mutex poisoned");
        if state.finished {
            state.reporting_errors.push("Attempted to write to a finalized compilation report".to_string());
            return;
        }
        let console_message = match &event {
            CompilerEvent::Diagnostic { diagnostic } => {
                match diagnostic.severity {
                    Severity::Error => state.errors += 1,
                    Severity::Warning => state.warnings += 1,
                    _ => {}
                }
                Some((true, diagnostic.to_string()))
            }
            CompilerEvent::Message { severity: Severity::Error, message, .. } => {
                state.legacy_errors.push(message.clone());
                None
            }
            CompilerEvent::Message { severity, message, .. } => {
                if *severity == Severity::Warning {
                    state.warnings += 1;
                }
                let message = match severity {
                    Severity::Warning => format!("warning: {message}"),
                    Severity::Debug => format!("debug: {message}"),
                    _ => message.clone(),
                };
                Some((*severity != Severity::Note, message))
            }
            _ => None,
        };
        state.sequence += 1;
        let record = EventRecord {
            schema_version: SCHEMA_VERSION,
            compilation_id: self.shared.id.clone(),
            sequence: state.sequence,
            elapsed_ms: self.shared.started.elapsed().as_secs_f64() * 1000.0,
            context: self.context.clone(),
            event,
        };
        if let Some(writer) = &mut state.writer {
            let result = serde_json::to_writer(&mut *writer, &record)
                .map_err(io::Error::other)
                .and_then(|()| writer.write_all(b"\n"))
                .and_then(|()| writer.flush());
            if let Err(error) = result {
                state.reporting_errors.push(format!("Cannot write event stream: {error}"));
                state.writer = None;
            }
        }
        if self.shared.options.console {
            if let Some((stderr, message)) = console_message {
                let result = if stderr {
                    writeln!(io::stderr().lock(), "{message}")
                } else {
                    writeln!(io::stdout().lock(), "{message}")
                };
                if let Err(error) = result {
                    state.reporting_errors.push(format!("Cannot write compiler output: {error}"));
                }
            }
        }
    }
}

struct StageGuard {
    reporter: Reporter,
    started: Instant,
    completed: bool,
}

impl Drop for StageGuard {
    fn drop(&mut self) {
        if !self.completed {
            self.reporter.emit(CompilerEvent::StageFinished {
                outcome: if std::thread::panicking() { Outcome::Crashed } else { Outcome::Aborted },
                duration_ms: self.started.elapsed().as_secs_f64() * 1000.0,
            });
        }
    }
}

pub fn run_stage<T, E>(stage: &str, action: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    match current_reporter() {
        Some(reporter) => reporter.run_stage(stage, action),
        None => action(),
    }
}

pub(crate) fn report_legacy(severity: Severity, message: &str, location: &std::panic::Location<'_>) -> bool {
    let Some(reporter) = current_reporter() else { return false };
    if severity == Severity::Debug && !reporter.trace_enabled() {
        return true;
    }
    reporter.emit(CompilerEvent::Message {
        severity,
        message: message.to_string(),
        implementation_site: Some(ImplementationSite {
            file: location.file().to_string(),
            line: location.line(),
        }),
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(root: &Path, job: &str) -> CompilationSession {
        CompilationSession::new(
            CompilationMetadata { job_id: Some(job.to_string()), ..Default::default() },
            ReportingOptions { directory: Some(root.to_path_buf()), console: false, trace: false },
        ).unwrap()
    }

    fn records(directory: &Path) -> Vec<EventRecord> {
        fs::read_to_string(directory.join("events.jsonl")).unwrap().lines()
            .map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    #[test]
    fn build_context_captures_only_its_own_messages_inside_a_compiler_session() {
        let root = std::env::temp_dir().join(format!(
            "compiler-context-{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let session = session(&root, "mixed");
        let reporter = session.reporter();
        let context = super::super::BuildContext::new(false);
        {
            let _entered = reporter.enter();
            crate::debug::output_string("before".to_string());
            context.scope("assembler", "parse", None, || {
                crate::debug::output_string("inside".to_string());
            });
            crate::debug::output_string("after".to_string());
        }
        let summary = session.finish(Outcome::Succeeded).unwrap();
        let compiler_messages: Vec<_> = records(summary.report_directory.as_deref().unwrap())
            .into_iter()
            .filter_map(|record| match record.event {
                CompilerEvent::Message { message, .. } => Some(message),
                _ => None,
            })
            .collect();
        assert_eq!(compiler_messages, ["before", "after"]);
        let report = context.report(false);
        assert_eq!(report.events.len(), 1);
        assert_eq!(report.events[0].message, "inside");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn isolated_sessions_preserve_context_escaping_and_diagnostics_once() {
        let root = std::env::temp_dir().join(format!("compiler-report-{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed)));
        let a = session(&root, "a");
        let b = session(&root, "b");
        let ar = a.reporter();
        let br = b.reporter();
        std::thread::scope(|scope| {
            for reporter in [&ar, &br] {
                scope.spawn(move || {
                    let _entered = reporter.enter();
                    reporter.run_stage("parse", || {
                        crate::debug::error_string("legacy detail\nwith \"quotes\"".to_string());
                        reporter.diagnostic(Diagnostic::error("C-PARSE", DiagnosticCategory::Input, "expected expression"));
                        Ok::<_, ()>(())
                    }).unwrap();
                });
            }
        });
        let sa = a.finish(Outcome::Failed).unwrap();
        let sb = b.finish(Outcome::Failed).unwrap();
        assert_ne!(sa.compilation_id, sb.compilation_id);
        for summary in [sa, sb] {
            let events = records(summary.report_directory.as_ref().unwrap());
            assert_eq!(events.iter().filter(|record| matches!(record.event, CompilerEvent::Diagnostic { .. })).count(), 1);
            assert!(events.iter().all(|record| record.compilation_id == summary.compilation_id));
            assert_eq!(events.iter().map(|record| record.sequence).collect::<Vec<_>>(), (1..=events.len() as u64).collect::<Vec<_>>());
            assert_eq!(summary.errors, 1);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stage_failure_and_nested_scope_restore_are_reported() {
        let root = std::env::temp_dir().join(format!("compiler-scope-{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed)));
        let outer = session(&root, "outer");
        let inner = session(&root, "inner");
        let reporter = outer.reporter();
        let _entered = reporter.enter();
        {
            let _nested = inner.reporter().enter();
            assert_eq!(current_reporter().unwrap().shared.id, inner.reporter.shared.id);
        }
        assert_eq!(current_reporter().unwrap().shared.id, reporter.shared.id);
        let result = run_stage("lower", || Err::<(), _>("unsupported"));
        assert_eq!(result, Err("unsupported"));
        let summary = outer.finish(Outcome::Failed).unwrap();
        inner.finish(Outcome::Succeeded).unwrap();
        assert!(records(summary.report_directory.as_ref().unwrap()).iter().any(|record| matches!(record.event, CompilerEvent::StageFinished { outcome: Outcome::Failed, .. })));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn requested_output_and_late_writer_failures_are_explicit() {
        let root = std::env::temp_dir().join(format!("compiler-io-{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&root, "not a directory").unwrap();
        assert!(CompilationSession::new(CompilationMetadata::default(), ReportingOptions { directory: Some(root.clone()), ..Default::default() }).is_err());
        fs::remove_file(&root).unwrap();
        let session = session(&root, "io");
        struct BrokenWriter;
        impl Write for BrokenWriter {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> { Err(io::Error::other("injected write failure")) }
            fn flush(&mut self) -> io::Result<()> { Ok(()) }
        }
        session.reporter.shared.state.lock().unwrap().writer = Some(Box::new(BrokenWriter));
        session.reporter.diagnostic(Diagnostic::error("C-INPUT", DiagnosticCategory::Input, "original failure"));
        let error = session.finish(Outcome::Failed).unwrap_err();
        assert!(error.to_string().contains("injected write failure"));
        let summary: CompilationSummary = serde_json::from_str(&fs::read_to_string(session.reporter.directory().unwrap().join("summary.json")).unwrap()).unwrap();
        assert_eq!(summary.outcome, Outcome::Failed);
        assert_eq!(summary.errors, 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unwinding_preserves_partial_events_and_marks_the_session_crashed() {
        let root = std::env::temp_dir().join(format!("compiler-unwind-{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed)));
        let session = session(&root, "crash");
        let directory = session.reporter.directory().unwrap().to_path_buf();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let reporter = session.reporter();
            let _entered = reporter.enter();
            reporter.run_stage("lower", || -> Result<(), ()> { panic!("controlled compiler unwind") }).unwrap();
        }));
        assert!(result.is_err());
        assert!(current_reporter().is_none());
        let summary: CompilationSummary = serde_json::from_str(&fs::read_to_string(directory.join("summary.json")).unwrap()).unwrap();
        assert_eq!(summary.outcome, Outcome::Crashed);
        assert!(records(&directory).iter().any(|record| matches!(record.event, CompilerEvent::StageFinished { outcome: Outcome::Crashed, .. })));
        fs::remove_dir_all(root).unwrap();
    }
}
