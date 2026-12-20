use super::compiler_reporting::{
    CompilationMetadata, CompilationSummary, CompilerEvent, Diagnostic, DiagnosticCategory,
    EventContext, EventRecord, ImplementationSite, MetricValue, Outcome,
    Severity as CompilerSeverity, SourceLocation,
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

#[cfg(test)]
mod tests {
    use super::*;

    const COMPILER_EVENTS: &str = include_str!("../../tests/fixtures/diagnostics/compiler-v1.events.jsonl");
    const COMPILER_SUMMARY: &str = include_str!("../../tests/fixtures/diagnostics/compiler-v1.summary.json");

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
