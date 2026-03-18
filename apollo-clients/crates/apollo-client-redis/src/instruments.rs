use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Histogram;

pub(crate) struct Instruments {
    pub(crate) histogram: Histogram<f64>,
    pub(crate) db_namespace: String,
    pub(crate) pool_name: String,
    pub(crate) server_address: String,
    pub(crate) server_port: i64,
}

impl Instruments {
    pub(crate) fn new(
        name: &str,
        db_namespace: &str,
        server_address: &str,
        server_port: i64,
    ) -> Self {
        let scope = default_instrumentation_scope!();

        let histogram = opentelemetry::global::meter_with_scope(scope.clone())
            .f64_histogram("db.client.operation.duration")
            .with_description("Duration of database client operations.")
            .with_unit("s")
            .build();

        Self {
            histogram,
            db_namespace: db_namespace.to_string(),
            pool_name: name.to_string(),
            server_address: server_address.to_string(),
            server_port,
        }
    }

    /// Build the base metric attribute set for a given operation.
    ///
    /// The caller is responsible for appending any error attributes before
    /// recording the histogram.
    pub(crate) fn metric_attrs(&self, operation: String) -> Vec<KeyValue> {
        vec![
            KeyValue::new("db.system.name", "redis"),
            KeyValue::new("db.namespace", self.db_namespace.clone()),
            KeyValue::new("db.client.connection.pool.name", self.pool_name.clone()),
            KeyValue::new("server.address", self.server_address.clone()),
            KeyValue::new("server.port", self.server_port),
            KeyValue::new("db.operation.name", operation),
        ]
    }
}
