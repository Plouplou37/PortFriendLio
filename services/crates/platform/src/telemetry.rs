//! Logs and traces ([ADR-0018]).
//!
//! * Logs are JSON lines on stdout (`LOG_FORMAT=json`, the default) or human-readable
//!   text (`LOG_FORMAT=pretty`) for local work. `RUST_LOG` filters them (default `info`).
//! * When `OTEL_EXPORTER_OTLP_ENDPOINT` is set, spans are also exported over OTLP/HTTP.
//!   When it is unset nothing is exported and nothing fails: the observability stack is
//!   only started on demand.
//!
//! Redaction is by construction: secrets are `SecretString`, money types print
//! `[REDACTED]`, and request spans record the route template rather than raw paths or
//! query strings. Never log amounts, quantities, prices, budgets, keys, tokens or
//! personal data.
//!
//! [ADR-0018]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0018-observability-opentelemetry.md

use std::collections::HashMap;
use std::str::FromStr;

use opentelemetry::KeyValue;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_otlp::{SpanExporter, WithExportConfig as _};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;
use tracing_subscriber::{EnvFilter, Layer as _};

use crate::config::{self, ConfigError, EnvSource};

/// Log line format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// One JSON object per line, for machines (the default).
    Json,
    /// Human-readable text, for a developer's terminal.
    Pretty,
}

impl FromStr for LogFormat {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "json" => Ok(Self::Json),
            "pretty" => Ok(Self::Pretty),
            _ => Err("expected `json` or `pretty`"),
        }
    }
}

/// Telemetry settings, read from the environment.
#[derive(Debug, Clone)]
pub struct TelemetryConfig {
    /// `service.name` on every span, e.g. `api`.
    pub service: &'static str,
    /// `service.version` on every span.
    pub version: &'static str,
    /// `RUST_LOG` directives.
    pub filter: String,
    /// `LOG_FORMAT`.
    pub format: LogFormat,
    /// `OTEL_EXPORTER_OTLP_ENDPOINT`, the collector's base URL (OTLP/HTTP).
    pub otlp_endpoint: Option<String>,
}

impl TelemetryConfig {
    /// Reads `RUST_LOG`, `LOG_FORMAT` and `OTEL_EXPORTER_OTLP_ENDPOINT`.
    pub fn from_env(
        env: &impl EnvSource,
        service: &'static str,
        version: &'static str,
    ) -> Result<Self, ConfigError> {
        let filter = config::optional(env, "RUST_LOG").unwrap_or_else(|| "info".to_owned());
        EnvFilter::try_new(&filter).map_err(|error| ConfigError::invalid("RUST_LOG", error))?;
        Ok(Self {
            service,
            version,
            filter,
            format: config::parse_or(env, "LOG_FORMAT", LogFormat::Json)?,
            otlp_endpoint: config::optional(env, "OTEL_EXPORTER_OTLP_ENDPOINT"),
        })
    }
}

/// Failures while installing the global subscriber.
#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    /// `RUST_LOG` could not be parsed.
    #[error("RUST_LOG is invalid")]
    Filter(#[from] tracing_subscriber::filter::ParseError),
    /// The OTLP exporter could not be built.
    #[error("the OTLP exporter could not be built")]
    Exporter(#[from] opentelemetry_otlp::ExporterBuildError),
    /// A global subscriber was already installed.
    #[error("telemetry was already initialised")]
    AlreadyInitialised(#[from] tracing_subscriber::util::TryInitError),
}

/// Flushes and stops the span exporter when dropped. Keep it alive for the whole process
/// and drop it after the async runtime has stopped.
#[derive(Debug)]
#[must_use = "dropping the guard stops span export"]
pub struct TelemetryGuard {
    provider: Option<SdkTracerProvider>,
}

impl Drop for TelemetryGuard {
    fn drop(&mut self) {
        if let Some(provider) = self.provider.take()
            && let Err(error) = provider.shutdown()
        {
            tracing::warn!(%error, "span exporter did not shut down cleanly");
        }
    }
}

/// Installs the global `tracing` subscriber.
pub fn init(config: &TelemetryConfig) -> Result<TelemetryGuard, TelemetryError> {
    let filter = EnvFilter::try_new(&config.filter)?;
    let fmt_layer = match config.format {
        LogFormat::Json => tracing_subscriber::fmt::layer()
            .json()
            .flatten_event(true)
            .with_current_span(true)
            .with_span_list(false)
            .boxed(),
        LogFormat::Pretty => tracing_subscriber::fmt::layer().boxed(),
    };

    // W3C trace context is always the propagation format, so outbox jobs can carry it.
    opentelemetry::global::set_text_map_propagator(TraceContextPropagator::new());

    let provider = config
        .otlp_endpoint
        .as_deref()
        .map(|endpoint| tracer_provider(config, endpoint))
        .transpose()?;
    let otel_layer = provider.as_ref().map(|provider| {
        tracing_opentelemetry::layer().with_tracer(provider.tracer(config.service))
    });

    tracing_subscriber::registry()
        .with(filter)
        .with(fmt_layer)
        .with(otel_layer)
        .try_init()?;

    Ok(TelemetryGuard { provider })
}

fn tracer_provider(
    config: &TelemetryConfig,
    endpoint: &str,
) -> Result<SdkTracerProvider, TelemetryError> {
    let exporter = SpanExporter::builder()
        .with_http()
        .with_endpoint(format!("{}/v1/traces", endpoint.trim_end_matches('/')))
        .build()?;
    let resource = Resource::builder()
        .with_service_name(config.service)
        .with_attribute(KeyValue::new("service.version", config.version))
        .build();
    Ok(SdkTracerProvider::builder()
        .with_batch_exporter(exporter)
        .with_resource(resource)
        .build())
}

/// The current span's W3C trace context (`traceparent`, `tracestate`), to store with an
/// outbox job so the worker's span joins the same trace.
pub fn current_trace_context() -> HashMap<String, String> {
    let context = tracing::Span::current().context();
    let mut carrier = HashMap::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut carrier);
    });
    carrier
}

