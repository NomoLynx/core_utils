use super::compiler_reporting::{
    CompilationMetadata, CompilationSummary, CompilerEvent, Diagnostic, DiagnosticCategory,
    EventContext, EventRecord, ImplementationSite, MetricValue, Outcome,
    Severity as CompilerSeverity, SourceLocation,
};
use super::{
    details_object, BuildReport, Event, EventKind, ImplementationLocation, Message,
    ReportingFailure, Severity, Source, SourcePosition, SourceSpan,
};
use parser_json::{parse_json_value, write_json, write_json_pretty, Object, Value};
use std::{collections::BTreeMap, error::Error, fmt, io, path::PathBuf};

#[derive(Debug)]
pub struct ReportDecodeError(String);

impl ReportDecodeError {
    fn at(self, location: impl fmt::Display) -> Self {
        Self(format!("{location}: {self}"))
    }
}

impl fmt::Display for ReportDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for ReportDecodeError {}

type Decode<T> = Result<T, ReportDecodeError>;

fn expected(expected: &str) -> ReportDecodeError {
    ReportDecodeError(format!("expected {expected}"))
}

trait ReportValue: Sized {
    fn encode(&self) -> io::Result<Value>;
    fn decode(value: &Value) -> Decode<Self>;

    fn absent() -> Decode<Self> {
        Err(ReportDecodeError("missing required field".into()))
    }
}

struct Fields<'a>(&'a Object);

impl<'a> Fields<'a> {
    fn new(value: &'a Value) -> Decode<Self> {
        value.get_object().map(Self).ok_or_else(|| expected("an object"))
    }

    fn lookup(&self, name: &str) -> Decode<Option<&'a Value>> {
        let mut values = self.0.iter().filter_map(|(key, value)| (key == name).then_some(value));
        let first = values.next();
        if values.next().is_some() {
            return Err(ReportDecodeError(format!("duplicate field {name:?}")));
        }
        Ok(first)
    }

    fn get<T: ReportValue>(&self, name: &str) -> Decode<T> {
        let value = match self.lookup(name)? {
            Some(value) => T::decode(value),
            None => T::absent(),
        };
        value.map_err(|error| error.at(format_args!("field {name:?}")))
    }
}

fn object<K: Into<String>>(entries: impl IntoIterator<Item = (K, Value)>) -> Value {
    Value::Object(Object::from_entries(entries))
}

macro_rules! record {
    ($type:ty { $($field:ident),+ $(,)? }) => {
        impl ReportValue for $type {
            fn encode(&self) -> io::Result<Value> {
                Ok(object([$( (stringify!($field), self.$field.encode()?), )+]))
            }

            fn decode(value: &Value) -> Decode<Self> {
                let fields = Fields::new(value)?;
                Ok(Self { $( $field: fields.get(stringify!($field))?, )+ })
            }
        }
    };
}

macro_rules! string_enum {
    ($type:ty { $($variant:ident => $name:literal),+ $(,)? }) => {
        impl ReportValue for $type {
            fn encode(&self) -> io::Result<Value> {
                Ok(Value::from(match self { $( Self::$variant => $name, )+ }))
            }

            fn decode(value: &Value) -> Decode<Self> {
                match value.as_str().ok_or_else(|| expected("a string"))? {
                    $( $name => Ok(Self::$variant), )+
                    other => Err(ReportDecodeError(format!("unknown {} {other:?}", stringify!($type)))),
                }
            }
        }
    };
}

macro_rules! typed_json {
    ($type:ty, $writer:ident) => {
        impl $type {
            /// Decode a version-1 report object from JSON.
            pub fn from_json(input: &str) -> Result<Self, ReportDecodeError> {
                let value = parse_json_value(input)
                    .map_err(|error| ReportDecodeError(format!("invalid JSON: {error}")))?;
                Self::decode(&value)
            }

            pub(super) fn write_json(&self, writer: impl io::Write) -> io::Result<()> {
                $writer(writer, &self.encode()?)
            }
        }
    };
}

impl ReportValue for String {
    fn encode(&self) -> io::Result<Value> {
        Ok(Value::from(self.as_str()))
    }

