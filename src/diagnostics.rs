//! Build-scoped events. The scoped dispatcher bridges synchronous legacy log helpers;
//! it never installs or reconfigures a process-wide logger.

pub mod compiler_reporting;
mod report_json;
pub use report_json::ReportDecodeError;

pub use compiler_reporting::{
    current_reporter, run_stage, CompilationMetadata, CompilationSession, CompilationSummary,
    CompilerEvent, Diagnostic, DiagnosticCategory, EventContext, EventRecord, ImplementationSite,
    MetricValue, Metrics, Outcome, Reporter, ReporterGuard, ReportingError, ReportingOptions,
    SourceLocation,
};

pub use parser_json::Value;
use std::cell::RefCell;
use std::collections::HashSet;
use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 1;
static NEXT_BUILD: AtomicU64 = AtomicU64::new(1);

/// Construct an object of structured event details.
pub fn details_object<'a>(entries: impl IntoIterator<Item = (&'a str, Value)>) -> Value {
    let entries: std::collections::BTreeMap<_, _> = entries.into_iter().collect();
    Value::Object(parser_json::Object::from_entries(entries))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Debug,
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    BuildStarted,
    BuildFinished,
    PassStarted,
    PassFinished,
    Message,
    Diagnostic,
    Transformation,
    Layout,
    Artifact,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourcePosition {
    pub offset: usize,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSpan {
    pub source_id: u64,
    pub start: SourcePosition,
    pub end: SourcePosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImplementationLocation {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone)]
pub struct Source {
    pub id: u64,
    pub name: String,
    pub generated_from: Option<SourceSpan>,
    pub content: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Message {
    pub severity: Severity,
    pub message: String,
    pub implementation: ImplementationLocation,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub schema_version: u32,
    pub build_id: String,
    pub sequence: u64,
    pub parent: Option<u64>,
    pub component: String,
    pub phase: String,
    pub kind: EventKind,
    pub severity: Option<Severity>,
    pub code: Option<String>,
    pub message: String,
    pub source: Option<SourceSpan>,
    pub implementation: Option<ImplementationLocation>,
    pub details: Value,
    pub context: Vec<Message>,
}

#[derive(Debug, Clone)]
pub struct ReportingFailure {
    pub operation: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct BuildReport {
    pub schema_version: u32,
    pub build_id: String,
    pub succeeded: bool,
    pub sources: Vec<Source>,
    pub events: Vec<Event>,
    pub reporting_failures: Vec<ReportingFailure>,
    redactions: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ExportOptions {
    pub include_paths: bool,
    pub include_source_text: bool,
}

pub trait EventSink {
    fn emit(&mut self, event: &Event) -> io::Result<()>;
    fn flush(&mut self) -> io::Result<()>;
}

pub struct JsonlSink<W> {
    writer: W,
}

impl<W: Write> JsonlSink<W> {
    pub fn new(writer: W) -> Self {
        Self { writer }
    }
}

impl<W: Write> EventSink for JsonlSink<W> {
    fn emit(&mut self, event: &Event) -> io::Result<()> {
        event.write_json(&mut self.writer)?;
        self.writer.write_all(b"\n")
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

impl BuildReport {
    pub fn write_events(&self, sink: &mut impl EventSink, options: ExportOptions) -> io::Result<()> {
        for event in &self.export(options).events {
            sink.emit(event)?;
        }
        sink.flush()
    }

    pub fn write_summary(&self, mut writer: impl Write, options: ExportOptions) -> io::Result<()> {
        let mut report = self.export(options);
        report.events.clear();
        report.write_json(&mut writer)?;
        writer.write_all(b"\n")?;
        writer.flush()
    }

    pub fn export(&self, options: ExportOptions) -> Self {
        let mut report = self.clone();
        if !options.include_source_text {
            for source in &mut report.sources {
                source.content = None;
            }
            // Legacy helpers can log complete parser inputs. They are local context,
            // not safe source-free export material.
            for event in &mut report.events {
                event.context.clear();
                omit_source_text(&mut event.details);
                if event.kind == EventKind::Message && event.severity == Some(Severity::Debug) {
                    event.message = "[debug text omitted]".to_string();
                }
            }
        }
        if !options.include_paths {
            let mut names: Vec<_> = report
                .sources
                .iter()
                .map(|source| (source.name.clone(), format!("source:{}", source.id)))
                .collect();
            names.extend(report.redactions.iter().map(|path| (path.clone(), "[path omitted]".to_string())));
            // Expanded macro instructions register thousands of sources under one name, so
            // redact each distinct name once.
            let mut seen = HashSet::new();
            names.retain(|(name, _)| seen.insert(name.clone()));
            names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
            let redact = |text: &str| {
                let mut text = text.to_string();
                for (name, replacement) in &names {
                    if !name.is_empty() {
                        text = text.replace(name, replacement);
                        text = text.replace(&name.replace('\\', "/"), replacement);
                        text = text.replace(&name.replace('/', "\\"), replacement);
                    }
                }
                text
            };
            for source in &mut report.sources {
                source.name = format!("source:{}", source.id);
            }
            for event in &mut report.events {
                event.message = redact(&event.message);
                if let Some(location) = &mut event.implementation {
                    location.file = file_name(&location.file).to_string();
                }
                redact_value(&mut event.details, &redact);
                for message in &mut event.context {
                    message.message = redact(&message.message);
                    message.implementation.file = file_name(&message.implementation.file).to_string();
                }
            }
            for failure in &mut report.reporting_failures {
                failure.message = redact(&failure.message);
            }
        }
        report
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn redact_value(value: &mut Value, redact: &impl Fn(&str) -> String) {
    match value {
        Value::String(text) => *text = redact(text),
        Value::Array(values) => {
            for value in values {
                redact_value(value, redact);
            }
        }
        Value::Object(values) => {
            for (key, value) in values.iter_mut() {
                if key == "path" || key.ends_with("_path") {
                    *value = Value::String("[path omitted]".to_string());
                } else {
                    redact_value(value, redact);
                }
            }
        }
        _ => {}
    }
}

fn omit_source_text(value: &mut Value) {
    match value {
        Value::Array(values) => values.iter_mut().for_each(omit_source_text),
        Value::Object(values) => {
            values.retain(|key, _| key != "source_text" && key != "source_excerpt" && !key.ends_with("_source_text"));
            values.iter_mut().for_each(|(_, value)| omit_source_text(value));
        }
        _ => {}
    }
}

#[derive(Debug)]
struct SourceText {
    source: Source,
    text: String,
    line_starts: Vec<usize>,
}

#[derive(Debug)]
struct State {
    report: BuildReport,
    sources: Vec<SourceText>,
    pending_messages: Vec<Message>,
}

#[derive(Debug, Clone)]
pub struct BuildContext {
    state: Arc<Mutex<State>>,
    trace: bool,
}

#[derive(Clone)]
struct Active {
    context: BuildContext,
    component: String,
    phase: String,
    parent: Option<u64>,
}

thread_local! {
    static ACTIVE: RefCell<Vec<Active>> = const { RefCell::new(Vec::new()) };
}

struct ScopeGuard;

impl Drop for ScopeGuard {
    fn drop(&mut self) {
        ACTIVE.with(|active| {
            active.borrow_mut().pop();
        });
    }
}

impl BuildContext {
    pub fn new(trace: bool) -> Self {
        let stamp = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos(),
            Err(error) => error.duration().as_nanos(),
        };
        let build_id = format!(
            "{}-{stamp}-{}",
            std::process::id(),
            NEXT_BUILD.fetch_add(1, Ordering::Relaxed)
        );
        Self {
            state: Arc::new(Mutex::new(State {
                report: BuildReport {
                    schema_version: SCHEMA_VERSION,
                    build_id,
                    succeeded: false,
                    sources: Vec::new(),
                    events: Vec::new(),
                    reporting_failures: Vec::new(),
                    redactions: Vec::new(),
                },
                sources: Vec::new(),
                pending_messages: Vec::new(),
            })),
            trace,
        }
    }

    pub fn trace_enabled(&self) -> bool {
        self.trace
    }

    pub fn same_build(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.state, &other.state)
    }

    pub fn register_source(&self, name: &str, text: &str, generated_from: Option<SourceSpan>) -> u64 {
        let mut state = self.state.lock().expect("build report lock poisoned");
        let id = state.sources.len() as u64 + 1;
        state.sources.push(SourceText {
            source: Source {
                id,
                name: name.to_string(),
                generated_from,
                content: None,
            },
            text: text.to_string(),
            line_starts: std::iter::once(0).chain(text.match_indices('\n').map(|(index, _)| index + 1)).collect(),
        });
        id
    }

    pub fn source_span(&self, id: u64, start: usize, end: usize) -> io::Result<SourceSpan> {
        let state = self.state.lock().expect("build report lock poisoned");
        // register_source assigns ids sequentially from 1 and never removes sources.
        let source = usize::try_from(id).ok()
            .and_then(|id| state.sources.get(id.checked_sub(1)?))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unknown source identity"))?;
        if start > end || !source.text.is_char_boundary(start) || !source.text.is_char_boundary(end) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid UTF-8 source span"));
        }
        let position = |offset| {
            let line = source.line_starts.partition_point(|start| *start <= offset) - 1;
            let line_start = source.line_starts[line];
            SourcePosition {
                offset,
                line: line + 1,
                column: source.text[line_start..offset].chars().count() + 1,
            }
        };
        Ok(SourceSpan { source_id: id, start: position(start), end: position(end) })
    }

    pub fn scope<T>(&self, component: &str, phase: &str, parent: Option<u64>, f: impl FnOnce() -> T) -> T {
        ACTIVE.with(|active| {
            active.borrow_mut().push(Active {
                context: self.clone(),
                component: component.to_string(),
                phase: phase.to_string(),
                parent,
            });
        });
        let _guard = ScopeGuard;
        f()
    }

    pub fn in_phase<T, E>(&self, component: &str, phase: &str, f: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let parent = current().filter(|active| Arc::ptr_eq(&active.context.state, &self.state)).and_then(|active| active.parent);
        let start = self.event(component, phase, EventKind::PassStarted, parent, "pass started", Value::Null);
        let clock = Instant::now();
        let result = self.scope(component, phase, Some(start), f);
        self.event(
            component,
            phase,
            EventKind::PassFinished,
            Some(start),
            "pass finished",
            details_object([
                ("succeeded", result.is_ok().into()),
                ("elapsed_ns", clock.elapsed().as_nanos().to_string().into()),
            ]),
        );
        result
    }

    pub fn event(&self, component: &str, phase: &str, kind: EventKind, parent: Option<u64>, message: &str, details: Value) -> u64 {
        self.push(Event {
            schema_version: SCHEMA_VERSION,
            build_id: String::new(),
            sequence: 0,
            parent,
            component: component.to_string(),
            phase: phase.to_string(),
            kind,
            severity: None,
            code: None,
            message: message.to_string(),
            source: None,
            implementation: None,
            details,
            context: Vec::new(),
        })
    }

    pub fn diagnostic(&self, mut event: Event) {
        let mut state = self.state.lock().expect("build report lock poisoned");
        event.context = std::mem::take(&mut state.pending_messages);
        push(&mut state, event);
    }

    pub fn push(&self, event: Event) -> u64 {
        push(&mut self.state.lock().expect("build report lock poisoned"), event)
    }

    pub fn reporting_failure(&self, operation: &str, error: &io::Error) {
        let mut state = self.state.lock().expect("build report lock poisoned");
        state.report.succeeded = false;
        state.report.reporting_failures.push(ReportingFailure {
            operation: operation.to_string(),
            message: error.to_string(),
        });
        if let Some(event) = state.report.events.iter_mut().rev().find(|event| event.kind == EventKind::BuildFinished) {
            event.details = details_object([("succeeded", false.into())]);
        }
    }

    pub fn redact_path(&self, path: &str) {
        self.state.lock().expect("build report lock poisoned").report.redactions.push(path.to_string());
    }

    pub fn finish(&self, succeeded: bool) {
        let pending = {
            let mut state = self.state.lock().expect("build report lock poisoned");
            state.report.succeeded = succeeded && state.report.reporting_failures.is_empty();
            std::mem::take(&mut state.pending_messages)
        };
        for message in pending {
            self.push(message_event(message));
        }
        let succeeded = self.state.lock().expect("build report lock poisoned").report.succeeded;
        self.event("build", "build", EventKind::BuildFinished, None, "build finished",
            details_object([("succeeded", succeeded.into())]));
    }

    pub fn report(&self, include_source_text: bool) -> BuildReport {
        let state = self.state.lock().expect("build report lock poisoned");
        let mut report = state.report.clone();
        report.sources = state.sources.iter().map(|source| {
            let mut result = source.source.clone();
            if include_source_text {
                result.content = Some(source.text.clone());
            }
            result
        }).collect();
        report
    }
}

fn push(state: &mut State, mut event: Event) -> u64 {
    event.build_id = state.report.build_id.clone();
    event.sequence = state.report.events.len() as u64 + 1;
    let id = event.sequence;
    state.report.events.push(event);
    id
}

fn current() -> Option<Active> {
    ACTIVE.with(|active| active.borrow().last().cloned())
}

pub fn current_context() -> Option<BuildContext> {
    current().map(|active| active.context)
}

pub fn current_span() -> Option<u64> {
    current().and_then(|active| active.parent)
}

pub fn event(kind: EventKind, message: &str, details: impl FnOnce() -> Value) {
    event_with_source(kind, message, None, details);
}

pub fn event_with_source(kind: EventKind, message: &str, source: Option<SourceSpan>, details: impl FnOnce() -> Value) {
    if let Some(active) = current() {
        if matches!(kind, EventKind::Transformation | EventKind::Layout) && !active.context.trace {
            return;
        }
        active.context.push(Event {
            schema_version: SCHEMA_VERSION, build_id: String::new(), sequence: 0,
            parent: active.parent, component: active.component, phase: active.phase,
            kind, severity: None, code: None, message: message.to_string(), source,
            implementation: None, details: details(), context: Vec::new(),
        });
    }
}

fn message_event(message: Message) -> Event {
    Event {
        schema_version: SCHEMA_VERSION,
        build_id: String::new(),
        sequence: 0,
        parent: None,
        component: "legacy".to_string(),
        phase: "message".to_string(),
        kind: EventKind::Message,
        severity: Some(message.severity),
        code: None,
        message: message.message,
        source: None,
        implementation: Some(message.implementation),
        details: Value::Null,
        context: Vec::new(),
    }
}

pub(crate) fn capture_message(severity: Severity, message: &str, location: &std::panic::Location<'_>) -> bool {
    let Some(active) = current() else {
        let severity = match severity {
            Severity::Debug => compiler_reporting::Severity::Debug,
            Severity::Info => compiler_reporting::Severity::Note,
            Severity::Warning => compiler_reporting::Severity::Warning,
            Severity::Error => compiler_reporting::Severity::Error,
        };
        return compiler_reporting::report_legacy(severity, message, location);
    };
    if severity == Severity::Debug && !active.context.trace {
        return true;
    }
    let message = Message {
        severity,
        message: message.to_string(),
        implementation: ImplementationLocation {
            file: location.file().to_string(),
            line: location.line(),
            column: location.column(),
        },
    };
    if severity == Severity::Error {
        active.context.state.lock().expect("build report lock poisoned").pending_messages.push(message);
    } else {
        let mut event = message_event(message);
        event.component = active.component;
        event.phase = active.phase;
        event.parent = active.parent;
        active.context.push(event);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_messages_are_isolated_and_source_export_is_opt_in() {
        let outer = BuildContext::new(false);
        let inner = BuildContext::new(false);
        let source = outer.register_source("C:\\private\\test.s", "secret source\n", None);
        outer.scope("asm", "parse", None, || {
            crate::debug::warn_string("C:\\private\\test.s warning".to_string());
            inner.scope("asm", "parse", None, || crate::debug::output_str("inner"));
            crate::debug::output_str("outer");
        });
        assert!(current_context().is_none());
        outer.event("asm", "expand", EventKind::Transformation, None, "expansion", details_object([
            ("before_source_text", "private instruction text".into()),
            ("after_opcodes", vec!["addi"].into()),
            ("nested", vec![details_object([
                ("output_path", "C:\\private\\test.elf".into()),
                ("source_excerpt", "private excerpt".into()),
            ])].into()),
        ]));
        assert_eq!(inner.report(false).events.len(), 1);
        let report = outer.report(true);
        assert_eq!(report.events.len(), 3);
        assert_eq!(outer.source_span(source, 0, 6).unwrap().end.column, 7);
        let mut jsonl = Vec::new();
        report.write_events(&mut JsonlSink::new(&mut jsonl), ExportOptions::default()).unwrap();
        let exported = String::from_utf8(jsonl).unwrap();
        assert!(!exported.contains("private"));
        assert!(!exported.contains("secret source"));
        assert!(!exported.contains("private instruction text"));
        assert!(exported.contains("[path omitted]"));
        assert!(!exported.contains("source_excerpt"));
        assert!(report.export(ExportOptions { include_paths: true, include_source_text: true }).sources[0].content.is_some());
    }

    #[test]
    fn parallel_contexts_have_independent_sequence_and_build_ids() {
        let workers: Vec<_> = (0..4).map(|_| std::thread::spawn(|| {
            let context = BuildContext::new(false);
            context.scope("test", "test", None, || crate::debug::output_str("one"));
            context.finish(true);
            context.report(false)
        })).collect();
        let reports: Vec<_> = workers.into_iter().map(|worker| worker.join().unwrap()).collect();
        let ids: std::collections::HashSet<_> = reports.iter().map(|report| &report.build_id).collect();
        assert_eq!(ids.len(), reports.len());
        assert!(reports.iter().all(|report| report.events.iter().map(|event| event.sequence).eq(1..=2)));
    }

    #[test]
    fn jsonl_propagates_write_and_flush_failures() {
        struct Broken(bool);
        impl Write for Broken {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                if self.0 { Ok(data.len()) } else { Err(io::Error::other("write failed")) }
            }
            fn flush(&mut self) -> io::Result<()> { Err(io::Error::other("flush failed")) }
        }
        let context = BuildContext::new(false);
        context.finish(true);
        for (writer, expected) in [(Broken(false), "write failed"), (Broken(true), "flush failed")] {
            let error = context.report(false).write_events(&mut JsonlSink::new(writer), ExportOptions::default()).unwrap_err();
            assert!(error.to_string().contains(expected));
        }
    }

    #[test]
    fn source_spans_validate_utf8_and_handle_crlf() {
        let context = BuildContext::new(false);
        let id = context.register_source("input", "a\r\n\u{e9}x\n", None);
        let span = context.source_span(id, 3, 5).unwrap();
        assert_eq!((span.start.line, span.start.column, span.end.column), (2, 1, 2));
        assert!(context.source_span(id, 4, 5).is_err());
        assert!(context.source_span(id, 0, 99).is_err());
    }

    #[test]
    fn source_ids_resolve_to_their_own_text() {
        let context = BuildContext::new(false);
        let first = context.register_source("first", "one\n", None);
        let second = context.register_source("second", "two\nlines\n", None);
        assert_eq!(context.source_span(first, 0, 3).unwrap().end.line, 1);
        assert_eq!(context.source_span(second, 4, 9).unwrap().start.line, 2);
        assert!(context.source_span(0, 0, 0).is_err());
        assert!(context.source_span(second + 1, 0, 0).is_err());
    }

    #[test]
    fn repeated_source_names_are_redacted_with_the_first_id() {
        let context = BuildContext::new(false);
        for _ in 0..3 {
            context.register_source("<instruction>", "addi x0, x0, 0", None);
        }
        context.event("asm", "parse", EventKind::Message, None, "<instruction> failed", Value::Null);
        let report = context.report(false).export(ExportOptions::default());
        assert_eq!(report.events[0].message, "source:1 failed");
        let names: Vec<_> = report.sources.iter().map(|source| source.name.as_str()).collect();
        assert_eq!(names, ["source:1", "source:2", "source:3"]);
    }
}