/// Makes `span` a child of the trace described by `carrier` (as produced by
/// [`current_trace_context`]). An empty or invalid carrier leaves the span a root.
pub fn continue_trace<S: std::hash::BuildHasher>(
    span: &tracing::Span,
    carrier: &HashMap<String, String, S>,
) {
    if carrier.is_empty() {
        return;
    }
    let parent =
        opentelemetry::global::get_text_map_propagator(|propagator| propagator.extract(carrier));
    // Fails only when no OpenTelemetry layer is installed, in which case there is no trace to join.
    let _ = span.set_parent(parent);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_json_info_and_no_export() {
        let env: HashMap<&str, &str> = HashMap::new();
        let config = TelemetryConfig::from_env(&env, "api", "0.1.0").unwrap();
        assert_eq!(config.format, LogFormat::Json);
        assert_eq!(config.filter, "info");
        assert_eq!(config.otlp_endpoint, None);
    }

    #[test]
    fn reads_overrides_and_rejects_bad_values() {
        let env = HashMap::from([
            ("LOG_FORMAT", "pretty"),
            ("RUST_LOG", "debug,sqlx=warn"),
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4318"),
        ]);
        let config = TelemetryConfig::from_env(&env, "worker", "0.1.0").unwrap();
        assert_eq!(config.format, LogFormat::Pretty);
        assert_eq!(
            config.otlp_endpoint.as_deref(),
            Some("http://collector:4318")
        );

        let bad_format = HashMap::from([("LOG_FORMAT", "xml")]);
        assert!(TelemetryConfig::from_env(&bad_format, "api", "0.1.0").is_err());
        let bad_filter = HashMap::from([("RUST_LOG", "[[[")]);
        assert!(TelemetryConfig::from_env(&bad_filter, "api", "0.1.0").is_err());
    }

    #[test]
    fn a_job_span_joins_the_trace_of_the_request_that_enqueued_it() {
        use opentelemetry::trace::TraceContextExt as _;

        opentelemetry::global::set_text_map_propagator(TraceContextPropagator::new());
        let provider = SdkTracerProvider::builder().build();
        let subscriber = tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
        tracing::subscriber::with_default(subscriber, || {
            let request = tracing::info_span!("request");
            let carrier = request.in_scope(current_trace_context);
            assert!(carrier.contains_key("traceparent"), "{carrier:?}");

            let job = tracing::info_span!("job");
            continue_trace(&job, &carrier);
            let trace_id = |span: &tracing::Span| span.context().span().span_context().trace_id();
            assert_eq!(trace_id(&job), trace_id(&request));

            let unrelated = tracing::info_span!("unrelated");
            continue_trace(&unrelated, &HashMap::new());
            assert_ne!(trace_id(&unrelated), trace_id(&request));
        });
    }

    #[test]
    fn without_an_opentelemetry_layer_there_is_nothing_to_propagate() {
        let span = tracing::info_span!("request");
        assert!(span.in_scope(current_trace_context).is_empty());
        let garbage = HashMap::from([("traceparent".to_owned(), "not a trace".to_owned())]);
        continue_trace(&span, &garbage);
    }
}