    fn decode(value: &Value) -> Decode<Self> {
        value.as_str().map(str::to_string).ok_or_else(|| expected("a string"))
    }
}

impl ReportValue for PathBuf {
    fn encode(&self) -> io::Result<Value> {
        self.to_str().map(Value::from).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "report path is not valid UTF-8")
        })
    }

    fn decode(value: &Value) -> Decode<Self> {
        String::decode(value).map(Self::from)
    }
}

impl ReportValue for bool {
    fn encode(&self) -> io::Result<Value> {
        Ok(Value::from(*self))
    }

    fn decode(value: &Value) -> Decode<Self> {
        value.as_bool().ok_or_else(|| expected("a boolean"))
    }
}

macro_rules! unsigned {
    ($($integer:ty),+ $(,)?) => {
        $(
            impl ReportValue for $integer {
                fn encode(&self) -> io::Result<Value> {
                    Ok(Value::from(*self))
                }

                fn decode(value: &Value) -> Decode<Self> {
                    value.get_number().and_then(|token| token.parse().ok())
                        .ok_or_else(|| expected(concat!("an unsigned ", stringify!($integer), " integer")))
                }
            }
        )+
    };
}

unsigned!(u32, u64, usize);

impl ReportValue for f64 {
    fn encode(&self) -> io::Result<Value> {
        if !self.is_finite() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "report number is not finite"));
        }
        Ok(Value::Number(format!("{self:?}")))
    }

    fn decode(value: &Value) -> Decode<Self> {
        value.get_number().and_then(|token| token.parse::<f64>().ok())
            .filter(|number| number.is_finite())
            .ok_or_else(|| expected("a finite number"))
    }
}

impl<T: ReportValue> ReportValue for Option<T> {
    fn encode(&self) -> io::Result<Value> {
        match self {
            Some(value) => value.encode(),
            None => Ok(Value::Null),
        }
    }

    fn decode(value: &Value) -> Decode<Self> {
        match value {
            Value::Null => Ok(None),
            value => T::decode(value).map(Some),
        }
    }

    fn absent() -> Decode<Self> {
        Ok(None)
    }
}

impl<T: ReportValue> ReportValue for Vec<T> {
    fn encode(&self) -> io::Result<Value> {
        self.iter().map(T::encode).collect::<io::Result<_>>().map(Value::Array)
    }

    fn decode(value: &Value) -> Decode<Self> {
        value.get_array().ok_or_else(|| expected("an array"))?.iter().enumerate()
            .map(|(index, item)| T::decode(item).map_err(|err| err.at(format_args!("item {index}"))))
            .collect()
    }
}

impl<T: ReportValue> ReportValue for BTreeMap<String, T> {
    fn encode(&self) -> io::Result<Value> {
        self.iter().map(|(key, value)| Ok((key.as_str(), value.encode()?)))
            .collect::<io::Result<Vec<_>>>().map(object)
    }

    fn decode(value: &Value) -> Decode<Self> {
        value.get_object().ok_or_else(|| expected("an object"))?.iter()
            .map(|(key, value)| T::decode(value).map(|value| (key.to_string(), value))
                .map_err(|err| err.at(format_args!("key {key:?}"))))
            .collect()
    }
}

string_enum!(CompilerSeverity {
    Error => "error",
    Warning => "warning",
    Note => "note",
    Debug => "debug",
});
string_enum!(DiagnosticCategory {
    Input => "input",
    Unsupported => "unsupported",
    Io => "io",
    CodeGeneration => "code_generation",
    Internal => "internal",
});
string_enum!(Outcome {
    Succeeded => "succeeded",
    Failed => "failed",
    Crashed => "crashed",
    Aborted => "aborted",
});

record!(SourceLocation { file, line, column });
record!(ImplementationSite { file, line });
record!(Diagnostic {
    code, severity, category, message, stage, source, implementation_site, causes, notes,
});
record!(CompilationMetadata {
    compiler, compiler_version, compiler_revision, backend, target, input, job_id, attempt_id, options,
});
record!(EventContext { stage, function, node_id, source });
record!(EventRecord { schema_version, compilation_id, sequence, elapsed_ms, context, event });
record!(CompilationSummary {
    schema_version, compilation_id, outcome, metadata, event_count, errors, warnings,
    elapsed_ms, report_directory, reporting_errors,
});

impl ReportValue for MetricValue {
    fn encode(&self) -> io::Result<Value> {
        match self {
            Self::Count(count) => count.encode(),
            Self::Flag(flag) => flag.encode(),
            Self::Text(text) => text.encode(),
            Self::Unavailable => Ok(Value::Null),
        }
    }

    fn decode(value: &Value) -> Decode<Self> {
        match value {
            Value::Number(_) => usize::decode(value).map(Self::Count),
            Value::Boolean(flag) => Ok(Self::Flag(*flag)),
            Value::String(text) => Ok(Self::Text(text.clone())),
            Value::Null => Ok(Self::Unavailable),
            _ => Err(expected("a count, flag, string, or null")),
        }
    }
}

fn tagged<const N: usize>(kind: &str, fields: [(&str, Value); N]) -> Value {
    object(std::iter::once(("kind", kind.into())).chain(fields))
}

impl ReportValue for CompilerEvent {
    fn encode(&self) -> io::Result<Value> {
        Ok(match self {
            Self::CompilationStarted { metadata } =>
                tagged("compilation_started", [("metadata", metadata.encode()?)]),
            Self::CompilationFinished { outcome } =>
                tagged("compilation_finished", [("outcome", outcome.encode()?)]),
            Self::StageStarted => tagged("stage_started", []),
            Self::StageFinished { outcome, duration_ms } =>
                tagged("stage_finished", [("outcome", outcome.encode()?), ("duration_ms", duration_ms.encode()?)]),
            Self::Diagnostic { diagnostic } =>
                tagged("diagnostic", [("diagnostic", diagnostic.encode()?)]),
            Self::Message { severity, message, implementation_site } => tagged("message", [
                ("severity", severity.encode()?),
                ("message", message.encode()?),
                ("implementation_site", implementation_site.encode()?),
            ]),
            Self::Optimization { name, algorithm, decision, reason, metrics } => tagged("optimization", [
                ("name", name.encode()?),
                ("algorithm", algorithm.encode()?),
                ("decision", decision.encode()?),
                ("reason", reason.encode()?),
                ("metrics", metrics.encode()?),
            ]),
            Self::Artifact { role, path } => tagged("artifact", [("role", role.encode()?), ("path", path.encode()?)]),
        })
    }

    fn decode(value: &Value) -> Decode<Self> {
        let fields = Fields::new(value)?;
        match fields.get::<String>("kind")?.as_str() {
            "compilation_started" => Ok(Self::CompilationStarted { metadata: fields.get("metadata")? }),
            "compilation_finished" => Ok(Self::CompilationFinished { outcome: fields.get("outcome")? }),
            "stage_started" => Ok(Self::StageStarted),
            "stage_finished" => Ok(Self::StageFinished {
                outcome: fields.get("outcome")?, duration_ms: fields.get("duration_ms")?,
            }),
            "diagnostic" => Ok(Self::Diagnostic { diagnostic: fields.get("diagnostic")? }),
            "message" => Ok(Self::Message {
                severity: fields.get("severity")?, message: fields.get("message")?,
                implementation_site: fields.get("implementation_site")?,
            }),
            "optimization" => Ok(Self::Optimization {
                name: fields.get("name")?, algorithm: fields.get("algorithm")?,
                decision: fields.get("decision")?, reason: fields.get("reason")?, metrics: fields.get("metrics")?,
            }),
            "artifact" => Ok(Self::Artifact { role: fields.get("role")?, path: fields.get("path")? }),
            other => Err(ReportDecodeError(format!("unknown compiler event kind {other:?}"))),
        }
    }
}

typed_json!(EventRecord, write_json);
typed_json!(CompilationSummary, write_json_pretty);

string_enum!(Severity {
    Debug => "debug",
    Info => "info",
    Warning => "warning",
    Error => "error",
});

const EVENT_KINDS: [(EventKind, &str); 10] = [
    (EventKind::BuildStarted, "build_started"),
    (EventKind::BuildFinished, "build_finished"),
    (EventKind::PassStarted, "pass_started"),
    (EventKind::PassFinished, "pass_finished"),
    (EventKind::Message, "message"),
    (EventKind::Diagnostic, "diagnostic"),
    (EventKind::Transformation, "transformation"),
    (EventKind::Layout, "layout"),
    (EventKind::Artifact, "artifact"),
    (EventKind::Unknown, "unknown"),
];

impl ReportValue for EventKind {
    fn encode(&self) -> io::Result<Value> {
        EVENT_KINDS.iter().find(|(kind, _)| kind == self)
            .map(|(_, name)| Value::from(*name))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unmapped build event kind"))
    }

    fn decode(value: &Value) -> Decode<Self> {
        let name = value.as_str().ok_or_else(|| expected("a string"))?;
        Ok(EVENT_KINDS.iter().find(|(_, token)| *token == name)
            .map_or(Self::Unknown, |(kind, _)| *kind))
    }
}

record!(SourcePosition { offset, line, column });
record!(SourceSpan { source_id, start, end });
record!(ImplementationLocation { file, line, column });
record!(Message { severity, message, implementation });
record!(ReportingFailure { operation, message });

impl ReportValue for Source {
    fn encode(&self) -> io::Result<Value> {
        let mut fields = vec![
            ("id", self.id.encode()?),
            ("name", self.name.encode()?),
            ("generated_from", self.generated_from.encode()?),
        ];
        if let Some(content) = &self.content {
            fields.push(("content", content.encode()?));
        }
        Ok(object(fields))
    }

    fn decode(value: &Value) -> Decode<Self> {
        let fields = Fields::new(value)?;
        Ok(Self {
            id: fields.get("id")?,
            name: fields.get("name")?,
            generated_from: fields.get("generated_from")?,
            content: fields.get("content")?,
        })
    }
}

fn decode_details(value: &Value) -> Value {
    match value {
        Value::Object(object) => details_object(object.iter().map(|(key, value)| (key, decode_details(value)))),
        Value::Array(array) => Value::Array(array.iter().map(decode_details).collect()),
        value => value.clone(),
    }
}

impl ReportValue for Event {
    fn encode(&self) -> io::Result<Value> {
        let mut fields = vec![
            ("schema_version", self.schema_version.encode()?),
            ("build_id", self.build_id.encode()?),
            ("sequence", self.sequence.encode()?),
            ("parent", self.parent.encode()?),
            ("component", self.component.encode()?),
            ("phase", self.phase.encode()?),
            ("kind", self.kind.encode()?),
            ("severity", self.severity.encode()?),
            ("code", self.code.encode()?),
            ("message", self.message.encode()?),
            ("source", self.source.encode()?),
            ("implementation", self.implementation.encode()?),
            ("details", self.details.clone()),
        ];
        if !self.context.is_empty() {
            fields.push(("context", self.context.encode()?));
        }
        Ok(object(fields))
    }

    fn decode(value: &Value) -> Decode<Self> {
        let fields = Fields::new(value)?;
        let details = fields.lookup("details")?
            .ok_or_else(|| ReportDecodeError("field \"details\": missing required field".into()))?;
        let context = fields.lookup("context")?.map(Vec::decode).transpose()
            .map_err(|error| error.at("field \"context\""))?.unwrap_or_default();
        Ok(Self {
            schema_version: fields.get("schema_version")?,
            build_id: fields.get("build_id")?,
            sequence: fields.get("sequence")?,
            parent: fields.get("parent")?,
            component: fields.get("component")?,
            phase: fields.get("phase")?,
            kind: fields.get("kind")?,
            severity: fields.get("severity")?,
            code: fields.get("code")?,
            message: fields.get("message")?,
            source: fields.get("source")?,
            implementation: fields.get("implementation")?,
            details: decode_details(details),
            context,
        })
    }
}

impl ReportValue for BuildReport {
    fn encode(&self) -> io::Result<Value> {
        Ok(object([
            ("schema_version", self.schema_version.encode()?),
            ("build_id", self.build_id.encode()?),
            ("succeeded", self.succeeded.encode()?),
            ("sources", self.sources.encode()?),
            ("events", self.events.encode()?),
            ("reporting_failures", self.reporting_failures.encode()?),
        ]))
    }

    fn decode(value: &Value) -> Decode<Self> {
        let fields = Fields::new(value)?;
        Ok(Self {
            schema_version: fields.get("schema_version")?,
            build_id: fields.get("build_id")?,
            succeeded: fields.get("succeeded")?,
            sources: fields.get("sources")?,
            events: fields.get("events")?,
            reporting_failures: fields.get("reporting_failures")?,
            redactions: Vec::new(),
        })
    }
}

typed_json!(Event, write_json);
typed_json!(BuildReport, write_json_pretty);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::{ExportOptions, JsonlSink};

    const COMPILER_EVENTS: &str = include_str!("../../tests/fixtures/diagnostics/compiler-v1.events.jsonl");
    const COMPILER_SUMMARY: &str = include_str!("../../tests/fixtures/diagnostics/compiler-v1.summary.json");
    const BUILD_EVENTS: &str = include_str!("../../tests/fixtures/diagnostics/build-v1.events.jsonl");
    const BUILD_SUMMARY: &str = include_str!("../../tests/fixtures/diagnostics/build-v1.summary.json");

    #[test]
    fn compiler_reports_preserve_the_original_v1_shape() {
        for line in COMPILER_EVENTS.lines() {
            let record = EventRecord::from_json(line).unwrap();
            let mut new_line = Vec::new();
            record.write_json(&mut new_line).unwrap();
            assert_eq!(line.as_bytes(), new_line);
        }

        let summary = CompilationSummary::from_json(COMPILER_SUMMARY).unwrap();
        assert_eq!(summary.outcome, Outcome::Failed);
        assert_eq!(summary.report_directory, Some(PathBuf::from("reports/compilation-example")));
        let mut pretty = Vec::new();
        summary.write_json(&mut pretty).unwrap();
        assert_eq!(COMPILER_SUMMARY.replace("\r\n", "\n").trim_end().as_bytes(), pretty);
    }

    #[test]
    fn build_reports_round_trip_to_the_original_v1_writers() {
        let mut report = BuildReport::from_json(BUILD_SUMMARY).unwrap();
        report.events = BUILD_EVENTS.lines().map(|line| Event::from_json(line).unwrap()).collect();
        let address = report.events[0].details.get("address").and_then(Value::get_number);
        assert_eq!(address.map(String::as_str), Some("18446744073709551615"));

        let mut events = Vec::new();
        report.write_events(&mut JsonlSink::new(&mut events), ExportOptions::default()).unwrap();
        assert_eq!(events, BUILD_EVENTS.replace("\r\n", "\n").as_bytes());
        let mut summary = Vec::new();
        report.write_summary(&mut summary, ExportOptions::default()).unwrap();
        assert_eq!(summary, BUILD_SUMMARY.replace("\r\n", "\n").as_bytes());
    }

    #[test]
    fn build_events_keep_the_default_context_and_unknown_tag_behavior() {
        let first = BUILD_EVENTS.lines().next().unwrap();
        let newer = first.replace(r#""kind":"layout""#, r#""kind":"future_event","extra_field":true"#);
        let event = Event::from_json(&newer).unwrap();
        assert_eq!(event.kind, EventKind::Unknown);
        assert!(event.context.is_empty());

        let invalid = first.replace(r#""kind":"layout""#, r#""kind":"layout","context":null"#);
        assert!(Event::from_json(&invalid).unwrap_err().to_string().contains("context"));
    }

    #[test]
    fn typed_reads_reject_duplicate_out_of_range_and_wrong_type_fields() {
        let first = COMPILER_EVENTS.lines().next().unwrap();
        for replacement in [
            r#""sequence":1,"sequence":2"#,
            r#""sequence":18446744073709551616"#,
            r#""sequence":"1""#,
        ] {
            let invalid = first.replace(r#""sequence":1"#, replacement);
            let error = EventRecord::from_json(&invalid).unwrap_err();
            assert!(error.to_string().contains("sequence"), "{error}");
        }
    }
}
